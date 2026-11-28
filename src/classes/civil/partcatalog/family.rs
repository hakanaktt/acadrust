//! A part family's table: the `<name>.xml` a catalog manifest's `TableRef`
//! names, the `LandPart` "Part Table" the Part Builder UI edits.
//!
//! ```text
//! <LandPart desc="Part Table" fixColumn="C1">
//!   <ColumnConstView ...>            the Part Builder recipe display
//!     <Recipe>aecc….dwg</Recipe>     the family's parametric DWG
//!   <ColumnUnique name="UUID">       the rows' primary key: one
//!     <RowUnique id="r2">B5930E3F-…  <RowUnique> per row; its value is the
//!                                    in-DWG part definition's BTRowID
//!   <Column name="PID" unit="inch" context="PipeInnerDiameter" …>
//!     <Row id="r2">18.0000</Row>     one cell per <RowUnique> id
//!   <ColumnConstList name="ACMan">   the cell's choices (<Item>s); a
//!                                    structure table with no
//!                                    <ColumnUnique> enumerates its sizes
//!                                    as the cross-product of its lists
//!   <ColumnRangeList name="SRS">     Min / Max / Default <Item>s
//!   <ColumnConst name="PrtNm">…</ColumnConst>   one constant for all rows
//!   <ColumnCalc name="PrtSN">FormatNumber($PID,0) + …</ColumnCalc>
//! ```
//!
//! A row resolves its columns by role: a `Column` by its `<Row>` cell, a
//! `ColumnConst` as its constant, a `ColumnConstList` as the picked `<Item>`
//! (the first one when the row carries no pick — the census's ACMan gate
//! reads item 0), a `ColumnRangeList` as its Default, and a `ColumnCalc` by
//! evaluating its expression against the row's resolved columns (see
//! [`expr`]).
//!
//! Row GUIDs are reused across family tables (the PVC table and the metric
//! concrete table share 0C717102-…), so a BTRowID only identifies a row
//! within the family its own part definition names.

use super::expr::{self, Vars};
use crate::classes::civil::pkt::xml::Element;
use crate::error::DxfError;

fn fail(m: impl Into<String>) -> DxfError {
    DxfError::Parse(format!("part table: {}", m.into()))
}

/// A part table cell's value.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Value {
    Text(String),
    Number(f64),
    Flag(bool),
}

impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Text(t) => write!(f, "{t:?}"),
            Value::Number(n) => write!(f, "{n}"),
            Value::Flag(b) => write!(f, "{b}"),
        }
    }
}

impl Value {
    fn parse(data_type: &str, text: &str) -> Result<Value, DxfError> {
        match data_type {
            "string" => Ok(Value::Text(text.to_string())),
            "float" => text.parse::<f64>().map(Value::Number).map_err(|_| fail(format!("float {text:?}"))),
            "int" => text.parse::<i64>().map(|i| Value::Number(i as f64)).map_err(|_| fail(format!("int {text:?}"))),
            "bool" => match text {
                "0" | "false" => Ok(Value::Flag(false)),
                "1" | "true" => Ok(Value::Flag(true)),
                _ => Err(fail(format!("bool {text:?}"))),
            },
            other => Err(fail(format!("unknown dataType {other:?}"))),
        }
    }

    /// The number a length, diameter or coefficient carries (`None` for a
    /// text or flag).
    pub fn number(&self) -> Option<f64> {
        match self {
            Value::Number(n) => Some(*n),
            _ => None,
        }
    }

    /// The text an identity or size name carries (`None` for a number or
    /// flag).
    pub fn text(&self) -> Option<&str> {
        match self {
            Value::Text(t) => Some(t.as_str()),
            _ => None,
        }
    }
}

/// What a column holds (see the module docs).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Role {
    /// `ColumnUnique`: the rows' primary key.
    #[default]
    Unique,
    /// `Column`: one cell per row.
    Cell,
    /// `ColumnConst`: one constant for all rows.
    Const,
    /// `ColumnConstList`: the cell's choices, or (in a table without a
    /// `ColumnUnique`) one axis of the rows' cross-product.
    Choices,
    /// `ColumnRangeList`: the cell's Min / Max / Default.
    Range,
    /// `ColumnCalc`: an expression over the row's other columns.
    Calc,
}

/// One column of a part table.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Column {
    /// Short code (`PID`, `WTh`, `PrtNm`, ...): the name an expression's
    /// `$name` and the in-DWG part data field's code use.
    pub name: String,
    /// Column id (`C1`, `CCL1`, `CCA0`).
    pub id: String,
    pub description: String,
    /// `string`, `float`, `int` or `bool`.
    pub data_type: String,
    /// `inch`, `mm`, ...; empty for unitless columns.
    pub unit: String,
    /// Context name (`PipeInnerDiameter`, `Catalog_PartSizeName`, ...) —
    /// the name the in-DWG part data field's context uses.
    pub context: String,
    /// The context's index within its column set (`BodyGeometry_Diameter`
    /// counts 1, 2, 3).
    pub index: u32,
    pub visible: bool,
    pub role: Role,
    /// The column's constant (`Const`), choice values (`Choices`), range
    /// Min/Max/Default (`Range`), or nothing (`Unique`, `Cell`, `Calc`).
    pub values: Vec<Value>,
    /// `ColumnCalc` only: the expression as written.
    pub expression: String,
}

impl Column {
    /// An attribute by its name; `ColumnUnique` spells the data-type
    /// attribute `datatype`, the other columns `dataType`.
    fn attr(e: &Element, name: &str) -> String {
        let v = e.get(name).or_else(|| (name == "dataType").then(|| e.get("datatype")).flatten());
        v.unwrap_or_default().to_string()
    }

    fn parse(e: &Element) -> Result<Column, DxfError> {
        let mut c = Column {
            name: Self::attr(e, "name"),
            id: Self::attr(e, "id"),
            description: Self::attr(e, "desc"),
            data_type: Self::attr(e, "dataType"),
            unit: Self::attr(e, "unit"),
            context: Self::attr(e, "context"),
            index: Self::attr(e, "index").parse().unwrap_or(0),
            visible: Self::attr(e, "visible") == "1",
            ..Default::default()
        };
        if c.name.is_empty() {
            return Err(fail("column without a name"));
        }
        c.role = match e.name.as_str() {
            "ColumnUnique" => Role::Unique,
            "Column" => Role::Cell,
            "ColumnConst" => {
                c.values = vec![Value::parse(&c.data_type, &e.inner_text())?];
                Role::Const
            }
            "ColumnConstList" => {
                c.values = Self::items(e, &c)?;
                Role::Choices
            }
            "ColumnRangeList" => {
                c.values = Self::items(e, &c)?;
                Role::Range
            }
            "ColumnCalc" => {
                c.expression = e.inner_text();
                Role::Calc
            }
            other => return Err(fail(format!("unknown column form <{other}>"))),
        };
        Ok(c)
    }

    fn items(e: &Element, c: &Column) -> Result<Vec<Value>, DxfError> {
        e.elements().map(|i| Value::parse(&c.data_type, &i.inner_text())).collect()
    }
}

/// Where a row sits in its table: a keyed table addresses rows by their
/// `ColumnUnique` index, a cross-product table by one pick per `Choices`
/// column, in column order.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RowAddress {
    Keyed(usize),
    Picks(Vec<usize>),
}

/// A part family's table (see the module docs).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PartFamily {
    /// The family's own name: its manifest entry's, and the
    /// `Catalog_PartName` constant's (`PrtNm`).
    pub name: String,
    /// The parametric recipe DWG the `ColumnConstView` names.
    pub recipe: String,
    pub columns: Vec<Column>,
    /// The `ColumnUnique` values, in document order; empty for the
    /// cross-product tables (the structure families).
    pub row_ids: Vec<String>,
    /// The `Cell` columns' values, in `columns` order, `row_ids` per column.
    cells: Vec<Vec<Value>>,
}

impl PartFamily {
    /// Parses a `LandPart` part table document.
    pub fn parse(text: &str) -> Result<PartFamily, DxfError> {
        let root = crate::classes::civil::pkt::xml::parse(text).map_err(fail)?;
        if root.name != "LandPart" {
            return Err(fail(format!("root element <{}>, expected <LandPart>", root.name)));
        }
        let mut f = PartFamily::default();
        for e in root.elements() {
            match e.name.as_str() {
                "ColumnConstView" => {
                    if let Some(r) = e.first("Recipe") {
                        f.recipe = r.inner_text();
                    }
                }
                "ColumnUnique" => {
                    f.row_ids = e.elements().filter(|r| r.name == "RowUnique").map(|r| r.inner_text()).collect();
                    f.columns.push(Column::parse(e)?);
                }
                "Column" => {
                    let c = Column::parse(e)?;
                    let cells = e
                        .elements()
                        .filter(|r| r.name == "Row")
                        .map(|r| Value::parse(&c.data_type, &r.inner_text()).map_err(|e| fail(format!("row {}: {e}", r.get("id").unwrap_or_default()))))
                        .collect::<Result<Vec<_>, _>>()?;
                    f.cells.push(cells);
                    f.columns.push(c);
                }
                "ColumnConst" | "ColumnConstList" | "ColumnRangeList" | "ColumnCalc" => f.columns.push(Column::parse(e)?),
                "Desc" | "Images" => {}
                other => return Err(fail(format!("unknown part table form <{other}>"))),
            }
        }
        f.name = f
            .columns
            .iter()
            .find(|c| c.role == Role::Const && c.name == "PrtNm")
            .and_then(|c| c.values.first())
            .and_then(Value::text)
            .unwrap_or_default()
            .to_string();
        if f.row_ids.is_empty() && f.columns.iter().any(|c| c.role == Role::Cell) {
            // A `Column` without a `ColumnUnique` to key its cells: the
            // rows exist but their addresses do not.
            return Err(fail("a Column without a ColumnUnique"));
        }
        for (k, cells) in f.cells.iter().enumerate() {
            if !f.row_ids.is_empty() && cells.len() != f.row_ids.len() {
                let name = f.columns.iter().filter(|c| c.role == Role::Cell).nth(k).map(|c| c.name.as_str()).unwrap_or("?");
                return Err(fail(format!("column {name} has {} cells for {} rows", cells.len(), f.row_ids.len())));
            }
        }
        Ok(f)
    }

    /// The `Cell` column named `name`, and its index in `columns`.
    fn cell_column(&self, name: &str) -> Option<(usize, usize)> {
        self.columns.iter().enumerate().filter(|(_, c)| c.role == Role::Cell).enumerate()
            .find(|(_, (_, c))| c.name == name)
            .map(|(k, (j, _))| (j, k))
    }

    /// The `Choices` columns' pick counts, in column order.
    fn choice_sizes(&self) -> Vec<usize> {
        self.columns.iter().filter(|c| c.role == Role::Choices).map(|c| c.values.len()).collect()
    }

    /// The number of rows the table resolves.
    pub fn row_count(&self) -> usize {
        if !self.row_ids.is_empty() {
            return self.row_ids.len();
        }
        self.choice_sizes().iter().fold(1usize, |n, s| n.saturating_mul((*s).max(1)))
    }

    /// The row at `address` (`None` when it is out of range).
    pub fn row(&self, address: &RowAddress) -> Option<Row<'_>> {
        let ok = match address {
            RowAddress::Keyed(k) => *k < self.row_ids.len(),
            RowAddress::Picks(picks) => {
                let sizes = self.choice_sizes();
                picks.len() == sizes.len() && picks.iter().zip(&sizes).all(|(p, s)| p < s)
            }
        };
        ok.then_some(Row { family: self, address: address.clone() })
    }

    /// The row whose `ColumnUnique` value is `id` (case-insensitive, as the
    /// in-DWG snapshots print the GUID upper case and the table mixed).
    pub fn row_by_unique(&self, id: &str) -> Option<Row<'_>> {
        self.row_ids.iter().position(|r| r.eq_ignore_ascii_case(id)).map(|k| Row { family: self, address: RowAddress::Keyed(k) })
    }

    /// Every row, in table order (keyed tables by `ColumnUnique`, others as
    /// the `Choices` columns' cross-product, the last column counting
    /// fastest).
    pub fn rows(&self) -> impl Iterator<Item = Row<'_>> {
        (0..self.row_count()).filter_map(move |k| {
            let address = if self.row_ids.is_empty() {
                let sizes = self.choice_sizes();
                let mut picks = vec![0usize; sizes.len()];
                let mut rest = k;
                for (p, s) in picks.iter_mut().zip(sizes.iter().rev()) {
                    *p = rest % s.max(&1);
                    rest /= s.max(&1);
                }
                picks.reverse();
                RowAddress::Picks(picks)
            } else {
                RowAddress::Keyed(k)
            };
            self.row(&address)
        })
    }

    /// The column named `name`, whatever its role.
    pub fn column(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.name == name)
    }

    /// The first column whose context is `context` (the name the in-DWG
    /// part data fields use: `PipeInnerDiameter`, `Catalog_PartSizeName`).
    pub fn column_by_context(&self, context: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.context == context)
    }
}

/// One resolved row of a part family (see [`PartFamily`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Row<'a> {
    family: &'a PartFamily,
    address: RowAddress,
}

impl<'a> Row<'a> {
    /// The row's `ColumnUnique` value — the in-DWG part definition's
    /// `BTRowID` (`None` for a cross-product row).
    pub fn unique_id(&self) -> Option<&str> {
        match &self.address {
            RowAddress::Keyed(k) => self.family.row_ids.get(*k).map(String::as_str),
            RowAddress::Picks(_) => None,
        }
    }

    /// The value a column resolves to for this row: the cell, constant,
    /// pick, range default or calculated result (see the module docs). A
    /// `Cell` column has nothing to resolve in a cross-product row.
    pub fn value(&self, name: &str) -> Result<Value, DxfError> {
        self.resolve(name, &mut Vec::new())
    }

    fn resolve(&self, name: &str, seen: &mut Vec<String>) -> Result<Value, DxfError> {
        let f = self.family;
        let Some(c) = f.column(name) else {
            return Err(fail(format!("no column {name}")));
        };
        match &c.role {
            Role::Unique => match &self.address {
                RowAddress::Keyed(k) => Ok(Value::Text(f.row_ids[*k].clone())),
                RowAddress::Picks(_) => Err(fail("no unique key")),
            },
            Role::Cell => {
                let Some((j, k)) = f.cell_column(name) else {
                    return Err(fail(format!("column {} keeps no cells", c.name)));
                };
                let RowAddress::Keyed(row) = &self.address else {
                    return Err(fail(format!("column {} has no cell for a cross-product row", c.name)));
                };
                f.cells[k].get(*row).cloned().ok_or_else(|| fail(format!("column {} cell {} missing", c.name, j)))
            }
            Role::Const => c.values.first().cloned().ok_or_else(|| fail(format!("column {} has no constant", c.name))),
            Role::Choices => {
                // A keyed row carries no pick: the first item is the
                // catalog's default.
                let pick = match &self.address {
                    RowAddress::Picks(picks) => {
                        let k = f.columns.iter().filter(|c| c.role == Role::Choices).position(|x| x.name == name).unwrap_or(0);
                        picks.get(k).copied()
                    }
                    RowAddress::Keyed(_) => None,
                };
                c.values.get(pick.unwrap_or(0)).cloned().ok_or_else(|| fail(format!("column {} has no choices", c.name)))
            }
            Role::Range => c.values.get(2).or_else(|| c.values.first()).cloned().ok_or_else(|| fail(format!("column {} has no range", c.name))),
            Role::Calc => {
                if seen.iter().any(|s| s == name) {
                    return Err(fail(format!("column {} calculates itself", c.name)));
                }
                seen.push(name.to_string());
                let v = expr::eval(&c.expression, &RowVars { row: self, seen });
                seen.pop();
                v
            }
        }
    }

    /// The value of the first column whose context is `context`.
    pub fn context_value(&self, context: &str) -> Result<Value, DxfError> {
        let Some(c) = self.family.column_by_context(context) else {
            return Err(fail(format!("no column in context {context}")));
        };
        self.value(&c.name)
    }

    /// The row's part size name: the `Catalog_PartSizeName` column's
    /// calculated text (the in-DWG part definition's `PrtSN`).
    pub fn size_name(&self) -> Result<String, DxfError> {
        match self.context_value("Catalog_PartSizeName")? {
            Value::Text(t) => Ok(t),
            v => Err(fail(format!("size name {v}"))),
        }
    }
}

/// Resolves an expression's `$name` against the row's columns.
struct RowVars<'r, 'a> {
    row: &'r Row<'a>,
    seen: &'r [String],
}

impl Vars for RowVars<'_, '_> {
    fn get(&self, name: &str) -> Option<Value> {
        (self.row.family.column(name).is_some() && !self.seen.contains(&name.to_string())).then(|| self.row.value(name).ok())?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The semantic gate's family, trimmed to the gate's row and its
    /// neighbours (the installed table's values, verbatim).
    fn concrete_pipe() -> PartFamily {
        PartFamily::parse(
            r#"<LandPart desc="Part Table" version="1.0" fixColumn="C1">
  <ColumnUnique desc="Primary Key" datatype="string" name="UUID" visible="0">
    <RowUnique id="r1">7499EFD3-99D4-406A-856D-9B38F9A53DBF</RowUnique>
    <RowUnique id="r2">B5930E3F-A457-4877-8037-67F3F4B28A88</RowUnique>
    <RowUnique id="r3">EB43EF50-9979-4A3C-BB0A-EDAAF48608B8</RowUnique>
  </ColumnUnique>
  <Column desc="Inner Pipe Diameter" dataType="float" unit="inch" name="PID" id="C1" visible="1" context="PipeInnerDiameter" index="0">
    <Row id="r1">15.0000</Row>
    <Row id="r2">18.0000</Row>
    <Row id="r3">21.0000</Row>
  </Column>
  <Column desc="Wall Thickness" dataType="float" unit="inch" name="WTh" id="C2" visible="1" context="WallThickness" index="0">
    <Row id="r1">2.2500</Row>
    <Row id="r2">2.5000</Row>
    <Row id="r3">2.7500</Row>
  </Column>
  <ColumnConstList desc="Manning Coefficient" dataType="float" unit="" name="ACMan" id="CCL1" visible="1" context="FlowAnalysis_Manning" index="0">
    <Item id="i0">0.0130</Item>
    <Item id="i1">0.0090</Item>
  </ColumnConstList>
  <ColumnConst desc="Part Name" dataType="string" unit="" name="PrtNm" id="CC3" visible="0" context="Catalog_PartName" index="0">AeccCircularConcretePipe_Imperial</ColumnConst>
  <ColumnCalc desc="Part Size Name" dataType="string" unit="" name="PrtSN" id="CCA0" visible="1" context="Catalog_PartSizeName" index="0">FormatNumber($PID,0) + " inch Concrete Pipe"</ColumnCalc>
  <ColumnCalc desc="Body Diameter  1" dataType="float" unit="inch" name="BdyD1" id="CCA1" visible="0" context="BodyGeometry_Diameter" index="1">$PID</ColumnCalc>
</LandPart>"#,
        )
        .unwrap()
    }

    #[test]
    fn keyed_rows_resolve_to_the_catalog_digits() {
        let f = concrete_pipe();
        assert_eq!(f.name, "AeccCircularConcretePipe_Imperial");
        assert_eq!(f.row_count(), 3);
        let r = f.row_by_unique("B5930E3F-A457-4877-8037-67F3F4B28A88").unwrap();
        assert_eq!(r.unique_id(), Some("B5930E3F-A457-4877-8037-67F3F4B28A88"));
        // The gate, to the digits: f64 equality on every value.
        assert_eq!(r.value("PID").unwrap(), Value::Number(18.0));
        assert_eq!(r.value("WTh").unwrap(), Value::Number(2.5));
        assert_eq!(r.value("ACMan").unwrap(), Value::Number(0.013));
        assert_eq!(r.value("PrtNm").unwrap(), Value::Text("AeccCircularConcretePipe_Imperial".into()));
        assert_eq!(r.size_name().unwrap(), "18 inch Concrete Pipe");
        assert_eq!(r.context_value("BodyGeometry_Diameter").unwrap(), Value::Number(18.0));
        // Context lookups carry the field's unit story.
        let c = f.column_by_context("PipeInnerDiameter").unwrap();
        assert_eq!((c.unit.as_str(), c.index), ("inch", 0));
        // Neighbouring rows keep their own cells.
        let r1 = f.row_by_unique("7499EFD3-99D4-406A-856D-9B38F9A53DBF").unwrap();
        assert_eq!(r1.size_name().unwrap(), "15 inch Concrete Pipe");
        // A GUID the table does not hold names no row.
        assert!(f.row_by_unique("1815E08D-5B6A-42B0-8711-3F4839A38301").is_none());
    }

    /// The concentric cylinder structure's size set (the installed
    /// table's lists, trimmed).
    pub(crate) fn concentric_cylinder() -> PartFamily {
        PartFamily::parse(
            r#"<LandPart desc="Part Table" version="1.0" fixColumn="C1">
  <ColumnConstList desc="Inner Structure Diameter" dataType="float" unit="inch" name="SID" id="CCL1" visible="1" context="StructInnerDiameter" index="0">
    <Item id="i0">48.0000</Item>
    <Item id="i1">60.0000</Item>
  </ColumnConstList>
  <ColumnConstList desc="Cone Height" dataType="float" unit="inch" name="SCH" id="CCL2" visible="1" context="StructConeHeight" index="0">
    <Item id="i0">24.0000</Item>
    <Item id="i1">36.0000</Item>
  </ColumnConstList>
  <ColumnConstList desc="Wall Thickness" dataType="float" unit="inch" name="WTh" id="CCL3" visible="1" context="WallThickness" index="0">
    <Item id="i0">5.0000</Item>
  </ColumnConstList>
  <ColumnRangeList desc="Rim to Sump Height" dataType="float" unit="inch" name="SRS" id="CCR1" visible="1" context="StructRimToSumpHeight" index="0">
    <Item id="i0" rangeVal="Min">12.0000</Item>
    <Item id="i1" rangeVal="Max">6000.0000</Item>
    <Item id="i2" rangeVal="Default">60.0000</Item>
  </ColumnRangeList>
  <ColumnConst desc="Barrel Pipe Clearance" dataType="float" unit="inch" name="SBPC" id="CC11" visible="1" context="StructBarrelPipeClearance" index="0">6.0000</ColumnConst>
  <ColumnCalc desc="Part Size Name" dataType="string" unit="" name="PrtSN" id="CCA0" visible="1" context="Catalog_PartSizeName" index="0">"Concentric Structure " + FormatNumber($SID,0) + " dia " + FormatNumber($WTh,0) + " wall"</ColumnCalc>
  <ColumnCalc desc="Structure Diameter" dataType="float" unit="inch" name="SBSD" id="CCA6" visible="1" context="StructDiameter" index="0">$SID + (2.0 * $WTh)</ColumnCalc>
</LandPart>"#,
        )
        .unwrap()
    }

    #[test]
    fn cross_product_rows_resolve_their_picks() {
        let f = concentric_cylinder();
        assert_eq!(f.row_count(), 4);
        // The last `Choices` column counts fastest: SID 48 twice, then 60.
        let names: Vec<String> = f.rows().map(|r| r.size_name().unwrap()).collect();
        assert_eq!(
            names,
            [
                "Concentric Structure 48 dia 5 wall",
                "Concentric Structure 48 dia 5 wall",
                "Concentric Structure 60 dia 5 wall",
                "Concentric Structure 60 dia 5 wall",
            ]
        );
        let rows: Vec<_> = f.rows().collect();
        assert_eq!(rows[0].value("SID").unwrap(), Value::Number(48.0));
        assert_eq!(rows[2].value("SID").unwrap(), Value::Number(60.0));
        // Constants and range defaults resolve for every row.
        assert_eq!(rows[2].value("SBPC").unwrap(), Value::Number(6.0));
        assert_eq!(rows[2].value("SRS").unwrap(), Value::Number(60.0));
        assert_eq!(rows[2].value("SBSD").unwrap(), Value::Number(70.0));
        // A cross-product row has no unique key.
        assert_eq!(rows[0].unique_id(), None);
        // Out-of-range picks name no row.
        assert!(f.row(&RowAddress::Picks(vec![2, 0])).is_none());
        assert!(f.row(&RowAddress::Picks(vec![0])).is_none());
    }

    #[test]
    fn unknown_table_forms_fail() {
        assert!(PartFamily::parse("<NotAPartTable/>").is_err());
        assert!(PartFamily::parse(r#"<LandPart><Wobble/></LandPart>"#).is_err());
        assert!(PartFamily::parse(r#"<LandPart><ColumnConst name="X" dataType="float">abc</ColumnConst></LandPart>"#).is_err());
        assert!(PartFamily::parse(r#"<LandPart><Column name="PID" dataType="float" context="C"><Row id="r0">1.0</Row></Column></LandPart>"#).is_err());
    }
}

