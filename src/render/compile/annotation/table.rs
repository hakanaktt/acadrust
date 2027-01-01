//! TABLE without a `*T` block: drawn from its own cells.
//!
//! Columns and rows take their stored widths and heights; a merged range is
//! one cell (no grid line inside it, its content in its whole area). What a
//! cell looks like is resolved from the most specific place that sets it:
//! the cell's content, the cell, its row, its column, the table's own
//! overrides, then the table style's format for the kind of row (title,
//! header or data). Per cell: the text height, style, colour, rotation and
//! alignment, the margins, the background fill, and for each edge whether it
//! is drawn, in what colour and lineweight. A block cell inserts its block,
//! scaled to fit the cell when it is set to fit.

use super::*;
use crate::entities::{
    AttachmentPoint, AttributeEntity, CellBorder, CellContent, CellEdgeFlags, CellStyle,
    CellStylePropertyFlags as Sets, MText, Table, TableCell, TableCellContentType,
};
use crate::objects::{ObjectType, RowCellStyle, TableCellBorder, TableStyle};
use crate::types::LineWeight;

/// What kind of row a table style formats a row as.
#[derive(Clone, Copy, PartialEq)]
enum RowKind {
    Title,
    Header,
    Data,
}

/// How a grid line is drawn.
#[derive(Clone, PartialEq)]
struct Edge {
    color: Color,
    weight: LineWeight,
}

/// A table with what its cells fall back on.
struct Layout<'a> {
    table: &'a Table,
    style: Option<&'a TableStyle>,
    /// Column and row boundaries from the insertion point.
    x: Vec<f64>,
    y: Vec<f64>,
    /// For each cell, the range it is merged into: top row, left column,
    /// bottom row, right column.
    range: Vec<Vec<[usize; 4]>>,
}

impl<'a> Layout<'a> {
    fn new(table: &'a Table, style: Option<&'a TableStyle>) -> Self {
        let edges = |sizes: &mut dyn Iterator<Item = f64>| {
            let mut at = 0.0;
            let mut edges = vec![0.0];
            for size in sizes {
                at += size.max(0.0);
                edges.push(at);
            }
            edges
        };
        let columns = table.columns.len();
        let mut range: Vec<Vec<[usize; 4]>> = (0..table.rows.len())
            .map(|row| {
                (0..columns)
                    .map(|column| [row, column, row, column])
                    .collect()
            })
            .collect();
        for merged in table.canonical_merged_ranges() {
            let own = [
                merged.top_row,
                merged.left_col,
                merged.bottom_row,
                merged.right_col,
            ];
            for cells in range
                .iter_mut()
                .take(merged.bottom_row + 1)
                .skip(merged.top_row)
            {
                for cell in cells
                    .iter_mut()
                    .take(merged.right_col + 1)
                    .skip(merged.left_col)
                {
                    *cell = own;
                }
            }
        }
        Layout {
            table,
            style,
            x: edges(&mut table.columns.iter().map(|column| column.width)),
            y: edges(&mut table.rows.iter().map(|row| row.height)),
            range,
        }
    }

    fn cell(&self, row: usize, column: usize) -> Option<&'a TableCell> {
        self.table.rows.get(row)?.cells.get(column)
    }

    /// The kind of row `row` is: by the cell style a drawing names for it
    /// (1 title, 2 header, 3 data), else by its place, a title first and a
    /// header after it unless the table or its style suppresses them.
    fn kind(&self, row: usize) -> RowKind {
        match self.table.rows[row].style_id {
            1 => return RowKind::Title,
            2 => return RowKind::Header,
            3 => return RowKind::Data,
            _ => {}
        }
        let own = self.table.legacy_style_override.as_ref();
        let title = !own
            .and_then(|own| own.title_suppressed)
            .unwrap_or_else(|| self.style.is_some_and(|style| style.title_suppressed));
        let header = !own
            .and_then(|own| own.header_suppressed)
            .unwrap_or_else(|| self.style.is_some_and(|style| style.header_suppressed));
        match (row, title, header) {
            (0, true, _) => RowKind::Title,
            (0, false, true) | (1, true, true) => RowKind::Header,
            _ => RowKind::Data,
        }
    }

    fn row_format(&self, row: usize) -> Option<&'a RowCellStyle> {
        let style = self.style?;
        Some(match self.kind(row) {
            RowKind::Title => &style.title_row_style,
            RowKind::Header => &style.header_row_style,
            RowKind::Data => &style.data_row_style,
        })
    }

    /// The cell styles that can set a property of the cell, nearest first.
    fn styles(&self, row: usize, column: usize) -> impl Iterator<Item = &'a CellStyle> {
        let table = self.table;
        [
            self.cell(row, column).and_then(|cell| cell.style.as_ref()),
            table.rows.get(row).and_then(|row| row.style.as_ref()),
            table
                .columns
                .get(column)
                .and_then(|column| column.style.as_ref()),
            table.base_style.as_ref(),
        ]
        .into_iter()
        .flatten()
    }

    /// The value of the nearest cell style that sets `property`.
    fn set<T>(
        &self,
        row: usize,
        column: usize,
        property: Sets,
        value: impl Fn(&'a CellStyle) -> T,
    ) -> Option<T> {
        self.styles(row, column)
            .find(|style| style.sets(property))
            .map(value)
    }

    fn content(&self, row: usize, column: usize) -> Option<&'a CellContent> {
        self.cell(row, column)?.contents.first()
    }

    fn text_height(&self, row: usize, column: usize) -> f64 {
        let height = self
            .content(row, column)
            .filter(|content| content.sets(Sets::TEXT_HEIGHT))
            .map(|content| content.text_height)
            .or_else(|| self.set(row, column, Sets::TEXT_HEIGHT, |style| style.text_height))
            .or_else(|| self.row_format(row).map(|format| format.text_height))
            .unwrap_or(if self.kind(row) == RowKind::Title {
                0.25
            } else {
                0.18
            });
        if height.is_finite() && height > 0.0 {
            height
        } else {
            0.18
        }
    }

    /// The alignment, 1 (top left) to 9 (bottom right).
    fn alignment(&self, row: usize, column: usize) -> i32 {
        let valid = |alignment: i32| (1..=9).contains(&alignment).then_some(alignment);
        self.content(row, column)
            .filter(|content| content.sets(Sets::ALIGNMENT))
            .and_then(|content| valid(content.alignment))
            .or_else(|| {
                self.set(row, column, Sets::ALIGNMENT, |style| style.alignment)
                    .and_then(valid)
            })
            .or_else(|| self.row_format(row).map(|format| format.alignment as i32))
            .unwrap_or(if self.kind(row) == RowKind::Data {
                2
            } else {
                5
            })
    }

    fn rotation(&self, row: usize, column: usize) -> f64 {
        self.content(row, column)
            .filter(|content| content.sets(Sets::ROTATION))
            .map(|content| content.rotation)
            .or_else(|| self.set(row, column, Sets::ROTATION, |style| style.rotation))
            .or_else(|| self.cell(row, column).map(|cell| cell.rotation))
            .unwrap_or(0.0)
    }

    fn content_color(&self, row: usize, column: usize) -> Color {
        self.content(row, column)
            .filter(|content| content.sets(Sets::CONTENT_COLOR))
            .map(|content| content.color)
            .or_else(|| {
                self.set(row, column, Sets::CONTENT_COLOR, |style| {
                    style.content_color
                })
            })
            .or_else(|| self.row_format(row).map(|format| format.text_color))
            .unwrap_or(Color::ByBlock)
    }

    /// Horizontal and vertical margin between the cell's edges and content.
    fn margins(&self, row: usize, column: usize) -> (f64, f64) {
        let own = self.table.legacy_style_override.as_ref();
        let horizontal = self
            .set(row, column, Sets::MARGIN_LEFT, |style| style.margin_left)
            .or_else(|| own?.horizontal_cell_margin)
            .or_else(|| self.style.map(|style| style.horizontal_margin))
            .unwrap_or(0.06);
        let vertical = self
            .set(row, column, Sets::MARGIN_TOP, |style| style.margin_top)
            .or_else(|| own?.vertical_cell_margin)
            .or_else(|| self.style.map(|style| style.vertical_margin))
            .unwrap_or(0.06);
        (horizontal.abs(), vertical.abs())
    }

    /// The background fill, when the cell has one.
    fn fill(&self, row: usize, column: usize) -> Option<Color> {
        let own = self.set(row, column, Sets::BACKGROUND_COLOR, |style| {
            (style.fill_enabled, style.background_color)
        });
        let (enabled, color) = match own {
            Some(own) => own,
            None => {
                let format = self.row_format(row)?;
                (format.fill_enabled, format.fill_color)
            }
        };
        (enabled && !matches!(color, Color::None)).then_some(color)
    }

    /// The border a cell's own style puts on `edge`.
    fn own_border(&self, row: usize, column: usize, edge: CellEdgeFlags) -> Option<&'a CellBorder> {
        let style = self.cell(row, column)?.style.as_ref()?;
        let border = match edge {
            CellEdgeFlags::TOP => &style.top_border,
            CellEdgeFlags::RIGHT => &style.right_border,
            CellEdgeFlags::BOTTOM => &style.bottom_border,
            _ => &style.left_border,
        };
        style.applied_border_edges.contains(edge).then_some(border)
    }

    /// How the grid line between two cells is drawn, `None` when it is not:
    /// `first` and `second` are the cells either side of it (one of them
    /// missing on the table's outline) with the edge each has on it, and
    /// `style_border` picks the table style's border for that line.
    fn edge(
        &self,
        first: Option<(usize, usize, CellEdgeFlags)>,
        second: Option<(usize, usize, CellEdgeFlags)>,
        style_border: impl Fn(&'a RowCellStyle) -> &'a TableCellBorder,
    ) -> Option<Edge> {
        let sides = [second, first];
        // Inside a merged range there is no line.
        if let (Some(a), Some(b)) = (first, second) {
            if self.range[a.0][a.1] == self.range[b.0][b.1] {
                return None;
            }
        }
        let (row, _, _) = second.or(first)?;
        let format = self.row_format(row).map(&style_border);
        let mut shown = Edge {
            color: format.map_or(Color::ByBlock, |border| border.color),
            weight: format.map_or(LineWeight::ByBlock, |border| border.line_weight),
        };
        if format.is_some_and(|border| border.is_invisible) {
            return None;
        }
        let mut colored = false;
        let mut weighted = false;
        for (row, column, edge) in sides.into_iter().flatten() {
            let Some(border) = self.own_border(row, column, edge) else {
                continue;
            };
            if border.invisible {
                return None;
            }
            if !colored && border.color != Color::ByBlock {
                shown.color = border.color;
                colored = true;
            }
            if !weighted
                && !matches!(
                    border.line_weight,
                    LineWeight::ByBlock | LineWeight::ByLayer
                )
            {
                shown.weight = border.line_weight;
                weighted = true;
            }
        }
        Some(shown)
    }
}

impl Compiler<'_> {
    /// The name of the text style a cell is written in.
    fn cell_text_style(&self, layout: &Layout<'_>, row: usize, column: usize) -> String {
        let doc = self.doc;
        let named = |handle: Option<Handle>, name: &str| {
            handle
                .filter(|handle| !handle.is_null())
                .and_then(|handle| doc.text_styles.iter().find(|style| style.handle == handle))
                .map(|style| style.name.clone())
                .or_else(|| {
                    (!name.is_empty() && doc.text_styles.contains(name)).then(|| name.to_string())
                })
        };
        layout
            .content(row, column)
            .and_then(|content| named(content.text_style_handle, &content.text_style_name))
            .or_else(|| {
                layout
                    .styles(row, column)
                    .find(|style| style.sets(Sets::TEXT_STYLE))
                    .and_then(|style| named(style.text_style_handle, &style.text_style_name))
            })
            .or_else(|| {
                let format = layout.row_format(row)?;
                named(format.text_style_handle, &format.text_style_name)
            })
            .unwrap_or_else(|| "Standard".to_string())
    }

    /// The grid, fills and cell contents of a table.
    pub(super) fn table_parts(&mut self, table: &Table) -> Vec<EntityType> {
        if table.rows.is_empty() || table.columns.is_empty() {
            return Vec::new();
        }
        let doc = self.doc;
        let style = match doc
            .objects
            .get(&table.table_style_handle.unwrap_or(Handle::NULL))
        {
            Some(ObjectType::TableStyle(style)) => Some(&**style),
            _ => None,
        };
        let layout = Layout::new(table, style);
        let normal = unit_normal(table.normal);
        let along = if table.horizontal_direction.length_squared() > 1e-20 {
            table.horizontal_direction.normalize()
        } else {
            Matrix3::arbitrary_axis(normal) * Vector3::UNIT_X
        };
        let up = normal.cross(&along).normalize();
        // Rows go down from the insertion point, or up from it when the
        // table flows bottom to top.
        let flow = if table.rows_flow_up() { 1.0 } else { -1.0 };
        let origin = table.insertion_point;
        let at = |x: f64, y: f64| origin + along * x + up * y;
        let turned = to_ocs(normal, along);
        let direction = turned.y.atan2(turned.x);
        let (rows, columns) = (table.rows.len(), table.columns.len());
        let (x, y) = (&layout.x, &layout.y);
        let mut parts = Vec::new();

        // Background fills, under the grid.
        if doc.header.fill_mode {
            for row in 0..rows {
                for column in 0..columns {
                    let [top, left, bottom, right] = layout.range[row][column];
                    if (top, left) != (row, column) {
                        continue;
                    }
                    let Some(color) = layout.fill(row, column) else {
                        continue;
                    };
                    let common = colored(&table.common, color);
                    parts.push(solid_part(
                        &[
                            at(x[left], flow * y[top]),
                            at(x[right + 1], flow * y[top]),
                            at(x[right + 1], flow * y[bottom + 1]),
                            at(x[left], flow * y[bottom + 1]),
                        ],
                        normal,
                        &common,
                    ));
                }
            }
        }

        // Grid lines: a run of segments drawn alike is one line.
        let mut rule = |from: Vector3, to: Vector3, edge: &Edge| {
            let mut common = colored(&table.common, edge.color);
            if edge.weight != LineWeight::ByBlock {
                common.line_weight = edge.weight;
            }
            parts.push(line_part(from, to, &common));
        };
        // With rows flowing up, the edge a cell calls its top lies below it.
        let (before, after) = if flow < 0.0 {
            (CellEdgeFlags::BOTTOM, CellEdgeFlags::TOP)
        } else {
            (CellEdgeFlags::TOP, CellEdgeFlags::BOTTOM)
        };
        for (line, level) in y.iter().map(|level| flow * level).enumerate() {
            let mut run: Option<(usize, Edge)> = None;
            for column in 0..=columns {
                let edge = (column < columns)
                    .then(|| {
                        layout.edge(
                            line.checked_sub(1).map(|row| (row, column, before)),
                            (line < rows).then_some((line, column, after)),
                            |format| {
                                if line == 0 {
                                    &format.top_border
                                } else if line == rows {
                                    &format.bottom_border
                                } else {
                                    &format.horizontal_inside_border
                                }
                            },
                        )
                    })
                    .flatten();
                if run
                    .as_ref()
                    .is_some_and(|(_, shown)| edge.as_ref() != Some(shown))
                {
                    if let Some((start, shown)) = run.take() {
                        rule(
                            at(x[start], level),
                            at(x[column], level),
                            &shown,
                        );
                    }
                }
                if run.is_none() {
                    run = edge.map(|edge| (column, edge));
                }
            }
        }
        for (line, across) in x.iter().copied().enumerate() {
            let mut run: Option<(usize, Edge)> = None;
            for row in 0..=rows {
                let edge = (row < rows)
                    .then(|| {
                        layout.edge(
                            line.checked_sub(1)
                                .map(|column| (row, column, CellEdgeFlags::RIGHT)),
                            (line < columns).then_some((row, line, CellEdgeFlags::LEFT)),
                            |format| {
                                if line == 0 {
                                    &format.left_border
                                } else if line == columns {
                                    &format.right_border
                                } else {
                                    &format.vertical_inside_border
                                }
                            },
                        )
                    })
                    .flatten();
                if run
                    .as_ref()
                    .is_some_and(|(_, shown)| edge.as_ref() != Some(shown))
                {
                    if let Some((start, shown)) = run.take() {
                        rule(
                            at(across, flow * y[start]),
                            at(across, flow * y[row]),
                            &shown,
                        );
                    }
                }
                if run.is_none() {
                    run = edge.map(|edge| (row, edge));
                }
            }
        }

        // Contents, each in the area of its merged range.
        for row in 0..rows {
            for column in 0..columns {
                let [top, left, bottom, right] = layout.range[row][column];
                if (top, left) != (row, column) {
                    continue;
                }
                let (Some(cell), Some(content)) =
                    (layout.cell(row, column), layout.content(row, column))
                else {
                    continue;
                };
                let (x0, x1) = (x[left], x[right + 1]);
                let (y0, y1) = (flow * y[top], flow * y[bottom + 1]);
                let (low, high) = (y0.min(y1), y0.max(y1));
                let (margin_x, margin_y) = layout.margins(row, column);
                let alignment = layout.alignment(row, column);
                // Where the alignment holds the content, and which way the
                // content lies from there: -1, 0 or 1 across and up.
                let (side, lift) = ((alignment - 1) % 3 - 1, 1 - (alignment - 1) / 3);
                let hold_x = match side {
                    -1 => x0 + margin_x,
                    0 => (x0 + x1) / 2.0,
                    _ => x1 - margin_x,
                };
                let hold_y = match lift {
                    1 => high - margin_y,
                    0 => (low + high) / 2.0,
                    _ => low + margin_y,
                };
                let room = ((x1 - x0) - 2.0 * margin_x, (high - low) - 2.0 * margin_y);
                let color = layout.content_color(row, column);
                let rotation = layout.rotation(row, column);
                let block = content.block_handle.filter(|handle| {
                    !handle.is_null() && content.content_type == TableCellContentType::Block
                });
                if let Some(block) = block {
                    let fit = cell.auto_fit || content.sets(Sets::AUTO_SCALE);
                    let scale = if content.sets(Sets::BLOCK_SCALE) || cell.block_scale == 1.0 {
                        content.scale
                    } else {
                        cell.block_scale
                    };
                    parts.extend(self.table_block(
                        table,
                        block,
                        content,
                        (fit, scale),
                        room,
                        at(hold_x, hold_y),
                        (f64::from(side), f64::from(lift)),
                        (along, up, normal),
                        direction + rotation,
                        color,
                    ));
                    continue;
                }
                let value = cell.text_value();
                if value.trim().is_empty() {
                    continue;
                }
                let mut text = MText::with_value(value, at(hold_x, hold_y))
                    .with_height(layout.text_height(row, column));
                text.common = colored(&table.common, color);
                text.style = self.cell_text_style(&layout, row, column);
                text.normal = normal;
                text.rotation = direction + rotation;
                text.attachment_point = match alignment {
                    1 => AttachmentPoint::TopLeft,
                    2 => AttachmentPoint::TopCenter,
                    3 => AttachmentPoint::TopRight,
                    4 => AttachmentPoint::MiddleLeft,
                    6 => AttachmentPoint::MiddleRight,
                    7 => AttachmentPoint::BottomLeft,
                    8 => AttachmentPoint::BottomCenter,
                    9 => AttachmentPoint::BottomRight,
                    _ => AttachmentPoint::MiddleCenter,
                };
                // Turned text wraps in the cell's height.
                let quarter = (rotation.sin().abs() - 1.0).abs() < 1e-6;
                text.rectangle_width = if quarter { room.1 } else { room.0 }.max(0.0);
                if rotation.abs() > 1e-9 {
                    // Turned about its own middle, the text is held by the
                    // side of its turned box that the alignment names.
                    text.attachment_point = AttachmentPoint::MiddleCenter;
                    let (width, height) = self
                        .mtext_ink_size(&MText {
                            rotation: 0.0,
                            normal: Vector3::UNIT_Z,
                            ..text.clone()
                        })
                        .unwrap_or((0.0, text.height));
                    let (sin, cos) = rotation.sin_cos();
                    let reach_x = (width * cos.abs() + height * sin.abs()) / 2.0;
                    let reach_y = (width * sin.abs() + height * cos.abs()) / 2.0;
                    text.insertion_point = at(
                        hold_x - f64::from(side) * reach_x,
                        hold_y - f64::from(lift) * reach_y,
                    );
                }
                parts.push(EntityType::MText(Box::new(text)));
            }
        }
        parts
    }

    /// A block cell: the block held by the alignment's side of its extents,
    /// scaled to fill the cell's `room` when `fit`, with its attribute values.
    #[expect(
        clippy::too_many_arguments,
        reason = "the cell's placement, one value each, used once"
    )]
    fn table_block(
        &self,
        table: &Table,
        block: Handle,
        content: &CellContent,
        (fit, scale): (bool, f64),
        room: (f64, f64),
        hold: Vector3,
        (side, lift): (f64, f64),
        (along, up, normal): (Vector3, Vector3, Vector3),
        rotation: f64,
        color: Color,
    ) -> Option<EntityType> {
        let doc = self.doc;
        let record = doc
            .block_records
            .iter()
            .find(|record| record.handle == block)?;
        let (min, max) = self
            .block_bounds(&record.name)
            .unwrap_or((Vector3::ZERO, Vector3::ZERO));
        let (width, height) = (max.x - min.x, max.y - min.y);
        let scale = if fit && width > 1e-12 && height > 1e-12 {
            (room.0 / width).min(room.1 / height)
        } else if scale.is_finite() && scale.abs() > 1e-12 {
            scale
        } else {
            1.0
        };
        if !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        // The middle of the block's extents, from its base point, lies half
        // its size from the held side.
        let middle = (min + max) * 0.5 - record.base_point;
        let center =
            hold - along * (side * width * scale / 2.0) - up * (lift * height * scale / 2.0);
        let mut insert = Insert::new(record.name.clone(), Vector3::ZERO).with_uniform_scale(scale);
        insert.normal = normal;
        insert.rotation = rotation;
        insert.common = colored(&table.common, color);
        let turned = insert.get_transform().apply_rotation(middle);
        insert.insert_point = to_ocs(normal, center - turned);
        let placed =
            Transform::from_translation(record.base_point * -1.0).then(&insert.get_transform());
        for attribute in &content.attributes {
            let Some(EntityType::AttributeDefinition(definition)) =
                doc.get_entity(attribute.definition_handle)
            else {
                continue;
            };
            let mut value = EntityType::AttributeEntity(Box::new(AttributeEntity::from_definition(
                definition,
                Some(attribute.value.clone()),
            )));
            value.as_entity_mut().apply_transform(&placed);
            if let EntityType::AttributeEntity(mut value) = value {
                value.common.handle = Handle::NULL;
                insert.attributes.push(*value);
            }
        }
        Some(EntityType::Insert(Box::new(insert)))
    }
}
