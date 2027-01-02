//! MLEADER: leader lines (straight or a spline fitted through their points),
//! arrowheads, landings, and the content: text with its frame and the rules
//! its attachment draws under it, or a block with its attribute values.
//!
//! The entity keeps what it shows in its annotation context, already at the
//! multileader's scale: the text's place, the block's place and scale, the
//! arrow size, the landing gap. Those are drawn as stored. What the entity
//! does not mark as its own override is taken from its MLEADERSTYLE.

use super::arrows::ArrowPlace;
use super::*;
use crate::entities::{
    AttributeEntity, LeaderContentType, LeaderLine, LeaderLinePropertyOverrideFlags,
    LeaderRoot, MText, MultiLeader, MultiLeaderPathType, MultiLeaderPropertyOverrideFlags as Own,
    TextAttachmentDirectionType, TextAttachmentType,
};
use crate::objects::{MultiLeaderStyle, ObjectType};

/// What a multileader draws with, each value the entity's own where it
/// overrides its style (or has none), the style's otherwise.
struct Shown {
    path_type: MultiLeaderPathType,
    dogleg: bool,
    frame: bool,
    arrowhead: Option<Handle>,
    line_color: Color,
    content: LeaderContentType,
}

impl Shown {
    fn of(leader: &MultiLeader, style: Option<&MultiLeaderStyle>) -> Self {
        let own = |flag: Own| style.is_none() || leader.property_override_flags.contains(flag);
        let mut shown = Shown {
            path_type: leader.path_type,
            dogleg: leader.enable_dogleg,
            frame: leader.text_frame,
            arrowhead: leader.arrowhead_handle,
            line_color: leader.line_color,
            content: leader.content_type,
        };
        let Some(style) = style else {
            return shown;
        };
        if !own(Own::PATH_TYPE) {
            shown.path_type = MultiLeaderPathType::from(style.path_type as i16);
        }
        if !own(Own::ENABLE_DOGLEG) {
            shown.dogleg = style.enable_dogleg;
        }
        if !own(Own::TEXT_FRAME) {
            shown.frame = style.text_frame;
        }
        if !own(Own::ARROWHEAD) {
            shown.arrowhead = style.arrowhead_handle;
        }
        if !own(Own::LINE_COLOR) {
            shown.line_color = style.line_color;
        }
        if !own(Own::CONTENT_TYPE) {
            shown.content = LeaderContentType::from(style.content_type as i16);
        }
        shown
    }
}

/// Whether an attachment rules the line of text it holds: `Some(true)` for
/// the top line, `Some(false)` for the bottom one. Values as AutoCAD numbers
/// them: 5 underlines the bottom line, 6 the top line, 8 all of the text
/// (attached by its top line).
fn ruled_line(attachment: TextAttachmentType) -> Option<bool> {
    match attachment as i16 {
        5 => Some(false),
        6 | 8 => Some(true),
        _ => None,
    }
}

/// A box of laid-out text in the text's own axes, from its insertion point:
/// left, bottom, right, top; and the baseline of each line, top first.
struct TextBox {
    sides: [f64; 4],
    baselines: Vec<f64>,
}

impl Compiler<'_> {
    fn mleader_style(&self, leader: &MultiLeader) -> Option<&MultiLeaderStyle> {
        match self.doc.objects.get(&leader.style_handle?)? {
            ObjectType::MultiLeaderStyle(style) => Some(style),
            _ => None,
        }
    }

    /// Where the lines of `text` lie once laid out with the fonts at hand.
    fn text_box(&mut self, text: &MText) -> Option<TextBox> {
        let mut laid = EntityType::MText(Box::new(text.clone())).explode();
        self.layout_mtext_parts(text, &mut laid);
        let (u, v) = mtext_text_axes(text);
        let mut sides = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        let mut baselines: Vec<f64> = Vec::new();
        for part in &laid {
            let EntityType::Text(run) = part else {
                continue;
            };
            if run.value.trim().is_empty() {
                continue;
            }
            let from = run.insertion_point - text.insertion_point;
            let width = self.drawn_width(run);
            let start = from.dot(&u)
                - match run.horizontal_alignment {
                    crate::entities::TextHorizontalAlignment::Center => width / 2.0,
                    crate::entities::TextHorizontalAlignment::Right => width,
                    _ => 0.0,
                };
            let base = from.dot(&v);
            sides = [
                sides[0].min(start),
                sides[1].min(base),
                sides[2].max(start + width),
                sides[3].max(base + run.height.abs()),
            ];
            if !baselines
                .iter()
                .any(|line| (line - base).abs() < 0.25 * run.height.abs())
            {
                baselines.push(base);
            }
        }
        baselines.sort_by(|a, b| b.total_cmp(a));
        (sides[0] <= sides[2]).then_some(TextBox { sides, baselines })
    }

    /// A multileader as it is shown rather than as EXPLODE leaves it.
    pub(in crate::render::compile) fn mleader_parts(
        &mut self,
        leader: &MultiLeader,
    ) -> Vec<EntityType> {
        let shown = Shown::of(leader, self.mleader_style(leader));
        let context = &leader.context;
        let mut line_owner = leader.clone();
        line_owner.line_color = shown.line_color;
        line_owner.enable_dogleg = shown.dogleg;
        let mut parts = Vec::new();

        // The text, in the style the multileader names.
        let mut text = (shown.content == LeaderContentType::MText)
            .then(|| ex::multileader_text(leader))
            .flatten();
        if let Some(text) = &mut text {
            let doc = self.doc;
            let style = context
                .text_style_handle
                .or(leader.text_style_handle)
                .filter(|handle| !handle.is_null())
                .and_then(|handle| doc.text_styles.iter().find(|style| style.handle == handle));
            if let Some(style) = style {
                text.style.clone_from(&style.name);
            }
        }
        let text_box = match &text {
            Some(text) => self.text_box(text),
            None => None,
        };

        if shown.path_type != MultiLeaderPathType::Invisible {
            for root in &context.leader_roots {
                let sideways = root.text_attachment_direction
                    == TextAttachmentDirectionType::Horizontal
                    && leader.text_attachment_direction == TextAttachmentDirectionType::Horizontal;
                let length = root.direction.length();
                let landing = (shown.dogleg
                    && sideways
                    && root.landing_distance > 0.0
                    && length > f64::EPSILON)
                    .then(|| root.direction * (root.landing_distance / length));
                for line in &root.lines {
                    self.mleader_line(
                        &line_owner,
                        &shown,
                        root,
                        line,
                        landing.is_some(),
                        &mut parts,
                    );
                }
                let common = ex::leader_common(&line_owner, None);
                let end = root.connection_point + landing.unwrap_or(Vector3::ZERO);
                if landing.is_some() {
                    parts.push(line_part(root.connection_point, end, &common));
                }
                if let (Some(text), Some(text_box)) = (&text, &text_box) {
                    parts.extend(attachment_rules(
                        leader, root, end, sideways, text, text_box, &common,
                    ));
                }
            }
        }

        if let (Some(text), Some(text_box)) = (&text, &text_box) {
            if shown.frame {
                // The frame stands the landing gap off the text.
                let gap = context.landing_gap.abs();
                let (u, v) = mtext_text_axes(text);
                let [left, bottom, right, top] = text_box.sides;
                let corner = |x: f64, y: f64| text.insertion_point + u * x + v * y;
                let ring = [
                    corner(left - gap, bottom - gap),
                    corner(right + gap, bottom - gap),
                    corner(right + gap, top + gap),
                    corner(left - gap, top + gap),
                ];
                for index in 0..4 {
                    parts.push(line_part(ring[index], ring[(index + 1) % 4], &text.common));
                }
            }
        }
        if shown.content == LeaderContentType::Block {
            parts.extend(self.mleader_block(leader));
        }
        if let Some(text) = text {
            parts.push(EntityType::MText(Box::new(text)));
        }
        if leader.extend_leader_to_text {
            let extensions = self.leader_extensions(leader, &parts);
            parts.extend(extensions);
        }
        parts
    }

    /// One leader line: its arrowhead and its path down to the connection
    /// point, where the landing starts.
    fn mleader_line(
        &self,
        leader: &MultiLeader,
        shown: &Shown,
        root: &LeaderRoot,
        line: &LeaderLine,
        lands: bool,
        parts: &mut Vec<EntityType>,
    ) {
        let common = ex::leader_common(leader, Some(line));
        let mut path = ex::leader_line_path(leader, root, line);
        if path.len() < 2 {
            return;
        }
        let spline = path.len() >= 3
            && if line
                .override_flags
                .contains(LeaderLinePropertyOverrideFlags::PATH_TYPE)
            {
                line.path_type == MultiLeaderPathType::Spline
            } else {
                shown.path_type == MultiLeaderPathType::Spline
                    || line.path_type == MultiLeaderPathType::Spline
            };
        let size = ex::line_arrowhead_size(leader, line);
        let first = path[1] - path[0];
        let reach = first.length();
        // An arrow longer than the segment it stands on is left out.
        if size > 0.0 && reach >= size {
            let handle = if line
                .override_flags
                .contains(LeaderLinePropertyOverrideFlags::ARROWHEAD)
            {
                line.arrowhead_handle
            } else {
                shown.arrowhead
            };
            let pointing = first * (-1.0 / reach);
            let place = ArrowPlace {
                tip: path[0],
                pointing,
                normal: ex::plane_normal(leader),
                size,
            };
            let (arrow, trim) = self.arrowhead(handle.unwrap_or(Handle::NULL), "", &place, &common);
            parts.extend(arrow);
            if !spline {
                path[0] = path[0] - pointing * (trim * size);
            }
        }
        if spline {
            // Into the landing along its direction, so the two meet smoothly.
            let arrival = if lands { root.direction } else { Vector3::ZERO };
            if let Some(curve) = fitted_spline(&path, Vector3::ZERO, arrival, &common) {
                parts.push(curve);
                return;
            }
        }
        for (segment, pair) in path.windows(2).enumerate() {
            let breaks = ex::leader_line_breaks(line, segment);
            ex::emit_broken_leader_segment(pair[0], pair[1], &breaks, &common, parts);
        }
    }

    /// Block content: the block at the content's place, scale and rotation,
    /// its attributes showing the multileader's values.
    fn mleader_block(&self, leader: &MultiLeader) -> Option<EntityType> {
        let doc = self.doc;
        let context = &leader.context;
        // A DXF gives a handle that names nothing as 0.
        let named = |handle: Option<Handle>| handle.filter(|handle| !handle.is_null());
        let handle =
            named(context.block_content_handle).or_else(|| named(leader.block_content_handle))?;
        let record = doc
            .block_records
            .iter()
            .find(|record| record.handle == handle)?;
        let scale = context.block_content_scale;
        let mut insert = Insert::new(record.name.clone(), context.block_content_location)
            .with_scale(scale.x, scale.y, scale.z)
            .with_rotation(context.block_rotation);
        insert.normal = unit_normal(context.block_content_normal);
        insert.insert_point = to_ocs(insert.normal, context.block_content_location);
        insert.common = colored(&leader.common, context.block_content_color);
        let placed =
            Transform::from_translation(record.base_point * -1.0).then(&insert.get_transform());
        for attribute in &leader.block_attributes {
            let Some(EntityType::AttributeDefinition(definition)) = attribute
                .attribute_definition_handle
                .and_then(|handle| doc.get_entity(handle))
            else {
                continue;
            };
            let mut value = EntityType::AttributeEntity(Box::new(AttributeEntity::from_definition(
                definition,
                Some(attribute.text.clone()),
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

/// The rules an attachment draws along the text: under the line the leader
/// holds (the landing running on to the far end of the text), under every
/// line for "underline all", and across the text for a top or bottom
/// attachment with a line.
fn attachment_rules(
    leader: &MultiLeader,
    root: &LeaderRoot,
    landing_end: Vector3,
    sideways: bool,
    text: &MText,
    text_box: &TextBox,
    common: &EntityCommon,
) -> Vec<EntityType> {
    let context = &leader.context;
    let (u, v) = mtext_text_axes(text);
    let [left, _, right, _] = text_box.sides;
    let at = |x: f64, y: f64| text.insertion_point + u * x + v * y;
    let from = landing_end - text.insertion_point;
    let (start, level) = (from.dot(&u), from.dot(&v));
    let mut rules = Vec::new();
    if !sideways {
        // Above the text the top attachment holds, below it the bottom one.
        let above = level > text_box.sides[3];
        let attachment = if above {
            context.text_top_attachment
        } else {
            context.text_bottom_attachment
        };
        if attachment == TextAttachmentType::CenterOfTextOverline {
            rules.push(line_part(at(left, level), at(right, level), common));
        }
        return rules;
    }
    let length = root.direction.length();
    if length <= f64::EPSILON {
        return rules;
    }
    // The leader stands left of the text when its landing runs along it.
    let from_left = root.direction.dot(&u) >= 0.0;
    let attachment = if from_left {
        context.text_left_attachment
    } else {
        context.text_right_attachment
    };
    let Some(top_line) = ruled_line(attachment) else {
        return rules;
    };
    let far = if from_left { right } else { left };
    if (far - start).abs() > 1e-9 {
        rules.push(line_part(landing_end, at(far, level), common));
    }
    if attachment as i16 == 8 && top_line {
        // The same distance under every other line of the text.
        let Some(first) = text_box.baselines.first() else {
            return rules;
        };
        let under = first - level;
        for baseline in text_box.baselines.iter().skip(1) {
            rules.push(line_part(
                at(left, baseline - under),
                at(right, baseline - under),
                common,
            ));
        }
    }
    rules
}
