//! Dynamic text field (`AcDbField`) evaluation engine.
//!
//! The library owns the field **language** (the DIESEL macro language and the
//! `AcVar` named fields), the field **structure** (the container → child → host
//! linkage recovered from object owners), and all the pure date math. It does
//! **not** read the system clock, the OS user, or environment variables — those
//! come from a caller-supplied [`FieldContext`], so the engine stays
//! deterministic and platform-neutral (no `std::time`, `getenv`, or web deps in
//! the core library).
//!
//! A field-hosting entity (usually an MTEXT) stores only the *cached* evaluated
//! text, frozen at the last save. [`resolve`] recomputes it against the current
//! context. Anything it can't evaluate — an unknown `getvar`, an unsupported
//! evaluator (`AcExpr` table sums, `AcObjProp` object properties) — yields
//! `None`, and the caller keeps the cached text.

use crate::document::{CadDocument, FieldDef};
use crate::entities::table::{CellType, CellValue, CellValueType, Table};
use crate::entities::{EntityCommon, EntityType, LeaderContentType};
use crate::objects::{Dictionary, Field, FieldChildValue, FieldList, ObjectType};
use crate::types::Handle;
use std::fmt::Write as _;

/// Environment values the field engine cannot derive from the document alone.
/// Implemented by the host application; every method has a "don't know" default
/// (`None` / epoch) so a minimal host only needs [`now_julian`](FieldContext::now_julian).
pub trait FieldContext {
    /// "Now" as an astronomical Julian date. Drives `$(getvar,date)` /
    /// `$(getvar,cdate)`, `$(edtime,...)` on the current time, `$(time)`, and
    /// the `Date` AcVar field.
    fn now_julian(&self) -> f64;
    fn file_times(&self) -> Option<(f64, f64)> {
        None
    }
    fn plotting(&self) -> bool {
        false
    }
    /// Current user / login name (`\AcVar Login`, `$(getvar,loginname)`).
    fn login(&self) -> Option<String> {
        None
    }
    /// OS environment variable (`$(getenv,name)`).
    fn getenv(&self, _name: &str) -> Option<String> {
        None
    }
    /// Any other system variable the host can answer (`$(getvar,name)`) beyond
    /// the ones the engine resolves itself. `None` keeps the cached field text.
    fn getvar(&self, _name: &str) -> Option<String> {
        None
    }
    fn file_size(&self) -> Option<u64> {
        None
    }
    fn date_locale(&self) -> DateLocale {
        DateLocale::default()
    }
    fn sheet_sets(
        &self,
        _f: &mut dyn FnMut(&crate::sheet_set::SheetSetDatabase) -> Option<String>,
    ) -> Option<String> {
        None
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DateLocale {
    pub months: [String; 12],
    pub months_abbr: [String; 12],
    pub days: [String; 7],
    pub days_abbr: [String; 7],
    pub am: String,
    pub pm: String,
    pub short_date: String,
    pub long_date: String,
    pub long_time: String,
}

impl Default for DateLocale {
    fn default() -> Self {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let months = s(&[
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ]);
        let days = s(&[
            "Sunday",
            "Monday",
            "Tuesday",
            "Wednesday",
            "Thursday",
            "Friday",
            "Saturday",
        ]);
        let abbr = |v: &[String]| {
            v.iter()
                .map(|x| x.chars().take(3).collect::<String>())
                .collect::<Vec<_>>()
        };
        Self {
            months_abbr: abbr(&months).try_into().unwrap(),
            days_abbr: abbr(&days).try_into().unwrap(),
            months: months.try_into().unwrap(),
            days: days.try_into().unwrap(),
            am: "AM".into(),
            pm: "PM".into(),
            short_date: "M/d/yyyy".into(),
            long_date: "dddd, MMMM d, yyyy".into(),
            long_time: "h:mm:ss tt".into(),
        }
    }
}

/// Re-evaluate the field hosted by entity `host` (usually an MTEXT), returning
/// fresh display text, or `None` when the entity hosts no field or the field
/// can't be fully evaluated (the caller then keeps the cached text).
pub fn resolve(doc: &CadDocument, host: Handle, ctx: &dyn FieldContext) -> Option<String> {
    if doc.fields.is_empty() {
        return None;
    }
    let container = container_for_host(doc, host)?;
    eval_field(doc, container, ctx, host)
}

/// Re-evaluate one specific field object for a known host.
///
/// Table cells reference their FIELD directly rather than through the single
/// `_text` container used by MTEXT. Exposing this narrow entry point lets a
/// host render those cells without guessing which field belongs to them.
pub fn resolve_handle(
    doc: &CadDocument,
    field_handle: Handle,
    host: Handle,
    ctx: &dyn FieldContext,
) -> Option<String> {
    let field = doc.fields.get(&field_handle)?;
    eval_field(doc, field, ctx, host)
}

// ── linkage ────────────────────────────────────────────────────────────────

/// Owner of an *object* handle (field / dictionary / other object). `None` when
/// the handle is not an object — i.e. it is an entity (the field's host).
fn owner_of(doc: &CadDocument, h: Handle) -> Option<Handle> {
    if let Some(f) = doc.fields.get(&h) {
        return Some(f.owner);
    }
    match doc.objects.get(&h)? {
        ObjectType::Dictionary(d) => Some(d.owner),
        ObjectType::Unknown { owner, .. } => Some(*owner),
        other => other.toolset_record().map(|(_, object)| object.owner),
    }
}

/// Walk the owner chain up from a container field until the owner is not an
/// object — that handle is the host entity.
fn host_of(doc: &CadDocument, container: &FieldDef) -> Option<Handle> {
    let mut h = container.handle;
    for _ in 0..12 {
        let o = owner_of(doc, h)?;
        if owner_of(doc, o).is_none() {
            return Some(o);
        }
        h = o;
    }
    None
}

fn container_for_host(doc: &CadDocument, host: Handle) -> Option<&FieldDef> {
    doc.fields
        .values()
        .find(|f| f.evaluator == "_text" && host_of(doc, f) == Some(host))
}

// ── evaluation ─────────────────────────────────────────────────────────────

fn eval_field(
    doc: &CadDocument,
    field: &FieldDef,
    ctx: &dyn FieldContext,
    host: Handle,
) -> Option<String> {
    match field.evaluator.as_str() {
        "_text" => eval_template(doc, field, ctx, host),
        e if e.starts_with("AcVar") => eval_acvar(doc, &field.code, ctx, host),
        "AcDiesel" => {
            let expr = field
                .code
                .strip_prefix("\\AcDiesel ")
                .unwrap_or(&field.code)
                .trim();
            diesel_eval(doc, expr, ctx)
        }
        // AcExpr — a table cell formula (Sum/Average/… over A1-style cell refs).
        "AcExpr" => eval_acexpr(doc, field, ctx, host),
        // AcObjProp[.ver] — a property of a referenced object.
        e if e.starts_with("AcObjProp") => eval_acobjprop(doc, field, host),
        // AcSm[.16.2] — a property of the drawing's sheet in its sheet set.
        e if e.starts_with("AcSm") => {
            let layout = host_layout(doc, host, ctx).map(|l| l.name.as_str());
            crate::sheet_set::eval_acsm(doc, &field.code, ctx, layout, text_case)
        }
        // AcCount / AcCount2 — block counts (see `crate::count`).
        "AcCount" | "AcCount2" => Some(crate::count::evaluate(doc, &field.code)),
        _ => None,
    }
}

/// Substitute each `%<\_FldIdx N>%` marker in a container's template with the
/// evaluation of its Nth child field, keeping the surrounding MTEXT codes.
#[expect(
    clippy::string_slice,
    reason = "offsets come from `find` on the same string plus ASCII delimiter lengths"
)]
fn eval_template(
    doc: &CadDocument,
    container: &FieldDef,
    ctx: &dyn FieldContext,
    host: Handle,
) -> Option<String> {
    let children = child_fields(doc, container.handle);
    // MTEXT contents escape backslashes (a path `C:\x` is stored as `C:\\x`).
    let mtext = matches!(doc.get_entity(host), Some(EntityType::MText(_)));

    let mut out = String::new();
    let mut rest = container.code.as_str();
    while let Some(p) = rest.find("%<") {
        out.push_str(&rest[..p]);
        let after = &rest[p..];
        let Some(end) = after.find(">%") else {
            out.push_str(after);
            return Some(out);
        };
        let marker = &after[2..end]; // e.g. "\_FldIdx 0"
        if !marker.contains("_FldIdx") {
            return None;
        }
        let idx: usize = marker.rsplit(' ').next()?.trim().parse().ok()?;
        let child = children.get(idx)?;
        let value = eval_field(doc, child, ctx, host)?;
        out.push_str(&if mtext { mtext_escape(&value) } else { value });
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Some(out)
}

// ── AcExpr: formulas ─────────────────────────────────────────────────────────

fn eval_acexpr(
    doc: &CadDocument,
    field: &FieldDef,
    ctx: &dyn FieldContext,
    host: Handle,
) -> Option<String> {
    eval_acexpr_value(doc, field, ctx, host).map(|(shown, _)| shown)
}

fn eval_acexpr_value(
    doc: &CadDocument,
    field: &FieldDef,
    ctx: &dyn FieldContext,
    host: Handle,
) -> Option<(String, Option<f64>)> {
    let code = &field.code;
    let body = code.trim().strip_prefix("\\AcExpr").unwrap_or(code);
    // The formula's own format follows the expression; a nested field's
    // `\f "…"` sits inside its `%<…>%` and belongs to that field.
    #[expect(
        clippy::string_slice,
        reason = "`top_level_find` returns where the ASCII pattern starts in the same string"
    )]
    let (expr, fmt) = match top_level_find(body, "\\f ") {
        Some(fp) => (body[..fp].trim(), format_of(&body[fp + 3..])),
        None => (body.trim(), String::new()),
    };
    let mut p = ExprParser {
        doc,
        s: expr.as_bytes(),
        i: 0,
        objects: &field.objects,
        table: table_for_host(doc, host),
        host_cells: true,
        used_cells: false,
        depth: 0,
        kids: child_fields(doc, field.handle),
        ctx: Some(ctx),
        host,
    };
    let v = match p.parse_all() {
        Ok(v) => v,
        Err(ExprError::Invalid) => return Some(("####".into(), None)),
        Err(ExprError::Unresolved) => return None,
    };
    let shown = match v {
        _ if !fmt.is_empty() => format_number(doc, v.real(), &fmt),
        // Cell formulas of the host table keep the plain numeric text.
        _ if p.used_cells => num_str(v.real()),
        Num::Int(n) => n.to_string(),
        Num::Real(x) => six_decimals(x),
    };
    Some((shown, Some(v.real())))
}

/// The child fields of `parent`, in `%<\_FldIdx N>%` order: the order of the
/// list the FIELD object keeps, whatever their handles are. The list ends at a
/// field that is not there or is not a child of `parent`, so that none is
/// taken for another and a damaged list makes no loop. The children of a field
/// that has no list go by their handles.
fn child_fields(doc: &CadDocument, parent: Handle) -> Vec<&FieldDef> {
    if parent.is_null() {
        return Vec::new();
    }
    if let Some(ObjectType::Field(field)) = doc.objects.get(&parent) {
        if !field.child_fields.is_empty() {
            return field
                .child_fields
                .iter()
                .map_while(|child| doc.fields.get(child).filter(|field| field.owner == parent))
                .collect();
        }
    }
    let mut kids: Vec<&FieldDef> = doc.fields.values().filter(|f| f.owner == parent).collect();
    kids.sort_by_key(|f| u64::from(f.handle));
    kids
}

/// Length of the `%<…>%` marker `s` starts with, nested markers included.
fn field_marker_len(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    if !s.starts_with("%<") {
        return None;
    }
    let (mut i, mut depth) = (0usize, 0usize);
    while i + 1 < b.len() {
        if b[i] == b'%' && b[i + 1] == b'<' {
            depth += 1;
            i += 2;
        } else if b[i] == b'>' && b[i + 1] == b'%' {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return Some(i);
            }
        } else {
            i += 1;
        }
    }
    None
}

/// Byte offset of the first `pat` in `s` outside any nested `%<…>%` field.
fn top_level_find(s: &str, pat: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut depth = 0usize;
    let mut i = 0;
    while i < b.len() {
        if b[i..].starts_with(b"%<") {
            depth += 1;
            i += 2;
        } else if b[i..].starts_with(b">%") {
            depth = depth.saturating_sub(1);
            i += 2;
        } else {
            if depth == 0 && b[i..].starts_with(pat.as_bytes()) {
                return Some(i);
            }
            i += 1;
        }
    }
    None
}

/// The number a nested field contributes to a formula. Object properties use
/// their full-precision value (after the field's conversion factor and, for
/// points, its chosen coordinate) rather than the rounded text they display;
/// other fields contribute the number their text shows.
fn nested_number(
    doc: &CadDocument,
    field: &FieldDef,
    ctx: &dyn FieldContext,
    host: Handle,
) -> ExprResult {
    if field.evaluator.starts_with("AcObjProp") {
        if let Some(v) = objprop_number(doc, field, host) {
            return Ok(Num::Real(v));
        }
    }
    // Child fields form a tree in a sound drawing; a damaged one can link
    // them in a loop, which must not recurse without end.
    thread_local! {
        static NESTING: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    }
    let depth = NESTING.with(|n| n.get());
    if depth >= 16 {
        return Err(ExprError::Unresolved);
    }
    NESTING.with(|n| n.set(depth + 1));
    let text = eval_field(doc, field, ctx, host);
    NESTING.with(|n| n.set(depth));
    match text {
        None => Err(ExprError::Unresolved),
        Some(text) => number_in_text(&text)
            .map(Num::Real)
            .ok_or(ExprError::Invalid),
    }
}

/// The first number written in `text` (`+1.25`, `-3`, `1,234.50`, `12,5`),
/// ignoring MTEXT codes and any prefix or suffix around it.
#[expect(clippy::string_slice, reason = "the offset comes from `find` on the same string")]
fn number_in_text(text: &str) -> Option<f64> {
    let plain = mtext_plain(text);
    let s = plain.trim();
    let start = s.find(|c: char| c.is_ascii_digit() || c == '.')?;
    let negative = s[..start].trim_end().ends_with('-');
    let run: String = s[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    let run = run.trim_end_matches(['.', ',']);
    // The last separator is the decimal one when both occur; a lone comma is
    // decimal unless it groups exactly three digits.
    let normalized = match (run.rfind('.'), run.rfind(',')) {
        (Some(d), Some(c)) if c > d => run.replace('.', "").replace(',', "."),
        (Some(_), Some(_)) => run.replace(',', ""),
        (None, Some(c)) if run.matches(',').count() > 1 || run.len() - c - 1 == 3 => {
            run.replace(',', "")
        }
        (None, Some(_)) => run.replace(',', "."),
        _ => run.to_string(),
    };
    let v: f64 = normalized.parse().ok()?;
    Some(if negative { -v } else { v })
}

/// MTEXT contents without formatting codes (`{\H2;12.5}` → `12.5`).
fn mtext_plain(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' | '}' => {}
            '\\' => match chars.next() {
                Some('P') | Some('~') => out.push(' '),
                Some(c @ ('\\' | '{' | '}')) => out.push(c),
                // Codes with an argument run to the next `;`.
                Some('A' | 'C' | 'c' | 'F' | 'f' | 'H' | 'Q' | 'T' | 'W' | 'p' | 'S') => {
                    for c in chars.by_ref() {
                        if c == ';' {
                            break;
                        }
                    }
                }
                _ => {}
            },
            _ => out.push(c),
        }
    }
    out
}

/// The ACAD_TABLE whose rendered block owns the host cell (its MTEXT sits in the
/// table's block-record), falling back to the sole table when a drawing has
/// exactly one.
fn table_for_host(doc: &CadDocument, host: Handle) -> Option<&Table> {
    if let Some(EntityType::Table(table)) = doc.get_entity(host) {
        return Some(table);
    }
    if let Some(owner) = doc.get_entity(host).map(|e| e.common().owner_handle) {
        if let Some(t) = doc.entities().find_map(|e| match e {
            EntityType::Table(t) if t.block_record_handle == Some(owner) => Some(t),
            _ => None,
        }) {
            return Some(t);
        }
        // A text in model or paper space is no table cell.
        let layout_block = doc.block_records.iter().any(|b| {
            let n = b.name.to_ascii_lowercase();
            b.handle == owner && (n.starts_with("*model_space") || n.starts_with("*paper_space"))
        });
        if layout_block {
            return None;
        }
    }
    let mut tables = doc.entities().filter_map(|e| match e {
        EntityType::Table(t) => Some(t),
        _ => None,
    });
    let first = tables.next()?;
    tables.next().is_none().then_some(first)
}

enum CellNum {
    Num(Num),
    Blank,
    Unknown,
}

/// Parse an A1-style cell reference at `*i`, returning 0-based `(col, row)`.
fn parse_cellref(s: &[u8], i: &mut usize) -> Option<(usize, usize)> {
    let start = *i;
    let mut col = 0usize;
    let mut has_col = false;
    while let Some(&b) = s.get(*i) {
        if b.is_ascii_alphabetic() {
            col = col * 26 + (b.to_ascii_uppercase() - b'A' + 1) as usize;
            *i += 1;
            has_col = true;
        } else {
            break;
        }
    }
    let mut row = 0usize;
    let mut has_row = false;
    while let Some(&b) = s.get(*i) {
        if b.is_ascii_digit() {
            row = row * 10 + (b - b'0') as usize;
            *i += 1;
            has_row = true;
        } else {
            break;
        }
    }
    if has_col && has_row && col >= 1 && row >= 1 {
        Some((col - 1, row - 1))
    } else {
        *i = start;
        None
    }
}

#[derive(Clone, Copy)]
enum Num {
    Int(i64),
    Real(f64),
}

impl Num {
    fn real(self) -> f64 {
        match self {
            Num::Int(n) => n as f64,
            Num::Real(x) => x,
        }
    }
}

enum ExprError {
    Invalid,
    Unresolved,
}

type ExprResult = Result<Num, ExprError>;

fn int_checked(n: Option<i64>) -> ExprResult {
    match n {
        Some(n) if i32::try_from(n).is_ok() => Ok(Num::Int(n)),
        _ => Err(ExprError::Invalid),
    }
}

struct ExprParser<'a> {
    doc: &'a CadDocument,
    s: &'a [u8],
    i: usize,
    objects: &'a [Handle],
    table: Option<&'a Table>,
    host_cells: bool,
    used_cells: bool,
    depth: u8,
    /// The formula's child fields, in `%<\_FldIdx N>%` order.
    kids: Vec<&'a FieldDef>,
    /// Evaluates nested fields; without it they are left unresolved.
    ctx: Option<&'a dyn FieldContext>,
    host: Handle,
}

impl ExprParser<'_> {
    fn parse_all(&mut self) -> ExprResult {
        let v = self.parse_expr()?;
        self.skip_ws();
        if self.i == self.s.len() {
            Ok(v)
        } else {
            Err(ExprError::Invalid)
        }
    }
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }
    fn skip_ws(&mut self) {
        while self.peek() == Some(b' ') {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> bool {
        self.skip_ws();
        let hit = self.peek() == Some(c);
        if hit {
            self.i += 1;
        }
        hit
    }
    fn parse_expr(&mut self) -> ExprResult {
        let mut v = self.parse_term()?;
        loop {
            if self.eat(b'+') {
                v = match (v, self.parse_term()?) {
                    (Num::Int(a), Num::Int(b)) => int_checked(a.checked_add(b))?,
                    (a, b) => Num::Real(a.real() + b.real()),
                };
            } else if self.eat(b'-') {
                v = match (v, self.parse_term()?) {
                    (Num::Int(a), Num::Int(b)) => int_checked(a.checked_sub(b))?,
                    (a, b) => Num::Real(a.real() - b.real()),
                };
            } else {
                return Ok(v);
            }
        }
    }
    fn parse_term(&mut self) -> ExprResult {
        let mut v = self.parse_power()?;
        loop {
            if self.eat(b'*') {
                v = match (v, self.parse_power()?) {
                    (Num::Int(a), Num::Int(b)) => int_checked(a.checked_mul(b))?,
                    (a, b) => Num::Real(a.real() * b.real()),
                };
            } else if self.eat(b'/') {
                let d = self.parse_power()?.real();
                if d == 0.0 {
                    return Err(ExprError::Invalid);
                }
                v = Num::Real(v.real() / d);
            } else {
                return Ok(v);
            }
        }
    }
    fn parse_power(&mut self) -> ExprResult {
        let mut v = self.parse_unary()?;
        while self.eat(b'^') {
            let e = self.parse_unary()?;
            v = Num::Real(v.real().powf(e.real()));
        }
        Ok(v)
    }
    fn parse_unary(&mut self) -> ExprResult {
        if self.eat(b'-') {
            return Ok(match self.parse_primary()? {
                Num::Int(n) => Num::Int(-n),
                Num::Real(x) => Num::Real(-x),
            });
        }
        self.eat(b'+');
        self.parse_primary()
    }
    fn parse_primary(&mut self) -> ExprResult {
        self.skip_ws();
        match self.peek().ok_or(ExprError::Invalid)? {
            b'(' => {
                self.i += 1;
                let v = self.parse_expr()?;
                if !self.eat(b')') {
                    return Err(ExprError::Invalid);
                }
                Ok(v)
            }
            c if c.is_ascii_digit() || c == b'.' => self.parse_number(),
            c if c.is_ascii_alphabetic() => self.parse_name(),
            b'%' => self.parse_nested_field(),
            _ => Err(ExprError::Invalid),
        }
    }
    /// A nested field used as an operand: `%<\_FldIdx N>%` (the formula's
    /// Nth child field, as AutoCAD stores it) or a whole field code written
    /// inline, `%<\AcObjProp Object(%<\_ObjId n>%).Area>%` (Field dialog
    /// previews).
    fn parse_nested_field(&mut self) -> ExprResult {
        let rest = std::str::from_utf8(&self.s[self.i..]).map_err(|_not_utf8| ExprError::Invalid)?;
        let len = field_marker_len(rest).ok_or(ExprError::Invalid)?;
        #[expect(
            clippy::string_slice,
            reason = "`field_marker_len` measured a marker opening with `%<` and closing with `>%`"
        )]
        let inner = rest[2..len - 2].trim();
        self.i += len;
        let ctx = self.ctx.ok_or(ExprError::Unresolved)?;
        if let Some(n) = inner.strip_prefix("\\_FldIdx ") {
            let n: usize = n.trim().parse().map_err(|_not_a_number| ExprError::Invalid)?;
            let kid = *self.kids.get(n).ok_or(ExprError::Unresolved)?;
            return nested_number(self.doc, kid, ctx, self.host);
        }
        if !inner.starts_with('\\') || self.depth >= 8 {
            return Err(ExprError::Invalid);
        }
        let field = FieldDef {
            handle: Handle::NULL,
            owner: Handle::NULL,
            evaluator: code_evaluator(inner).to_string(),
            code: inner.to_string(),
            objects: self.objects.to_vec(),
        };
        nested_number(self.doc, &field, ctx, self.host)
    }
    fn parse_number(&mut self) -> ExprResult {
        let start = self.i;
        let mut real = false;
        while let Some(b) = self.peek() {
            match b {
                b'0'..=b'9' => {}
                b'.' => real = true,
                b'e' | b'E' => {
                    real = true;
                    if matches!(self.s.get(self.i + 1), Some(b'+') | Some(b'-')) {
                        self.i += 1;
                    }
                }
                _ => break,
            }
            self.i += 1;
        }
        let text = std::str::from_utf8(&self.s[start..self.i]).map_err(|_not_utf8| ExprError::Invalid)?;
        if real {
            text.parse().map(Num::Real).map_err(|_not_a_number| ExprError::Invalid)
        } else {
            int_checked(text.parse().ok())
        }
    }
    fn parse_name(&mut self) -> ExprResult {
        let start = self.i;
        while matches!(self.peek(), Some(b) if b.is_ascii_alphabetic()) {
            self.i += 1;
        }
        let name = std::str::from_utf8(&self.s[start..self.i])
            .map_err(|_not_utf8| ExprError::Invalid)?
            .to_lowercase();
        if self.peek() == Some(b'(') {
            self.i += 1;
            if name == "table" {
                return self.parse_table_ref();
            }
            let vals = self.parse_args()?;
            if !self.eat(b')') {
                return Err(ExprError::Invalid);
            }
            return apply_func(&name, &vals, self.table.is_some());
        }
        if name == "pi" {
            return Ok(Num::Real(std::f64::consts::PI));
        }
        self.i = start;
        let (col, row) = parse_cellref(self.s, &mut self.i).ok_or(ExprError::Invalid)?;
        match self.cell(col, row)? {
            CellNum::Num(v) => Ok(v),
            CellNum::Blank => Err(ExprError::Invalid),
            CellNum::Unknown => Err(ExprError::Unresolved),
        }
    }
    fn parse_table_ref(&mut self) -> ExprResult {
        self.skip_ws();
        let rest = std::str::from_utf8(&self.s[self.i..]).map_err(|_not_utf8| ExprError::Invalid)?;
        let end = rest.find(">%").ok_or(ExprError::Invalid)?;
        #[expect(clippy::string_slice, reason = "the offset comes from `find` on the same string")]
        let marker = &rest[..end];
        let handle = if let Some(n) = marker.strip_prefix("%<\\_ObjIdx ") {
            let idx: usize = n.trim().parse().map_err(|_not_a_number| ExprError::Invalid)?;
            *self.objects.get(idx).ok_or(ExprError::Unresolved)?
        } else if let Some(n) = marker.strip_prefix("%<\\_ObjId ") {
            Handle::new(n.trim().parse().map_err(|_not_a_number| ExprError::Invalid)?)
        } else {
            return Err(ExprError::Invalid);
        };
        self.i += end + 2;
        if !self.eat(b')') || !self.eat(b'.') {
            return Err(ExprError::Invalid);
        }
        let doc = self.doc;
        let Some(EntityType::Table(table)) = doc.get_entity(handle) else {
            return Err(ExprError::Unresolved);
        };
        let saved = (self.table, self.host_cells);
        self.table = Some(table);
        self.host_cells = false;
        let evaluate = self.s[self.i..]
            .get(..9)
            .is_some_and(|w| w.eq_ignore_ascii_case(b"evaluate("));
        let r = if evaluate {
            self.i += 9;
            self.parse_expr().and_then(|v| {
                if self.eat(b')') {
                    Ok(v)
                } else {
                    Err(ExprError::Invalid)
                }
            })
        } else {
            self.parse_name()
        };
        (self.table, self.host_cells) = saved;
        r
    }
    fn cell(&mut self, col: usize, row: usize) -> Result<CellNum, ExprError> {
        let Some(table) = self.table else {
            return Err(ExprError::Unresolved);
        };
        if self.host_cells {
            self.used_cells = true;
        }
        Ok(cell_value(self.doc, table, col, row, self.depth))
    }
    fn parse_args(&mut self) -> Result<Vec<Num>, ExprError> {
        let mut vals = Vec::new();
        loop {
            self.skip_ws();
            let save = self.i;
            match parse_cellref(self.s, &mut self.i) {
                Some((c1, r1)) if self.eat(b':') => {
                    self.skip_ws();
                    let (c2, r2) = parse_cellref(self.s, &mut self.i).ok_or(ExprError::Invalid)?;
                    for r in r1.min(r2)..=r1.max(r2) {
                        for c in c1.min(c2)..=c1.max(c2) {
                            match self.cell(c, r)? {
                                CellNum::Num(v) => vals.push(v),
                                CellNum::Blank => {}
                                CellNum::Unknown => return Err(ExprError::Unresolved),
                            }
                        }
                    }
                }
                _ => {
                    self.i = save;
                    vals.push(self.parse_expr()?);
                }
            }
            if !self.eat(b',') {
                return Ok(vals);
            }
        }
    }
}

fn cell_value(doc: &CadDocument, table: &Table, col: usize, row: usize, depth: u8) -> CellNum {
    let Some(cell) = table.rows.get(row).and_then(|r| r.cells.get(col)) else {
        return CellNum::Blank;
    };
    let content = cell.contents.first();
    // DWG tables store a text cell's field container on `cell.value_handle`
    // while leaving `content.field_handle` empty on the parsed `Value` slot.
    let field_handle = content.and_then(|c| c.field_handle).or_else(|| {
        (cell.cell_type == CellType::Text)
            .then_some(cell.value_handle)
            .flatten()
    });
    if let Some(fh) = field_handle {
        let Some(mut f) = doc.fields.get(&fh) else {
            return CellNum::Unknown;
        };
        // A cell formula is the only child of the cell's `_text` container.
        if f.evaluator == "_text" && f.code.trim() == "%<\\_FldIdx 0>%" {
            match doc.fields.values().find(|c| c.owner == f.handle) {
                Some(child) => f = child,
                None => return CellNum::Unknown,
            }
        }
        if f.evaluator != "AcExpr" || depth >= 8 {
            return CellNum::Unknown;
        }
        let body = f.code.trim().strip_prefix("\\AcExpr").unwrap_or(&f.code);
        let expr = body.split_once("\\f ").map_or(body, |(expr, _)| expr).trim();
        let mut p = ExprParser {
            doc,
            s: expr.as_bytes(),
            i: 0,
            objects: &f.objects,
            table: Some(table),
            host_cells: false,
            used_cells: false,
            depth: depth + 1,
            kids: child_fields(doc, f.handle),
            ctx: None,
            host: Handle::NULL,
        };
        return match p.parse_all() {
            Ok(v) => CellNum::Num(v),
            Err(ExprError::Invalid) => CellNum::Blank,
            Err(ExprError::Unresolved) => CellNum::Unknown,
        };
    }
    let Some(content) = content else {
        return CellNum::Blank;
    };
    let cv = &content.value;
    match cv.value_type {
        CellValueType::Long => CellNum::Num(Num::Int(cv.numeric_value as i64)),
        CellValueType::Double => CellNum::Num(Num::Real(cv.numeric_value)),
        _ => {
            let s = if !cv.formatted_value.is_empty() {
                &cv.formatted_value
            } else {
                &cv.text
            };
            let s = s.trim();
            match (s.parse::<i32>(), s.parse::<f64>()) {
                (Ok(n), _) => CellNum::Num(Num::Int(n as i64)),
                (_, Ok(x)) => CellNum::Num(Num::Real(x)),
                _ => CellNum::Blank,
            }
        }
    }
}

fn apply_func(name: &str, vals: &[Num], table: bool) -> ExprResult {
    let xs: Vec<f64> = vals.iter().map(|v| v.real()).collect();
    let one = || match xs.as_slice() {
        [x] => Ok(*x),
        _ => Err(ExprError::Invalid),
    };
    let r = match name {
        "sum" if table => {
            if vals.iter().all(|v| matches!(v, Num::Int(_))) {
                let total = vals.iter().map(|v| v.real() as i64).sum();
                return int_checked(Some(total));
            }
            xs.iter().sum()
        }
        "average" | "mean" if table && !xs.is_empty() => xs.iter().sum::<f64>() / xs.len() as f64,
        "count" if table => return Ok(Num::Int(xs.len() as i64)),
        "min" if table => xs
            .iter()
            .copied()
            .reduce(f64::min)
            .ok_or(ExprError::Invalid)?,
        "max" if table => xs
            .iter()
            .copied()
            .reduce(f64::max)
            .ok_or(ExprError::Invalid)?,
        "product" if table => xs.iter().product(),
        "abs" => one()?.abs(),
        "sqrt" if one()? >= 0.0 => one()?.sqrt(),
        // `round` gives an integer (`round(2.5)` shows `3`).
        "round" => return int_checked(Some(one()?.round() as i64)),
        _ => return Err(ExprError::Invalid),
    };
    Ok(Num::Real(r))
}

// ── AcObjProp: object properties ─────────────────────────────────────────────

/// A resolved object-property value, before formatting.
enum PropVal {
    Num(f64),
    Angle(f64),
    Point([f64; 3]),
    Text(String),
    Lineweight(i16),
}

/// Evaluate an `AcObjProp` field — a property of a referenced object, e.g.
fn eval_acobjprop(doc: &CadDocument, field: &FieldDef, host: Handle) -> Option<String> {
    let (prop, fmt) = objprop_parts(&field.code)?;
    let Some(handle) = objprop_object(doc, field, host) else {
        // A block placeholder outside a block reference shows its name.
        return field
            .code
            .contains("?BlockRefId")
            .then(|| text_case(prop.to_string(), &fmt));
    };
    // NamedObject fields: `.Name` of a layer, block, style, linetype, view, …
    if prop == "Name" {
        if let Some(name) = named_object_name(doc, handle) {
            return Some(text_case(name, &fmt));
        }
    }
    let entity = find_entity(doc, handle)?;
    let val = entity_property(doc, field, &entity, prop)?;
    Some(format_propval(doc, val, &fmt))
}

/// The property name and display format of an `AcObjProp` code.
fn objprop_parts(code: &str) -> Option<(&str, String)> {
    let prop = code.split(").").nth(1)?.split([' ', '\\']).next()?.trim();
    if prop.is_empty() {
        return None;
    }
    let fmt = code
        .split_once("\\f ")
        .map(|(_, f)| format_of(f))
        .unwrap_or_default();
    Some((prop, fmt))
}

/// The object an `AcObjProp` field reads: its indexed object, an object named
/// directly by `%<\_ObjId n>%` (preview codes), or the block reference that
/// owns the host attribute for `?BlockRefId` placeholders.
fn objprop_object(doc: &CadDocument, field: &FieldDef, host: Handle) -> Option<Handle> {
    let code = &field.code;
    if code.contains("?BlockRefId") {
        return attribute_insert(doc, host);
    }
    match between(code, "_ObjIdx ", ">%") {
        Some(idx) => field
            .objects
            .get(idx.trim().parse::<usize>().ok()?)
            .copied(),
        None => Some(Handle::new(
            between(code, "_ObjId ", ">%")?.trim().parse().ok()?,
        )),
    }
}

/// The full-precision number an `AcObjProp` field stands for in a formula:
/// its value after the field's conversion factor, the one coordinate a point
/// format picks, or the number a text property holds.
fn objprop_number(doc: &CadDocument, field: &FieldDef, host: Handle) -> Option<f64> {
    let (prop, fmt) = objprop_parts(&field.code)?;
    let handle = objprop_object(doc, field, host)?;
    let entity = find_entity(doc, handle)?;
    let pic = Picture::parse(&fmt);
    match entity_property(doc, field, &entity, prop)? {
        PropVal::Num(n) => Some(pic.convert(n)),
        PropVal::Point(p) => {
            let axis = match pic.pt? {
                1 => 0,
                2 => 1,
                4 => 2,
                _ => return None,
            };
            Some(pic.convert(p[axis]))
        }
        PropVal::Text(s) => number_in_text(&s),
        PropVal::Angle(_) | PropVal::Lineweight(_) => None,
    }
}

/// An entity by handle, including the attributes of block references (which
/// live inside their INSERT rather than in the entity list).
fn find_entity(doc: &CadDocument, h: Handle) -> Option<std::borrow::Cow<'_, EntityType>> {
    use std::borrow::Cow;
    if let Some(e) = doc
        .get_entity(h)
        .or_else(|| doc.entities().find(|e| e.common().handle == h))
    {
        return Some(Cow::Borrowed(e));
    }
    doc.entities().find_map(|e| match e {
        EntityType::Insert(i) => i
            .attributes
            .iter()
            .find(|a| a.common.handle == h)
            .map(|a| Cow::Owned(EntityType::AttributeEntity(Box::new(a.clone())))),
        _ => None,
    })
}

/// [`object_property`] as the field's evaluator reports it. The versioned
/// evaluator (`AcObjProp.16.2`) reads the property system the Properties
/// palette uses, which gives locations in the current UCS (a level mark
/// reading an end point's Y shows its height above the UCS origin); the plain
/// `AcObjProp` evaluator reports them in the WCS.
fn entity_property(
    doc: &CadDocument,
    field: &FieldDef,
    e: &EntityType,
    prop: &str,
) -> Option<PropVal> {
    let val = object_property(doc, e, prop)?;
    let in_ucs = field.evaluator.starts_with("AcObjProp.");
    Some(match (prop, val) {
        (
            "Center" | "StartPoint" | "EndPoint" | "InsertionPoint" | "Position",
            PropVal::Point(p),
        ) if in_ucs => PropVal::Point(to_current_ucs(doc, e, p)),
        (_, val) => val,
    })
}

/// `p` (WCS) in the current UCS of the space `e` is drawn in.
fn to_current_ucs(doc: &CadDocument, e: &EntityType, p: [f64; 3]) -> [f64; 3] {
    let h = &doc.header;
    let paper = doc.block_records.iter().any(|b| {
        b.handle == e.common().owner_handle
            && b.name.to_ascii_lowercase().starts_with("*paper_space")
    });
    let (o, x, y) = if paper {
        (
            h.paper_space_ucs_origin,
            h.paper_space_ucs_x_axis,
            h.paper_space_ucs_y_axis,
        )
    } else {
        (
            h.model_space_ucs_origin,
            h.model_space_ucs_x_axis,
            h.model_space_ucs_y_axis,
        )
    };
    // An unset UCS is the WCS.
    if x.length() < 1e-12 || y.length() < 1e-12 {
        return p;
    }
    let (x, y) = (x.normalize(), y.normalize());
    let z = x.cross(&y);
    let d = crate::types::Vector3::new(p[0] - o.x, p[1] - o.y, p[2] - o.z);
    [d.dot(&x), d.dot(&y), d.dot(&z)]
}

fn attribute_insert(doc: &CadDocument, host: Handle) -> Option<Handle> {
    doc.entities().find_map(|e| match e {
        EntityType::Insert(i) if i.attributes.iter().any(|a| a.common.handle == host) => {
            Some(i.common.handle)
        }
        _ => None,
    })
}

fn named_object_name(doc: &CadDocument, h: Handle) -> Option<String> {
    use crate::tables::TableEntry;
    macro_rules! find_in {
        ($($table:ident),*) => {$(
            if let Some(e) = doc.$table.iter().find(|e| e.handle() == h) {
                return Some(e.name().to_string());
            }
        )*};
    }
    find_in!(
        layers,
        line_types,
        text_styles,
        block_records,
        dim_styles,
        views,
        ucss,
        vports,
        app_ids
    );
    doc.objects.values().find_map(|o| match o {
        ObjectType::Dictionary(d) => d
            .entries
            .iter()
            .find(|(_, v)| *v == h)
            .map(|(k, _)| k.clone()),
        _ => None,
    })
}

/// Substring strictly between `a` and the next `b` following it.
fn between<'a>(s: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let (_, rest) = s.split_once(a)?;
    Some(rest.split_once(b)?.0)
}

/// The substring immediately after `a` (to the end).
fn after<'a>(s: &'a str, a: &str) -> Option<&'a str> {
    s.split_once(a).map(|(_, rest)| rest)
}

fn object_property(doc: &CadDocument, e: &EntityType, prop: &str) -> Option<PropVal> {
    use std::f64::consts::PI;
    let c = e.common();
    let point = |v: &crate::types::Vector3| PropVal::Point([v.x, v.y, v.z]);
    Some(match prop {
        "Center" => PropVal::Point(center(e)?),
        "StartPoint" => match e {
            EntityType::Line(l) => point(&l.start),
            _ => return None,
        },
        "EndPoint" => match e {
            EntityType::Line(l) => point(&l.end),
            _ => return None,
        },
        "Radius" => PropVal::Num(radius(e)?),
        "Diameter" => PropVal::Num(2.0 * radius(e)?),
        "Circumference" => PropVal::Num(2.0 * PI * radius(e)?),
        "Area" => PropVal::Num(area(e)?),
        "Length" | "Perimeter" => PropVal::Num(length(e)?),
        "Normal" => match e {
            EntityType::Circle(c) => point(&c.normal),
            EntityType::Arc(a) => point(&a.normal),
            EntityType::Insert(i) => point(&i.normal),
            _ => return None,
        },
        "Thickness" => match e {
            EntityType::Circle(c) => PropVal::Num(c.thickness),
            EntityType::Arc(a) => PropVal::Num(a.thickness),
            EntityType::Line(l) => PropVal::Num(l.thickness),
            _ => return None,
        },
        // Common entity properties.
        "Layer" => PropVal::Text(c.layer.clone()),
        "TrueColor" | "Color" => PropVal::Text(color_text(&c.color)),
        "Linetype" => PropVal::Text(match c.linetype.to_ascii_lowercase().as_str() {
            "" | "bylayer" => "ByLayer".into(),
            "byblock" => "ByBlock".into(),
            _ => c.linetype.clone(),
        }),
        "LinetypeScale" => PropVal::Num(c.linetype_scale),
        "Lineweight" => PropVal::Lineweight(c.line_weight.value()),
        "EntityTransparency" => PropVal::Text(match c.transparency {
            crate::types::Transparency::ByLayer => "ByLayer".into(),
            crate::types::Transparency::ByBlock => "ByBlock".into(),
            crate::types::Transparency::Explicit(a) => {
                ((a as f64) * 100.0 / 255.0).round().to_string()
            }
        }),
        "PlotStyleName" => PropVal::Text(match (c.plotstyle_flags, c.plotstyle_handle) {
            (1, _) => "ByBlock".into(),
            (3, Some(h)) => named_object_name(doc, h)?,
            _ if doc.header.plotstyle_mode => "ByColor".into(),
            _ => "ByLayer".into(),
        }),
        "Material" => PropVal::Text(match (c.material_flags, c.material_handle) {
            (1, _) => "ByBlock".into(),
            (3, Some(h)) => named_object_name(doc, h)?,
            _ => "ByLayer".into(),
        }),
        "ObjectName" => PropVal::Text(
            match e {
                EntityType::Insert(_) => "AcDbBlockReference",
                EntityType::Circle(_) => "AcDbCircle",
                EntityType::Arc(_) => "AcDbArc",
                EntityType::Line(_) => "AcDbLine",
                EntityType::Ellipse(_) => "AcDbEllipse",
                EntityType::MText(_) => "AcDbMText",
                EntityType::Text(_) => "AcDbText",
                EntityType::LwPolyline(_) => "AcDbPolyline",
                EntityType::Table(_) => "AcDbTable",
                _ => return None,
            }
            .into(),
        ),
        // Block reference properties.
        "EffectiveName" | "Name" => match e {
            EntityType::Insert(i) => PropVal::Text(i.block_name.clone()),
            _ => return None,
        },
        "InsertionPoint" | "Position" => match e {
            EntityType::Insert(i) => point(&i.insert_point),
            EntityType::Text(t) => point(&t.insertion_point),
            EntityType::MText(m) => point(&m.insertion_point),
            EntityType::AttributeEntity(a) => point(&a.insertion_point),
            EntityType::AttributeDefinition(a) => point(&a.insertion_point),
            _ => return None,
        },
        // Text contents (an attribute's value), without MTEXT formatting.
        "TextString" => match e {
            EntityType::Text(t) => PropVal::Text(t.value.clone()),
            EntityType::MText(m) => PropVal::Text(mtext_plain(&m.value)),
            EntityType::AttributeEntity(a) => PropVal::Text(a.value.clone()),
            EntityType::AttributeDefinition(a) => PropVal::Text(a.default_value.clone()),
            _ => return None,
        },
        "Rotation" => match e {
            EntityType::Insert(i) => PropVal::Angle(i.rotation),
            _ => return None,
        },
        "XScaleFactor"
        | "YScaleFactor"
        | "ZScaleFactor"
        | "XEffectiveScaleFactor"
        | "YEffectiveScaleFactor"
        | "ZEffectiveScaleFactor" => match e {
            EntityType::Insert(i) => {
                let s = match prop.chars().next() {
                    Some('X') => i.x_scale(),
                    Some('Y') => i.y_scale(),
                    _ => i.z_scale(),
                };
                // The effective scale leaves out the block-unit conversion.
                let unit = if prop.contains("Effective") {
                    insert_unit_factor(doc, i)
                } else {
                    1.0
                };
                PropVal::Num(s / unit)
            }
            _ => return None,
        },
        "InsUnits" => match e {
            EntityType::Insert(i) => {
                let u = doc.block_records.get(&i.block_name).map_or(0, |b| b.units);
                PropVal::Text(INSERT_UNITS.get(u as usize)?.0.into())
            }
            _ => return None,
        },
        "InsUnitsFactor" => match e {
            EntityType::Insert(i) => PropVal::Num(insert_unit_factor(doc, i)),
            _ => return None,
        },
        // A layout viewport's annotation scale, by its name (`1:100`).
        "AnnotationScale" => match e {
            EntityType::Viewport(_) => {
                let scale = doc.viewport_annotation_scale(c.handle)?;
                match doc.objects.get(&scale)? {
                    ObjectType::Scale(scale) => PropVal::Text(scale.name.clone()),
                    _ => return None,
                }
            }
            _ => return None,
        },
        // View/section-specific properties (StartIdentifier, EndIdentifier,
        // StandardScaleViewLabel, …) live on objects the reader keeps as raw
        // bytes — not evaluable, so the cache is kept.
        _ => return None,
    })
}

const INSERT_UNITS: [(&str, f64); 25] = [
    ("Unitless", 1.0),
    ("Inches", 0.0254),
    ("Feet", 0.3048),
    ("Miles", 1609.344),
    ("Millimeters", 0.001),
    ("Centimeters", 0.01),
    ("Meters", 1.0),
    ("Kilometers", 1000.0),
    ("Microinches", 2.54e-8),
    ("Mils", 2.54e-5),
    ("Yards", 0.9144),
    ("Angstroms", 1e-10),
    ("Nanometers", 1e-9),
    ("Microns", 1e-6),
    ("Decimeters", 0.1),
    ("Dekameters", 10.0),
    ("Hectometers", 100.0),
    ("Gigameters", 1e9),
    ("Astronomical", 1.496e11),
    ("Light Years", 9.4605e15),
    ("Parsecs", 3.084123e16),
    ("US Survey Feet", 1200.0 / 3937.0),
    ("US Survey Inch", 100.0 / 3937.0),
    ("US Survey Yard", 3600.0 / 3937.0),
    ("US Survey Mile", 6336000.0 / 3937.0),
];

fn insert_unit_factor(doc: &CadDocument, i: &crate::entities::Insert) -> f64 {
    let block = doc.block_records.get(&i.block_name).map_or(0, |b| b.units);
    let drawing = doc.header.insertion_units;
    match (
        INSERT_UNITS.get(block as usize),
        INSERT_UNITS.get(drawing as usize),
    ) {
        (Some(b), Some(d)) if block > 0 && drawing > 0 => b.1 / d.1,
        _ => 1.0,
    }
}

fn color_text(c: &crate::types::Color) -> String {
    use crate::types::Color;
    const NAMES: [&str; 7] = ["red", "yellow", "green", "cyan", "blue", "magenta", "white"];
    match c {
        Color::ByLayer | Color::None => "BYLAYER".into(),
        Color::ByBlock => "BYBLOCK".into(),
        Color::Index(i @ 1..=7) => NAMES[*i as usize - 1].into(),
        Color::Index(i) => i.to_string(),
        Color::Rgb { r, g, b } => format!("{r},{g},{b}"),
    }
}

fn center(e: &EntityType) -> Option<[f64; 3]> {
    match e {
        EntityType::Circle(c) => Some([c.center.x, c.center.y, c.center.z]),
        EntityType::Arc(a) => Some([a.center.x, a.center.y, a.center.z]),
        EntityType::Ellipse(el) => Some([el.center.x, el.center.y, el.center.z]),
        EntityType::Line(l) => Some([
            (l.start.x + l.end.x) / 2.0,
            (l.start.y + l.end.y) / 2.0,
            (l.start.z + l.end.z) / 2.0,
        ]),
        _ => None,
    }
}

fn radius(e: &EntityType) -> Option<f64> {
    match e {
        EntityType::Circle(c) => Some(c.radius),
        EntityType::Arc(a) => Some(a.radius),
        _ => None,
    }
}

fn area(e: &EntityType) -> Option<f64> {
    use std::f64::consts::PI;
    match e {
        EntityType::Circle(c) => Some(PI * c.radius * c.radius),
        EntityType::Ellipse(el) if el.is_full() => {
            let major = el.major_axis.length();
            Some(PI * major * major * el.minor_axis_ratio)
        }
        EntityType::Hatch(h) => crate::entities::modification::explode::hatch_area(h),
        // An open spline, like an open polyline, measures as if closed; the
        // vector area holds in whatever plane the spline lies.
        EntityType::Spline(s) => spline_measure(s, |points| {
            let n = points.len();
            let twice = (0..n).fold(crate::types::Vector3::ZERO, |sum, i| {
                sum + points[i].cross(&points[(i + 1) % n])
            });
            twice.length() / 2.0
        }),
        // An open polyline measures as if closed.
        _ => {
            let (vertices, _) = bulge_vertices(e)?;
            let n = vertices.len();
            let twice: f64 = (0..n)
                .map(|i| {
                    let ((x1, y1, b), (x2, y2, _)) = (vertices[i], vertices[(i + 1) % n]);
                    let (theta, r) = bulge_arc(x1, y1, x2, y2, b);
                    x1 * y2 - x2 * y1 + r * r * (theta - theta.sin())
                })
                .sum();
            Some(twice.abs() / 2.0)
        }
    }
}

/// A measure of a spline's curve, taken on points sampled along it at two
/// densities and extrapolated (Richardson), which cancels the error chords
/// make along a smooth span. A spline known only by its fit points does not
/// store its curve and is not measured.
fn spline_measure(
    s: &crate::entities::Spline,
    measure: impl Fn(&[crate::types::Vector3]) -> f64,
) -> Option<f64> {
    if s.control_points.len() < 2 {
        return None;
    }
    let degree = usize::try_from(s.degree).unwrap_or(3).max(1);
    let sampled = |segments| {
        let mut points = crate::entities::modification::explode::nurbs_points(
            degree,
            &s.control_points,
            &s.weights,
            &s.knots,
            segments,
        );
        if s.flags.closed && points.first() != points.last() {
            points.extend(points.first().copied());
        }
        measure(&points)
    };
    let (coarse, fine) = (sampled(64), sampled(128));
    Some((4.0 * fine - coarse) / 3.0)
}

/// An `(x, y, bulge)` vertex of a 2-D polyline.
type BulgeVertex = (f64, f64, f64);

/// The `(x, y, bulge)` vertices of a 2-D polyline and whether it is closed.
fn bulge_vertices(e: &EntityType) -> Option<(Vec<BulgeVertex>, bool)> {
    let (vertices, closed): (Vec<_>, bool) = match e {
        EntityType::LwPolyline(p) => (
            p.vertices
                .iter()
                .map(|v| (v.location.x, v.location.y, v.bulge))
                .collect(),
            p.is_closed,
        ),
        EntityType::Polyline2D(p) => (
            p.vertices
                .iter()
                .map(|v| (v.location.x, v.location.y, v.bulge))
                .collect(),
            p.is_closed(),
        ),
        _ => return None,
    };
    (vertices.len() >= 2).then_some((vertices, closed))
}

/// Included angle (signed, counter-clockwise positive) and radius of the arc
/// a bulge puts between two points; a straight segment has angle 0.
fn bulge_arc(x1: f64, y1: f64, x2: f64, y2: f64, bulge: f64) -> (f64, f64) {
    let theta = 4.0 * bulge.atan();
    let half_sin = (theta / 2.0).sin();
    if half_sin.abs() < 1e-12 {
        return (0.0, 0.0);
    }
    let chord = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt();
    (theta, chord / (2.0 * half_sin.abs()))
}

fn length(e: &EntityType) -> Option<f64> {
    use std::f64::consts::PI;
    match e {
        EntityType::Line(l) => {
            let (dx, dy, dz) = (
                l.end.x - l.start.x,
                l.end.y - l.start.y,
                l.end.z - l.start.z,
            );
            Some((dx * dx + dy * dy + dz * dz).sqrt())
        }
        EntityType::Circle(c) => Some(2.0 * PI * c.radius),
        EntityType::Arc(a) => {
            let mut sweep = a.end_angle - a.start_angle;
            while sweep < 0.0 {
                sweep += 2.0 * PI;
            }
            Some(a.radius * sweep)
        }
        EntityType::Spline(s) => spline_measure(s, |points| {
            points.windows(2).map(|w| (w[1] - w[0]).length()).sum()
        }),
        EntityType::Polyline3D(p) => {
            let mut points: Vec<_> = p.vertices.iter().map(|v| v.position).collect();
            if p.is_closed() {
                points.extend(points.first().copied());
            }
            Some(points.windows(2).map(|w| (w[1] - w[0]).length()).sum())
        }
        _ => {
            let (vertices, closed) = bulge_vertices(e)?;
            let n = vertices.len();
            let segments = if closed { n } else { n - 1 };
            Some(
                (0..segments)
                    .map(|i| {
                        let ((x1, y1, b), (x2, y2, _)) = (vertices[i], vertices[(i + 1) % n]);
                        match bulge_arc(x1, y1, x2, y2, b) {
                            (theta, r) if r > 0.0 => theta.abs() * r,
                            _ => ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt(),
                        }
                    })
                    .sum(),
            )
        }
    }
}

fn format_propval(doc: &CadDocument, val: PropVal, pic: &str) -> String {
    let empty = pic.trim().is_empty();
    match val {
        PropVal::Num(n) | PropVal::Angle(n) if empty => six_decimals(n),
        PropVal::Num(n) | PropVal::Angle(n) => format_number(doc, n, pic),
        PropVal::Point(p) if empty => p.map(six_decimals).join(", "),
        PropVal::Point(p) => format_point(doc, p, pic),
        PropVal::Text(s) => text_case(s, pic),
        PropVal::Lineweight(w) if !pic.contains("%lw") => w.to_string(),
        PropVal::Lineweight(w) => format_number(doc, w as f64, pic),
    }
}

const NO_VALUE: &str = "----";

fn format_of(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_prefix('"').unwrap_or(s);
    let s = s.strip_suffix('"').unwrap_or(s);
    s.replace("\\\"", "\"")
}

fn mtext_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
}

fn or_no_value(s: &str) -> String {
    nonempty(s).unwrap_or_else(|| NO_VALUE.into())
}

fn eval_acvar(
    doc: &CadDocument,
    code: &str,
    ctx: &dyn FieldContext,
    host: Handle,
) -> Option<String> {
    // Drop the evaluator word (`\AcVar`, `\AcVar.16.2`).
    let body = code.trim().trim_start_matches('\\');
    let body = body
        .split_once(char::is_whitespace)
        .map_or("", |(_, r)| r)
        .trim();

    // Hyperlink: `\href "url#location#text to display#flags"` — the text, or
    // the address when the text is empty.
    if let Some(rest) = body.strip_prefix("\\href") {
        let rest = rest.trim_start().strip_prefix('"')?;
        let (target, tail) = rest.split_once('"')?;
        let fmt = tail
            .split_once("\\f ")
            .map(|(_, f)| format_of(f))
            .unwrap_or_default();
        let (url, rest) = target.split_once('#').unwrap_or((target, ""));
        let (_location, rest) = rest.split_once('#').unwrap_or(("", rest));
        let shown = rest.rsplit_once('#').map_or(rest, |(text, _flags)| text);
        let shown = if shown.is_empty() { url } else { shown };
        return Some(text_case(shown.to_string(), &fmt));
    }

    let (name, fmt) = match body.split_once("\\f ") {
        Some((name, f)) => (name.trim(), format_of(f)),
        None => (body, String::new()),
    };
    let si = &doc.summary_info;
    let saved = doc.source_path.is_some();
    // Without a format, dates use the regional short date.
    let date_fmt = if fmt.is_empty() { "%x" } else { fmt.as_str() };
    let date = |jd: f64| Some(format_dt_in(julian_parts(jd), date_fmt, &ctx.date_locale()));
    let value = match name {
        // System / clock / user.
        "Login" => ctx.login(),
        // The drawing file's own creation / last-write times; a drawing that
        // was never saved shows no value.
        "CreateDate" | "SaveDate" if !saved => Some(NO_VALUE.into()),
        "CreateDate" | "SaveDate" => {
            let create = name == "CreateDate";
            match ctx.file_times() {
                Some((c, m)) => date(if create { c } else { m }),
                None => {
                    let h = &doc.header;
                    let jd = if create {
                        h.create_date_julian
                    } else {
                        h.update_date_julian
                    };
                    // Header dates count the day fraction from midnight.
                    if jd > 0.0 {
                        date(jd - 0.5)
                    } else {
                        Some(NO_VALUE.into())
                    }
                }
            }
        }
        "Date" => date(ctx.now_julian()),
        // Updated only by plotting; otherwise keep the cached text.
        "PlotDate" if ctx.plotting() => date(ctx.now_julian()),
        "PlotDate" => None,
        // Document summary properties (DWGPROPS / SummaryInfo section).
        "Author" => Some(or_no_value(&si.author)),
        "Title" => Some(or_no_value(&si.title)),
        "Subject" => Some(or_no_value(&si.subject)),
        "Keywords" => Some(or_no_value(&si.keywords)),
        "Comments" => Some(or_no_value(&si.comments)),
        "HyperlinkBase" => Some(or_no_value(&si.hyperlink_base)),
        "RevisionNumber" => Some(or_no_value(&si.revision_number)),
        "LastSavedBy" => Some(
            nonempty(&si.last_saved_by).unwrap_or_else(|| or_no_value(&doc.header.last_saved_by)),
        ),
        // File provenance. An unsaved drawing has only its name (DWGNAME,
        // from the host). Without a format the full path shows (`%fn7`).
        "Filename" | "FileName" => {
            let path = doc.source_path.clone().or_else(|| ctx.getvar("dwgname"));
            let bits = picture_number(&fmt, "%fn").unwrap_or(7);
            Some(
                path.as_deref()
                    .and_then(|p| filename_parts(p, bits))
                    .unwrap_or_else(|| NO_VALUE.into()),
            )
        }
        "FilePath" => filepath(doc),
        // `%by1` bytes, `%by2` kilobytes, `%by3` megabytes; `%.2f` keeps two
        // decimals, otherwise the number is truncated.
        "Filesize" | "FileSize" if !saved => Some(NO_VALUE.into()),
        "Filesize" | "FileSize" => ctx.file_size().map(|n| {
            let unit = picture_number(&fmt, "%by").unwrap_or(1).clamp(1, 3) as i32;
            let v = n as f64 / 1024f64.powi(unit - 1);
            match after(&fmt, "%.").and_then(|s| s.split('f').next()?.parse().ok()) {
                Some(decimals) => format!("{:.*}", decimals, v),
                None => (v.trunc() as u64).to_string(),
            }
        }),
        // Plot settings of the host's layout (the current layout without a host).
        "DeviceName" | "PageSetupName" | "PaperSize" | "PlotOrientation" | "PlotScale"
        | "PlotStyleTable" => {
            let l = host_layout(doc, host, ctx)?;
            Some(match name {
                "DeviceName" if l.plot_printer_name == "none_device" => "None".into(),
                "DeviceName" => or_no_value(&l.plot_printer_name),
                "PageSetupName" => or_no_value(&l.plot_page_name),
                // The media's display name: the canonical name with spaces.
                "PaperSize" => or_no_value(&l.paper_size.replace('_', " ")),
                "PlotOrientation" => PLOT_ORIENTATIONS[(l.plot_rotation & 3) as usize].into(),
                "PlotStyleTable" => or_no_value(&l.plot_style_sheet),
                _ => {
                    let s = if l.plot_scale_denominator != 0.0 {
                        l.plot_scale_numerator / l.plot_scale_denominator
                    } else {
                        1.0
                    };
                    plot_scale_text(doc, s, &fmt)
                }
            })
        }
        // AutoCAD's code for a custom drawing property: `CustomDP.<Name>`.
        // The stored text is the value as is (a "12,5" is not a point); an
        // empty value shows no value, a missing property stays unresolved.
        _ if name
            .get(..9)
            .is_some_and(|p| p.eq_ignore_ascii_case("CustomDP.")) =>
        {
            #[expect(clippy::string_slice, reason = "`get(..9)` matched the ASCII prefix above")]
            let wanted = &name[9..];
            si.custom_properties
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(wanted))
                .map(|(_, v)| or_no_value(v))
        }
        // Otherwise a custom document property, else a system variable.
        _ => si
            .custom_properties
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .and_then(|(_, v)| nonempty(v))
            .or_else(|| {
                let v = getvar(doc, name, ctx)?;
                let numeric = ["%lu", "%au", "%pr", "%bl", "%zs", "%qf", "%ct", "%ps"]
                    .iter()
                    .any(|c| fmt.contains(c));
                let nums: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                Some(match (numeric, nums.as_slice()) {
                    (true, [n]) => format_number(doc, *n, &fmt),
                    // A point variable (`viewctr`, `insbase`, …).
                    (true, [x, y]) => format_point(doc, [*x, *y, 0.0], &fmt),
                    (true, [x, y, z]) => format_point(doc, [*x, *y, *z], &fmt),
                    // Without a format a point shows six decimals per coordinate.
                    (false, [_, _] | [_, _, _]) if fmt.is_empty() => {
                        let mut p = [0.0; 3];
                        p[..nums.len()].copy_from_slice(&nums);
                        p.map(six_decimals).join(", ")
                    }
                    _ => v,
                })
            }),
    }?;
    Some(text_case(value, &fmt))
}

pub const PLOT_SCALE_FORMATS: [(&str, &str); 7] = [
    ("(none)", r#"\AcVar PlotScale \f "%lu2%qf2816""#),
    ("#:1", r#"\AcVar PlotScale \f "%lu2%qf2816:1""#),
    ("1:#", r#"\AcVar PlotScale \f "1:%lu2%ct1%qf2816""#),
    (
        "1\" = #'",
        r#"\AcVar.16.2 PlotScale \f "1\" = %lu2%zs12%ct9[0.0833333333333333]'""#,
    ),
    (
        "#\" = 1'",
        r#"\AcVar PlotScale \f "%lu4%pr8%ct2%qf2816 = 1'""#,
    ),
    (
        "#\" = 1'-0\"",
        r#"\AcVar PlotScale \f "%lu4%pr8%ct2%qf2816 = 1'-0\"""#,
    ),
    ("Use scale name", r#"\AcVar.16.2 PlotScale \f "%sn""#),
];

pub const FORMULA_FORMATS: [(&str, &str); 7] = [
    ("(none)", ""),
    ("Current units", "%lu6"),
    ("Decimal", "%lu2"),
    ("Architectural", "%lu4"),
    ("Engineering", "%lu3"),
    ("Fractional", "%lu5"),
    ("Scientific", "%lu1"),
];

const PLOT_ORIENTATIONS: [&str; 4] = [
    "Portrait",
    "Landscape",
    "Portrait (upside-down)",
    "Landscape (upside-down)",
];

fn host_layout<'a>(
    doc: &'a CadDocument,
    host: Handle,
    ctx: &dyn FieldContext,
) -> Option<&'a crate::objects::Layout> {
    let layouts = || {
        doc.objects.values().filter_map(|o| match o {
            ObjectType::Layout(l) => Some(l),
            _ => None,
        })
    };
    // An attribute sits on its block reference's layout.
    let host = attribute_insert(doc, host).unwrap_or(host);
    let owner = doc.get_entity(host).map(|e| e.common().owner_handle);
    let ctab = ctx.getvar("ctab");
    layouts()
        .find(|l| Some(l.block_record) == owner)
        .or_else(|| layouts().find(|l| Some(l.name.as_str()) == ctab.as_deref()))
        .or_else(|| layouts().find(|l| l.name.eq_ignore_ascii_case("Model")))
        .map(|l| &**l)
}

pub(crate) fn plot_scale_text(doc: &CadDocument, scale: f64, fmt: &str) -> String {
    if fmt.is_empty() {
        return format!("{:.6}", scale);
    }
    if fmt.contains("%sn") {
        return scale_list(doc)
            .into_iter()
            .find(|s| {
                s.drawing_units != 0.0
                    && (s.paper_units / s.drawing_units - scale).abs()
                        <= 1e-9 * scale.abs().max(1.0)
            })
            .map(|s| s.name.clone())
            .unwrap_or_else(|| format!("{:.6}", scale));
    }
    format_number(doc, scale, fmt)
}

fn scale_list(doc: &CadDocument) -> Vec<&crate::objects::Scale> {
    let scale = |h: &Handle| match doc.objects.get(h) {
        Some(ObjectType::Scale(s)) => Some(s),
        _ => None,
    };
    doc.objects
        .values()
        .find_map(|o| match o {
            ObjectType::Dictionary(d) if d.entries.iter().any(|(_, h)| scale(h).is_some()) => {
                Some(d.entries.iter().filter_map(|(_, h)| scale(h)).collect())
            }
            _ => None,
        })
        .unwrap_or_default()
}

#[derive(Default)]
struct Picture {
    lit: String,
    slot: Option<usize>,
    lu: Option<i64>,
    au: Option<i64>,
    pr: Option<usize>,
    zs: i64,
    qf: i64,
    ds: Option<char>,
    th: Option<char>,
    ls: Option<char>,
    pt: Option<i64>,
    bl: Option<i64>,
    lw: Option<i64>,
    /// `%nn1`: negative numbers in parentheses.
    nn: i64,
    printf: Option<usize>,
    pre: String,
    suf: String,
    conv: Option<(i64, Option<f64>)>,
}

impl Picture {
    #[expect(
        clippy::string_slice,
        reason = "offsets come from `find` and from runs of ASCII characters on the same string"
    )]
    fn parse(pic: &str) -> Self {
        let mut p = Picture::default();
        let mut rest = pic;
        while let Some(at) = rest.find('%') {
            p.lit.push_str(&rest[..at]);
            let tail = &rest[at + 1..];
            // `%.2f` — a printf precision.
            if let Some(d) = tail.strip_prefix('.') {
                let digits: String = d.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !digits.is_empty() && d[digits.len()..].starts_with('f') {
                    p.printf = digits.parse().ok();
                    p.slot.get_or_insert(p.lit.len());
                    rest = &d[digits.len() + 1..];
                    continue;
                }
            }
            let key: String = tail
                .chars()
                .take_while(|c| c.is_ascii_alphabetic())
                .take(2)
                .collect();
            if key.len() < 2 {
                p.lit.push('%');
                rest = tail;
                continue;
            }
            let after_key = &tail[key.len()..];
            let digits: String = after_key
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            let mut end = key.len() + digits.len();
            let arg = after_key[digits.len()..]
                .strip_prefix('[')
                .and_then(|a| a.find(']').map(|e| &a[..e]));
            if let Some(a) = arg {
                end += a.len() + 2;
            }
            let n: i64 = digits.parse().unwrap_or(0);
            let ch = || char::from_u32(n as u32);
            match key.as_str() {
                "lu" => p.lu = Some(n),
                "au" => p.au = Some(n),
                "pr" => p.pr = Some(n as usize),
                "zs" => p.zs = n,
                "qf" => p.qf = n,
                "ds" => p.ds = ch(),
                "th" => p.th = ch(),
                "ls" => p.ls = arg.and_then(|a| a.chars().next()).or_else(ch),
                "pt" => p.pt = Some(n),
                "bl" => p.bl = Some(n),
                "lw" => p.lw = Some(n),
                "nn" => p.nn = n,
                "ct" => p.conv = Some((n, arg.and_then(|a| a.trim().parse().ok()))),
                "ps" => {
                    let a = arg.unwrap_or("");
                    let (x, y) = a.split_once(',').unwrap_or((a, ""));
                    p.pre = x.to_string();
                    p.suf = y.to_string();
                }
                _ => {}
            }
            p.slot.get_or_insert(p.lit.len());
            rest = &tail[end..];
        }
        p.lit.push_str(rest);
        p
    }

    fn zeros(&self) -> Zeros {
        let bit = |zs: i64, qf: i64| self.zs & zs != 0 || self.qf & qf != 0;
        Zeros {
            feet: bit(1, 256),
            inches: bit(2, 512),
            leading: bit(4, 1024),
            trailing: bit(8, 2048),
        }
    }

    fn convert(&self, v: f64) -> f64 {
        let Some((n, f)) = self.conv else { return v };
        let r = if n & 1 != 0 { 1.0 / v } else { v };
        if n & 8 != 0 {
            return r * f.unwrap_or(1.0);
        }
        match n {
            2 => v * 12.0,
            3 => 1.0 / (12.0 * v),
            4 => v / 144.0,
            _ => r,
        }
    }

    #[expect(
        clippy::string_slice,
        reason = "`slot` is a length `lit` had while it was built by appending"
    )]
    fn wrap(&self, value: &str) -> String {
        let num = format!("{}{value}{}", self.pre, self.suf);
        match self.slot {
            Some(at) => format!("{}{}{}", &self.lit[..at], num, &self.lit[at..]),
            None => format!("{}{num}", self.lit),
        }
    }

    fn linear_mode(&self, doc: &CadDocument) -> i64 {
        match self.lu.unwrap_or(2) {
            6 => match doc.header.linear_unit_format as i64 {
                3 | 4 if self.qf & 1 != 0 => 2,
                m => m,
            },
            m => m,
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Zeros {
    feet: bool,
    inches: bool,
    leading: bool,
    trailing: bool,
}

fn format_number(doc: &CadDocument, value: f64, pic: &str) -> String {
    let p = Picture::parse(pic);
    if let Some(mode) = p.bl {
        let names = match mode {
            1 => ["True", "False"],
            2 => ["Yes", "No"],
            3 => ["On", "Off"],
            4 => ["Enabled", "Disabled"],
            _ => return p.wrap(&num_str(value)),
        };
        return p.wrap(names[(value == 0.0) as usize]);
    }
    if let Some(unit) = p.lw {
        let named = match value as i64 {
            -1 => Some("ByLayer"),
            -2 => Some("ByBlock"),
            -3 => Some("Default"),
            _ => None,
        };
        if let Some(n) = named {
            return n.into();
        }
        let mm = value / 100.0;
        let v = if unit == 2 { mm / 25.4 } else { mm };
        return p.wrap(&format!("{:.*}", p.printf.unwrap_or(6), v));
    }
    let v = p.convert(value);
    if !v.is_finite() {
        return "####".into();
    }
    if p.nn == 1 && v < 0.0 {
        return format!("({})", p.wrap(&number_text(doc, &p, -v)));
    }
    p.wrap(&number_text(doc, &p, v))
}

fn number_text(doc: &CadDocument, p: &Picture, v: f64) -> String {
    let z = p.zeros();
    if let Some(au) = p.au {
        let mode = if au == 5 {
            doc.header.angular_unit_format as i64
        } else {
            au
        };
        let prec =
            p.pr.unwrap_or(doc.header.angular_unit_precision.max(0) as usize);
        return angle_text(v, mode, prec.min(16), z, true);
    }
    let prec =
        p.pr.unwrap_or(doc.header.linear_unit_precision.max(0) as usize)
            .min(16);
    // `%qf2` / `%qf4`: an angle in radians whose `%lu` number is the angle
    // mode, normalised to one turn with 2, as is with 4.
    if p.qf & 6 != 0 {
        return angle_text(v, p.lu.unwrap_or(2), prec, z, p.qf & 2 != 0);
    }
    unit_text(v, p.linear_mode(doc), prec, z, p.ds.unwrap_or('.'), p.th)
}

fn format_point(doc: &CadDocument, pt: [f64; 3], pic: &str) -> String {
    let p = Picture::parse(pic);
    let bits = p.pt.unwrap_or(7);
    let sep = format!("{} ", p.ls.unwrap_or(','));
    let parts: Vec<String> = (0..3)
        .filter(|i| bits & (1 << i) != 0)
        .map(|i| number_text(doc, &p, p.convert(pt[i])))
        .collect();
    p.wrap(&parts.join(&sep))
}

/// `text`, a number written without its sign, with the sign: one that rounds
/// to zero has none.
fn signed(negative: bool, text: String) -> String {
    let rounds_to_zero = text.contains('0') && !text.contains(|c| matches!(c, '1'..='9'));
    if negative && !rounds_to_zero {
        format!("-{text}")
    } else {
        text
    }
}

/// A number without a format: six decimals.
fn six_decimals(v: f64) -> String {
    signed(v < 0.0, format!("{:.6}", v.abs()))
}

fn unit_text(v: f64, mode: i64, prec: usize, z: Zeros, ds: char, th: Option<char>) -> String {
    let a = v.abs();
    let decimal = |x: f64, p: usize| {
        let m = 10f64.powi(p as i32);
        let mut s = format!("{:.*}", p, (x * m).round() / m);
        if z.trailing && s.contains('.') {
            s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        }
        if z.leading && s.starts_with("0.") {
            s.remove(0);
        }
        // Only the decimal point takes the decimal separator; a thousands
        // separator that is a period stays one (`1.234,57`).
        let (int, frac) = s.split_at(s.find('.').unwrap_or(s.len()));
        let frac = frac.replacen('.', &ds.to_string(), 1);
        let int = match th {
            Some(t) => {
                let mut grouped = String::new();
                for (i, c) in int.chars().enumerate() {
                    if i > 0 && (int.len() - i) % 3 == 0 {
                        grouped.push(t);
                    }
                    grouped.push(c);
                }
                grouped
            }
            None => int.to_string(),
        };
        format!("{int}{frac}")
    };
    // Whole units and a reduced 1/2^prec fraction.
    let fraction = |x: f64| {
        let den = 1i64 << prec.min(8);
        let n = (x * den as f64).round() as i64;
        let (whole, mut num, mut den) = (n / den, n % den, den);
        while num != 0 && num % 2 == 0 {
            num /= 2;
            den /= 2;
        }
        (whole, num, den)
    };
    let text = match mode {
        1 => {
            // The mantissa rounds half away from zero (1234.5 → 1.235E+03 at
            // three decimals), on the value scaled by an exact power of ten.
            let mut e = if a > 0.0 { a.log10().floor() as i32 } else { 0 };
            let scaled = |e: i32| {
                let k = prec as i32 - e;
                if k >= 0 {
                    (a * 10f64.powi(k)).round()
                } else {
                    (a / 10f64.powi(-k)).round()
                }
            };
            let mut n = scaled(e);
            if n >= 10f64.powi(prec as i32 + 1) {
                e += 1;
                n = scaled(e);
            }
            let digits = format!("{:01$.0}", n, prec + 1);
            #[expect(clippy::string_slice, reason = "the mantissa is formatted as ASCII digits")]
            let m = match prec {
                0 => digits,
                _ => format!("{}{ds}{}", &digits[..1], &digits[1..]),
            };
            format!("{m}E{}{:02}", if e < 0 { '-' } else { '+' }, e.abs())
        }
        3 => {
            let m = 10f64.powi(prec as i32);
            let total = (a * m).round() / m;
            let feet = (total / 12.0).trunc();
            let inches = total - feet * 12.0;
            if z.feet && feet == 0.0 {
                format!("{}\"", decimal(inches, prec))
            } else if z.inches && inches == 0.0 {
                format!("{feet}'")
            } else {
                format!("{feet}'-{}\"", decimal(inches, prec))
            }
        }
        4 => {
            let (inches, num, den) = fraction(a);
            let (feet, inch) = (inches / 12, inches % 12);
            let frac = if num != 0 {
                format!("{num}/{den}")
            } else {
                String::new()
            };
            let inch_text = |drop_zero: bool| match (inch, frac.is_empty()) {
                (0, false) if drop_zero => frac.clone(),
                (i, false) => format!("{i} {frac}"),
                (i, true) => i.to_string(),
            };
            if z.feet && feet == 0 {
                format!("{}\"", inch_text(true))
            } else if z.inches && inch == 0 && num == 0 {
                format!("{feet}'")
            } else {
                format!("{feet}'-{}\"", inch_text(false))
            }
        }
        5 => {
            let (whole, num, den) = fraction(a);
            match (whole, num) {
                (w, 0) => format!("{w}"),
                (0, n) => format!("{n}/{den}"),
                (w, n) => format!("{w} {n}/{den}"),
            }
        }
        _ => decimal(a, prec),
    };
    signed(v < 0.0, text)
}

/// An angle in the units `mode`: brought to one turn with `normalize`, else
/// with its sign and its turns.
fn angle_text(rad: f64, mode: i64, prec: usize, z: Zeros, normalize: bool) -> String {
    use std::f64::consts::TAU;
    // The letters of a bearing say its side: it has no sign.
    let has_sign = !normalize && mode != 4;
    let a = if normalize {
        rad.rem_euclid(TAU)
    } else if has_sign {
        rad.abs()
    } else {
        rad
    };
    let fixed = |x: f64| {
        let mut s = format!("{x:.prec$}");
        if z.trailing && s.contains('.') {
            s = s.trim_end_matches('0').trim_end_matches('.').to_string();
        }
        if z.leading && s.starts_with("0.") {
            s.remove(0);
        }
        s
    };
    let dms = |deg: f64| match prec {
        0 => format!("{}d", deg.round()),
        1 | 2 => {
            let m = (deg * 60.0).round() as i64;
            format!("{}d{}'", m / 60, m % 60)
        }
        _ => {
            let k = prec.saturating_sub(4);
            let scale = 10f64.powi(k as i32);
            let s = (deg * 3600.0 * scale).round() / scale;
            let whole = s.trunc() as i64;
            let sec = s - (whole - whole % 60) as f64;
            format!("{}d{}'{:.k$}\"", whole / 3600, whole % 3600 / 60, sec)
        }
    };
    // An angle within one turn that rounds to 360 degrees is none.
    let turned = |text: String, none: String| {
        if normalize && text.starts_with("360") {
            none
        } else {
            text
        }
    };
    let text = match mode {
        1 => turned(dms(a.to_degrees()), dms(0.0)),
        2 => format!("{}g", fixed(a * 200.0 / std::f64::consts::PI)),
        3 => format!("{}r", fixed(a)),
        4 => {
            let deg = a.to_degrees();
            let (ns, bearing, ew) = if deg <= 90.0 {
                ('N', 90.0 - deg, 'E')
            } else if deg <= 180.0 {
                ('N', deg - 90.0, 'W')
            } else if deg <= 270.0 {
                ('S', 270.0 - deg, 'W')
            } else {
                ('S', deg - 270.0, 'E')
            };
            let text = dms(bearing);
            if prec > 0 && text == dms(90.0) {
                ew.to_string()
            } else if prec > 0 && text == dms(0.0) {
                ns.to_string()
            } else {
                format!("{ns} {text} {ew}")
            }
        }
        _ => turned(fixed(a.to_degrees()), fixed(0.0)),
    };
    signed(has_sign && rad < 0.0, text)
}

fn picture_number(pic: &str, key: &str) -> Option<u32> {
    after(pic, key)?
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .ok()
}

fn text_case(s: String, pic: &str) -> String {
    match picture_number(pic, "%tc") {
        Some(1) => s.to_uppercase(),
        Some(2) => s.to_lowercase(),
        Some(3) => {
            let mut c = s.chars();
            match c.next() {
                Some(f) => f.to_uppercase().chain(c).collect(),
                None => s,
            }
        }
        Some(4) => {
            let mut out = String::with_capacity(s.len());
            let mut start = true;
            for c in s.chars() {
                if start {
                    out.extend(c.to_uppercase());
                } else {
                    out.push(c);
                }
                start = c.is_whitespace();
            }
            out
        }
        _ => s,
    }
}

fn nonempty(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn filename_parts(p: &str, bits: u32) -> Option<String> {
    #[expect(
        clippy::string_slice,
        reason = "the offset comes from `rfind` of an ASCII character on the same string"
    )]
    let (dir, sep, base) = match p.rfind(['/', '\\']) {
        Some(i) => (&p[..i], &p[i..i + 1], &p[i + 1..]),
        None => ("", "\\", p),
    };
    let (stem, ext) = base.rsplit_once('.').unwrap_or((base, ""));
    let mut s = String::new();
    if bits & 1 != 0 {
        s.push_str(dir);
    }
    if bits & 2 != 0 {
        if !s.is_empty() {
            s.push_str(sep);
        }
        s.push_str(stem);
    }
    if bits & 4 != 0 {
        if !s.is_empty() {
            s.push('.');
        }
        s.push_str(ext);
    }
    nonempty(&s)
}
fn filepath(doc: &CadDocument) -> Option<String> {
    doc.source_path.as_deref().and_then(nonempty)
}

// ── DIESEL ─────────────────────────────────────────────────────────────────

fn diesel_eval(doc: &CadDocument, s: &str, ctx: &dyn FieldContext) -> Option<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' && i + 1 < chars.len() && chars[i + 1] == '(' {
            let mut depth = 0;
            let mut j = i + 1;
            while j < chars.len() {
                match chars[j] {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            let inner: String = chars[i + 2..j].iter().collect();
            out.push_str(&diesel_macro(doc, &inner, ctx)?);
            i = j + 1;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    Some(out)
}

/// set; an unknown function concatenates its arguments (DIESEL's own fallback).
fn diesel_macro(doc: &CadDocument, inner: &str, ctx: &dyn FieldContext) -> Option<String> {
    let parts = split_top_commas(inner);
    let func = parts[0].trim().to_lowercase();
    let raw: Vec<&str> = parts[1..].iter().map(|s| s.trim()).collect();
    let ev = |i: usize| -> Option<String> {
        let a = raw.get(i)?;
        diesel_eval(doc, a.trim_matches('"'), ctx)
    };

    // Control-flow functions evaluate their branches lazily.
    match func.as_str() {
        "if" => {
            let cond = ev(0)?;
            let take = cond
                .trim()
                .parse::<f64>()
                .map(|n| n != 0.0)
                .unwrap_or(!cond.trim().is_empty());
            return if take {
                ev(1)
            } else if raw.len() > 2 {
                ev(2)
            } else {
                Some(String::new())
            };
        }
        "nth" => {
            let w: usize = ev(0)?.trim().parse().ok()?;
            return ev(1 + w).or(Some(String::new()));
        }
        "index" => {
            let w: usize = ev(0)?.trim().parse().ok()?;
            return Some(ev(1)?.split(',').nth(w).unwrap_or("").to_string());
        }
        _ => {}
    }

    // Everything else evaluates all arguments first.
    let mut args = Vec::with_capacity(raw.len());
    for i in 0..raw.len() {
        args.push(ev(i)?);
    }
    let a = |i: usize| args.get(i).cloned().unwrap_or_default();
    let n = |i: usize| a(i).trim().parse::<f64>().unwrap_or(0.0);
    let ni = |i: usize| a(i).trim().parse::<i64>().unwrap_or(0);

    Some(match func.as_str() {
        "getvar" => return getvar(doc, &a(0), ctx),
        "getenv" => ctx.getenv(&a(0)).unwrap_or_default(),
        "eval" => return diesel_eval(doc, &a(0), ctx),
        "substr" => {
            let chars: Vec<char> = a(0).chars().collect();
            let s0 = args
                .get(1)
                .and_then(|x| x.parse::<usize>().ok())
                .unwrap_or(1)
                .saturating_sub(1);
            let end = match args.get(2).and_then(|x| x.parse::<usize>().ok()) {
                Some(l) => (s0 + l).min(chars.len()),
                None => chars.len(),
            };
            chars
                .get(s0..end)
                .map(|c| c.iter().collect())
                .unwrap_or_default()
        }
        "strlen" => a(0).chars().count().to_string(),
        "upper" => a(0).to_uppercase(),
        "strfill" => a(0).repeat(ni(1).max(0) as usize),
        "eq" => bool_str(a(0) == a(1)),
        "=" => bool_str(n(0) == n(1)),
        "!=" => bool_str(n(0) != n(1)),
        "<" => bool_str(n(0) < n(1)),
        ">" => bool_str(n(0) > n(1)),
        "<=" => bool_str(n(0) <= n(1)),
        ">=" => bool_str(n(0) >= n(1)),
        "and" => (0..args.len())
            .map(&ni)
            .fold(!0i64, |acc, x| acc & x)
            .to_string(),
        "or" => (0..args.len())
            .map(&ni)
            .fold(0i64, |acc, x| acc | x)
            .to_string(),
        "xor" => (0..args.len())
            .map(&ni)
            .fold(0i64, |acc, x| acc ^ x)
            .to_string(),
        "+" => num_str((0..args.len()).map(&n).sum()),
        "*" => num_str((0..args.len()).map(&n).product()),
        "-" => num_str((1..args.len()).map(&n).fold(n(0), |acc, x| acc - x)),
        "/" => num_str(
            (1..args.len())
                .map(&n)
                .fold(n(0), |acc, x| if x != 0.0 { acc / x } else { acc }),
        ),
        "fix" => (n(0).trunc() as i64).to_string(),
        "rtos" => rtos(n(0), args.get(2).and_then(|x| x.parse().ok())),
        "angtos" => angtos(n(0), ni(1), args.get(2).and_then(|x| x.parse().ok())),
        "edtime" => edtime(n(0), &a(1)),
        "time" => (((ctx.now_julian() - 2_440_587.5) * 86_400.0).round() as i64).to_string(),
        // Unknown function — DIESEL concatenates the evaluated arguments.
        _ => args.join(""),
    })
}

/// ACAD system variables the engine answers directly (from the document +
/// context clock); anything else is delegated to the host via
/// [`FieldContext::getvar`]. `None` keeps the cached field text.
fn getvar(doc: &CadDocument, name: &str, ctx: &dyn FieldContext) -> Option<String> {
    let key = name.trim().trim_start_matches('*').to_lowercase();
    match key.as_str() {
        "cdate" => {
            let (y, mo, d, h, mi, s) = julian_parts(ctx.now_julian());
            Some(format!(
                "{:04}{:02}{:02}.{:02}{:02}{:02}",
                y, mo, d, h, mi, s
            ))
        }
        // DATE counts the day fraction from midnight.
        "date" => Some(format!("{:.6}", ctx.now_julian() + 0.5)),
        "loginname" => ctx.login(),
        "tdcreate" => Some(format!("{:.6}", doc.header.create_date_julian)),
        "tducreate" => Some(format!("{:.6}", doc.header.universal_create_or_local())),
        "tdupdate" => Some(format!("{:.6}", doc.header.update_date_julian)),
        "tduupdate" => Some(format!("{:.6}", doc.header.universal_update_or_local())),
        _ => ctx.getvar(name),
    }
}

fn split_top_commas(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0;
    let mut cur = String::new();
    for c in s.chars() {
        match c {
            '(' => {
                depth += 1;
                cur.push(c);
            }
            ')' => {
                depth -= 1;
                cur.push(c);
            }
            ',' if depth == 0 => {
                parts.push(cur.clone());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    parts
}

fn bool_str(b: bool) -> String {
    if b { "1" } else { "0" }.to_string()
}

// ── pure numeric / date formatting ─────────────────────────────────────────

fn num_str(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{}", x)
    }
}

/// `$(rtos,value[,mode,prec])` — decimal with `prec` fractional digits (4).
fn rtos(val: f64, prec: Option<usize>) -> String {
    signed(val < 0.0, format!("{:.*}", prec.unwrap_or(4), val.abs()))
}

/// `$(angtos,value[,mode,prec])` — `value` in radians; mode 3 = radians, else degrees.
fn angtos(val: f64, mode: i64, prec: Option<usize>) -> String {
    angle_text(val, mode, prec.unwrap_or(0), Zeros::default(), true)
}

/// Gregorian (Y, M, D, h, m, s) for an astronomical Julian date.
pub fn julian_parts(jd: f64) -> (i64, u32, u32, u32, u32, u32) {
    if jd <= 0.0 {
        return (0, 1, 1, 0, 0, 0);
    }
    let secs = ((jd - 2_440_587.5) * 86_400.0).round() as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (h, mi, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // days → civil date (Howard Hinnant).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y, m as u32, d as u32, h as u32, mi as u32, s as u32)
}

/// Day of week for a Julian date: 0 = Sunday … 6 = Saturday.
pub(crate) fn weekday(jd: f64) -> u32 {
    let secs = ((jd - 2_440_587.5) * 86_400.0).round() as i64;
    let days = secs.div_euclid(86_400);
    (days + 4).rem_euclid(7) as u32
}

/// Format (Y, M, D, h, m, s) with a .NET-style picture (`yyyy`, `yy`, `MM`,
/// `dd`, `HH`, `mm`, `ss`) — used by `\AcVar … \f "…"`.
pub fn format_dt(dt: (i64, u32, u32, u32, u32, u32), fmt: &str) -> String {
    format_dt_in(dt, fmt, &DateLocale::default())
}

pub fn format_dt_in(dt: (i64, u32, u32, u32, u32, u32), fmt: &str, loc: &DateLocale) -> String {
    let regional = match fmt {
        "%x" => Some(loc.short_date.clone()),
        "%#x" => Some(loc.long_date.clone()),
        "%X" | "%#X" => Some(loc.long_time.clone()),
        "%c" => Some(format!("{} {}", loc.short_date, loc.long_time)),
        "%#c" => Some(format!("{} {}", loc.long_date, loc.long_time)),
        _ => None,
    };
    let fmt = regional.as_deref().unwrap_or(fmt);
    let (y, mo, d, h, mi, s) = dt;
    let h12 = if h % 12 == 0 { 12 } else { h % 12 };
    // Day of week from the civil date (0 = Sunday).
    let wd = {
        let (yy, mm) = if mo <= 2 { (y - 1, mo + 12) } else { (y, mo) };
        let k = yy.rem_euclid(100);
        let j = yy.div_euclid(100);
        let zeller = (d as i64 + (13 * (mm as i64 + 1)) / 5 + k + k / 4 + j / 4 + 5 * j) % 7;
        ((zeller + 6) % 7) as usize // Zeller: 0 = Saturday
    };
    let month = (mo as usize).clamp(1, 12) - 1;
    let chars: Vec<char> = fmt.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\'' || c == '"' {
            let end = chars[i + 1..]
                .iter()
                .position(|&x| x == c)
                .map_or(chars.len(), |p| i + 1 + p);
            out.extend(&chars[i + 1..end]);
            i = end + 1;
            continue;
        }
        if c == '\\' && i + 1 < chars.len() {
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }
        let mut n = 1;
        while i + n < chars.len() && chars[i + n] == c {
            n += 1;
        }
        let ampm = if h < 12 { &loc.am } else { &loc.pm };
        match c {
            // One letter writes the number as is, two pad it to two digits.
            'd' => match n {
                1 | 2 => write!(out, "{d:0n$}").unwrap(),
                3 => out.push_str(&loc.days_abbr[wd]),
                _ => out.push_str(&loc.days[wd]),
            },
            'M' => match n {
                1 | 2 => write!(out, "{mo:0n$}").unwrap(),
                3 => out.push_str(&loc.months_abbr[month]),
                _ => out.push_str(&loc.months[month]),
            },
            'y' => match n {
                1 | 2 => write!(out, "{:0n$}", (y % 100).unsigned_abs()).unwrap(),
                _ => write!(out, "{y:0n$}").unwrap(),
            },
            'h' => write!(out, "{h12:0w$}", w = n.min(2)).unwrap(),
            'H' => write!(out, "{h:0w$}", w = n.min(2)).unwrap(),
            'm' => write!(out, "{mi:0w$}", w = n.min(2)).unwrap(),
            's' => write!(out, "{s:0w$}", w = n.min(2)).unwrap(),
            't' => {
                if n == 1 {
                    out.extend(ampm.chars().next());
                } else {
                    out.push_str(ampm);
                }
            }
            _ => {
                out.extend(&chars[i..i + n]);
            }
        }
        i += n;
    }
    out
}

/// `$(edtime,time,picture)` — format the Julian `time` per a DIESEL picture
/// (case-sensitive tokens; longest match first). `MM` = minutes, `MO` = month.
fn edtime(jd: f64, pic: &str) -> String {
    let (y, mo, d, h, mi, s) = julian_parts(jd);
    let wd = weekday(jd);
    let ampm = pic.contains("AM/PM")
        || pic.contains("am/pm")
        || pic.contains("A/P")
        || pic.contains("a/p");
    let hh = if ampm {
        let x = h % 12;
        if x == 0 {
            12
        } else {
            x
        }
    } else {
        h
    };
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    const DAYS: [&str; 7] = [
        "Sunday",
        "Monday",
        "Tuesday",
        "Wednesday",
        "Thursday",
        "Friday",
        "Saturday",
    ];
    let month = MONTHS[(mo as usize).clamp(1, 12) - 1];
    let day = DAYS[(wd as usize) % 7];
    let toks: [(&str, String); 17] = [
        ("MONTH", month.to_string()),
        ("MON", month.chars().take(3).collect()),
        ("MO", format!("{:02}", mo)),
        ("DDDD", day.to_string()),
        ("DDD", day.chars().take(3).collect()),
        ("DD", format!("{:02}", d)),
        ("YYYY", format!("{:04}", y)),
        ("YY", format!("{:02}", (y % 100).unsigned_abs())),
        ("HH", format!("{:02}", hh)),
        ("MM", format!("{:02}", mi)),
        ("SS", format!("{:02}", s)),
        ("AM/PM", if h < 12 { "AM" } else { "PM" }.to_string()),
        ("am/pm", if h < 12 { "am" } else { "pm" }.to_string()),
        ("A/P", if h < 12 { "A" } else { "P" }.to_string()),
        ("a/p", if h < 12 { "a" } else { "p" }.to_string()),
        ("M", format!("{}", mo)),
        ("D", format!("{}", d)),
    ];
    let chars: Vec<char> = pic.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    'scan: while i < chars.len() {
        for (tok, val) in &toks {
            let tl = tok.chars().count();
            if i + tl <= chars.len() && chars[i..i + tl].iter().collect::<String>() == *tok {
                out.push_str(val);
                i += tl;
                continue 'scan;
            }
        }
        if chars[i] == 'H' {
            write!(out, "{}", hh).unwrap();
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

// ── authoring ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq)]
pub struct NewField {
    pub evaluator: String,
    pub code: String,
    pub objects: Vec<Handle>,
    pub value: CellValue,
    pub evaluation_option: i32,
}

impl NewField {
    pub fn new(code: impl Into<String>, display: impl Into<String>) -> Self {
        let code = code.into();
        let display = display.into();
        let evaluator = code_evaluator(&code).to_string();
        let mut value = CellValue::text(&display);
        value.flags = 4;
        value.format = code_format(&code).to_string();
        // The reference application leaves the Date field on demand only.
        // A count is an integer value (`####` while its code is empty).
        if evaluator.starts_with("AcCount") {
            if let Ok(n) = display.parse::<i64>() {
                value = CellValue::integer(n);
                value.flags = 4;
            }
        }
        let evaluation_option = if evaluator == "AcVar" && code_word(&code, 1) == Some("Date") {
            32
        } else {
            63
        };
        Self {
            evaluator,
            code,
            objects: Vec::new(),
            value,
            evaluation_option,
        }
    }
}

fn code_evaluator(code: &str) -> &str {
    code_word(code, 0).unwrap_or("")
}

fn code_word(code: &str, n: usize) -> Option<&str> {
    code.trim()
        .trim_start_matches('\\')
        .split_whitespace()
        .nth(n)
}

fn code_format(code: &str) -> &str {
    code.split_once("\\f ")
        .map(|(_, f)| f.trim().trim_matches('"'))
        .unwrap_or("")
}

fn field_text_checksum(text: &str) -> f64 {
    text.encode_utf16()
        .enumerate()
        .map(|(i, u)| (i as f64 + 1.0) * u as f64)
        .sum()
}

#[derive(Clone, Copy, PartialEq)]
enum TextHostKind {
    MText,
    Text,
    AttributeDefinition,
    Attribute,
}

/// How an edge of a table's grid is drawn.
#[derive(Clone, PartialEq)]
struct TableEdge {
    color: crate::types::Color,
    line_weight: crate::types::LineWeight,
    linetype: String,
    hidden: bool,
}

type TableBlockPlan = (
    Vec<((usize, usize), crate::entities::MText)>,
    Vec<crate::entities::Line>,
    Vec<crate::entities::Solid>,
);

/// A table's picture block is drawn at the table's insertion point without
/// a rotation of its own, so it holds the table already turned to its
/// horizontal direction: the plan, laid out along +X, is turned about the
/// insertion point (the block origin) to that direction.
fn along_table_direction(
    t: &Table,
    (mut texts, mut lines, mut fills): TableBlockPlan,
) -> TableBlockPlan {
    use crate::types::Vector3;
    let direction = t.horizontal_direction;
    let length = direction.x.hypot(direction.y);
    if !length.is_finite() || length < 1e-12 {
        return (texts, lines, fills);
    }
    let (cos, sin) = (direction.x / length, direction.y / length);
    if (cos - 1.0).abs() < 1e-15 && sin.abs() < 1e-15 {
        return (texts, lines, fills);
    }
    let turn = |p: Vector3| Vector3::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos, p.z);
    let angle = sin.atan2(cos);
    for (_, text) in &mut texts {
        text.insertion_point = turn(text.insertion_point);
        text.rotation = angle;
        text.dwg_x_direction = None;
    }
    for line in &mut lines {
        line.start = turn(line.start);
        line.end = turn(line.end);
    }
    for fill in &mut fills {
        fill.first_corner = turn(fill.first_corner);
        fill.second_corner = turn(fill.second_corner);
        fill.third_corner = turn(fill.third_corner);
        fill.fourth_corner = turn(fill.fourth_corner);
    }
    (texts, lines, fills)
}

impl CadDocument {
    pub fn set_text_field(
        &mut self,
        host: Handle,
        template: &str,
        children: Vec<NewField>,
    ) -> Option<Handle> {
        let kind = self.text_host(host, |_, _, kind| kind)?;
        let display = template_display(template, &children, kind == TextHostKind::MText)?;
        self.remove_text_field(host);

        for (dxf, cpp) in [("FIELD", "AcDbField"), ("FIELDLIST", "AcDbFieldList")] {
            if !self.classes.contains(dxf) {
                let mut class = crate::classes::DxfClass::new(dxf, cpp);
                class.proxy_flags = crate::classes::ProxyFlags(1152);
                self.classes.add_or_update(class);
            }
        }

        // ACAD_XDICTIONARY of the host (reuse an existing one).
        let existing = self.text_host(host, |common, _, _| common.xdictionary_handle)?;
        let xdict = match existing {
            Some(h) if matches!(self.objects.get(&h), Some(ObjectType::Dictionary(_))) => h,
            _ => {
                let h = self.allocate_handle();
                let mut d = Dictionary::new();
                d.handle = h;
                d.owner = host;
                d.hard_owner = true;
                self.objects.insert(h, ObjectType::Dictionary(d));
                h
            }
        };
        let field_dict = self.allocate_handle();
        let mut d = Dictionary::new();
        d.handle = field_dict;
        d.owner = xdict;
        d.hard_owner = true;
        d.reactors = vec![xdict];
        let container = self.allocate_handle();
        d.add_entry("TEXT", container);
        self.objects.insert(field_dict, ObjectType::Dictionary(d));
        if let Some(ObjectType::Dictionary(x)) = self.objects.get_mut(&xdict) {
            x.add_entry("ACAD_FIELD", field_dict);
        }

        let child_handles: Vec<Handle> = children.iter().map(|_| self.allocate_handle()).collect();
        if children.iter().any(|c| hyperlink_xdata(&c.code).is_some())
            && self.app_ids.get("PE_URL").is_none()
        {
            use crate::tables::TableEntry;
            let mut app = crate::tables::AppId::new("PE_URL");
            app.set_handle(self.allocate_handle());
            _ = self.app_ids.add(app);
        }

        let mut checksum = CellValue::number(field_text_checksum(&display));
        checksum.flags = 2;
        checksum.formatted_value.clear();
        let mut child_values = Vec::new();
        if kind == TextHostKind::AttributeDefinition {
            let mut v = CellValue::integer(1);
            v.flags = 2;
            v.formatted_value.clear();
            child_values.push(FieldChildValue {
                key: "ACFD_FIELDTEXT_ATTDEF".into(),
                value: v,
            });
        }
        child_values.push(FieldChildValue {
            key: "ACFD_FIELDTEXT_CHECKSUM".into(),
            value: checksum,
        });
        let mut empty = CellValue::new();
        empty.flags = 3;
        let container_field = Field {
            handle: container,
            owner: field_dict,
            evaluator_id: "_text".into(),
            code: template.into(),
            child_fields: child_handles.clone(),
            evaluation_option: 63,
            state: if kind == TextHostKind::MText { 13 } else { 9 },
            evaluation_status: 2,
            value: empty,
            child_values,
            ..Field::default()
        };
        let mut all = vec![container_field];
        for (child, handle) in children.into_iter().zip(&child_handles) {
            self.push_field_tree(child, *handle, container, &mut all);
        }

        self.register_fields(all);

        self.text_host(host, |common, text, _| {
            common.xdictionary_handle = Some(xdict);
            *text = display;
        })?;
        Some(container)
    }

    fn table_block_plan(
        &self,
        t: &Table,
        extra: &[(usize, usize)],
    ) -> TableBlockPlan {
        use crate::entities::table::BorderPropertyFlags as B;
        use crate::entities::table::CellEdgeFlags as E;
        use crate::entities::table::CellStylePropertyFlags as P;
        use crate::entities::table::LegacyTableStyleOverride as Older;
        use crate::entities::table::{CellBorder, CellStyle, TableCell};
        use crate::entities::{Line, MText, Solid};
        use crate::objects::RowCellStyle;
        use crate::types::{Color, DxfVersion, LineWeight, Transparency, Vector3};
        let style = t
            .table_style_handle
            .and_then(|h| match self.objects.get(&h) {
                Some(ObjectType::TableStyle(s)) => Some(s.clone()),
                _ => None,
            });
        let legacy = t.legacy_style_override.clone().unwrap_or_default();
        let drawable = |h: &f64| *h > 0.0 && h.is_finite();
        let fits = |m: &f64| *m >= 0.0 && m.is_finite();
        // What a table older than R2010 states for the whole of itself, where
        // its flags say so, comes before its table style.
        let stated_margin = |bit: i32, own: Option<f64>| {
            own.filter(|_| legacy.flags & bit != 0).filter(fits)
        };
        let across = stated_margin(Older::HORIZONTAL_MARGIN, legacy.horizontal_cell_margin);
        let down = stated_margin(Older::VERTICAL_MARGIN, legacy.vertical_cell_margin);
        let title = !legacy.title_suppressed.unwrap_or(false);
        let header = !legacy.header_suppressed.unwrap_or(false);
        // The kind of a row: title, header, data.
        let row_kind = |r: usize| {
            // Newer tables name each row's cell style (1 title, 2 header, 3 data).
            let named_kind = t
                .rows
                .get(r)
                .map(|row| row.style_id)
                .filter(|id| (1..=3).contains(id));
            if let Some(id) = named_kind {
                (id - 1) as usize
            } else if title && r == 0 {
                0
            } else if header && r == usize::from(title) {
                1
            } else {
                2
            }
        };
        // (text height, alignment) of a row by its kind.
        let row_style = |kind: usize| {
            style.as_ref().map_or((0.18, 5), |s| {
                // Newer styles keep their rows as the named cell styles.
                let named = s.modern_overrides.iter().find(|(_, n)| {
                    n.name
                        .eq_ignore_ascii_case(["_TITLE", "_HEADER", "_DATA"][kind])
                });
                match named {
                    Some((_, n)) if drawable(&n.cell_style.content_format.text_height) => (
                        n.cell_style.content_format.text_height,
                        n.cell_style.content_format.cell_alignment,
                    ),
                    _ => {
                        let rs = [&s.title_row_style, &s.header_row_style, &s.data_row_style][kind];
                        let height = Some(rs.text_height).filter(drawable);
                        (height.unwrap_or(0.18), rs.alignment as i32)
                    }
                }
            })
        };
        // The older record keeps only the values its flags name, in order: the
        // place of a kind of row's, for the three bits of a property.
        let stated_at = |bits: [i32; 3], kind: usize| {
            let stated = |bit: &&i32| legacy.flags & **bit != 0;
            let bit = bits.get(kind).filter(stated)?;
            Some(bits.iter().take_while(|b| *b != bit).filter(stated).count())
        };
        let stated_height = |kind: usize| {
            let height = legacy.row_heights.get(stated_at(Older::TEXT_HEIGHTS, kind)?)?;
            Some(*height).filter(drawable)
        };
        let stated_color = |kind: usize| {
            legacy.row_colors.get(stated_at(Older::TEXT_COLORS, kind)?).copied()
        };
        // A text style by its handle, else by its name.
        let text_style = |handle: Option<Handle>, name: &str| {
            handle
                .filter(|h| !h.is_null())
                .and_then(|h| self.text_styles.iter().find(|s| s.handle == h))
                .or_else(|| {
                    // A style for a shape file has no name.
                    let name = Some(name).filter(|n| !n.is_empty())?;
                    self.text_styles.get(name)
                })
        };
        // Words that state no height take the fixed height of the text style
        // their table style gives the row, where it has one. BricsCAD takes no
        // notice here of the text style the words are in.
        let style_by_kind = [0, 1, 2].map(|kind: usize| {
            let s = style.as_ref()?;
            let rs = [&s.title_row_style, &s.header_row_style, &s.data_row_style][kind];
            let name = ["_TITLE", "_HEADER", "_DATA"][kind];
            s.cell_styles()
                .find(|n| n.name.eq_ignore_ascii_case(name))
                .and_then(|n| text_style(Some(n.cell_style.content_format.text_style), ""))
                .or_else(|| text_style(rs.text_style_handle, &rs.text_style_name))
        });
        // The colours, the fill and the edges of a row by its kind.
        let drawn_by_kind = [0, 1, 2].map(|kind: usize| {
            let Some(s) = style.as_ref() else {
                return RowCellStyle::new();
            };
            let rs = [&s.title_row_style, &s.header_row_style, &s.data_row_style][kind];
            s.cell_style(["_TITLE", "_HEADER", "_DATA"][kind])
                .map_or_else(|| rs.clone(), |n| n.cell_style.to_row_style())
        });
        // The fill of a row by its kind, as the older record has it, else the
        // table style.
        let fill_of_kind = |kind: usize| {
            let of = &drawn_by_kind[kind];
            let none = stated_at(Older::FILL_NONE, kind).and_then(|i| legacy.row_fill_none.get(i));
            let color = stated_at(Older::FILL_COLORS, kind).and_then(|i| legacy.row_fill_colors.get(i));
            let filled = none.map_or(of.fill_enabled, |none| !none);
            filled.then(|| color.copied().unwrap_or(of.fill_color))
        };
        // The margins of a row by its kind: left, top, right, bottom. From R2010
        // on they are on the cell style of each kind of row; an older drawing may
        // have those too, and its programs go by the style's own.
        let older = self.version < DxfVersion::AC1024;
        let margins_by_kind = [0, 1, 2].map(|kind: usize| {
            let Some(s) = style.as_ref() else {
                return [0.06; 4];
            };
            let name = ["_TITLE", "_HEADER", "_DATA"][kind];
            let whole = [s.horizontal_margin, s.vertical_margin];
            s.cell_styles()
                .find(|n| n.name.eq_ignore_ascii_case(name) && !older)
                .and_then(|n| {
                    let (across, down) = n.cell_style.margins()?;
                    Some([across, down, n.cell_style.right_margin, n.cell_style.bottom_margin])
                })
                .filter(|all| all.iter().all(fits))
                .unwrap_or([whole[0], whole[1], whole[0], whole[1]])
                .map(|m| Some(m).filter(fits).unwrap_or(0.06))
        });
        let by_block = |c: &mut EntityCommon| {
            c.layer.clone_from(&t.common.layer);
            c.color = Color::ByBlock;
            c.transparency = Transparency::ByBlock;
        };
        let widths: Vec<f64> = t.columns.iter().map(|c| c.width).collect();
        let heights: Vec<f64> = t.rows.iter().map(|r| r.height).collect();
        let (nr, nc) = (heights.len(), widths.len());
        let xs: Vec<f64> = std::iter::once(0.0)
            .chain(widths.iter().scan(0.0, |a, w| {
                *a += w;
                Some(*a)
            }))
            .collect();
        let ys: Vec<f64> = std::iter::once(0.0)
            .chain(heights.iter().scan(0.0, |a, h| {
                *a += h;
                Some(*a)
            }))
            .collect();
        // Merged regions: the top-left cell spans its merge width and height;
        // `owner[r][c]` is the cell a grid square belongs to.
        let mut owner: Vec<Vec<(usize, usize)>> =
            (0..nr).map(|r| (0..nc).map(|c| (r, c)).collect()).collect();
        let mut span = vec![vec![(1usize, 1usize); nc]; nr];
        // Merges come as the table's merged ranges (binary files) or as the
        // origin cell's merge width and height (DXF).
        let mut regions: Vec<(usize, usize, usize, usize)> = t
            .merged_ranges
            .iter()
            .map(|m| (m.top_row, m.left_col, m.col_count(), m.row_count()))
            .collect();
        for (r, row) in t.rows.iter().enumerate() {
            for (c, cell) in row.cells.iter().enumerate().take(nc) {
                let (w, h) = (
                    cell.merge_width.max(1) as usize,
                    cell.merge_height.max(1) as usize,
                );
                if w > 1 || h > 1 {
                    regions.push((r, c, w, h));
                }
            }
        }
        for (r, c, w, h) in regions {
            if r >= nr || c >= nc || owner[r][c] != (r, c) || (w <= 1 && h <= 1) {
                continue;
            }
            span[r][c] = (w.min(nc - c), h.min(nr - r));
            for row in &mut owner[r..(r + h).min(nr)] {
                row[c..(c + w).min(nc)].fill((r, c));
            }
        }
        let mut texts = Vec::new();
        let mut fills = Vec::new();
        for (r, row) in t.rows.iter().enumerate() {
            for c in 0..nc {
                if owner[r][c] != (r, c) {
                    continue;
                }
                let cell = row.cells.get(c);
                // A cell's own override (text height, style, colour, alignment,
                // background) wins over its row's style.
                // (DXF and binary cells say it differently; the binary layout
                // keeps text height, style and colour on the content.)
                let laid = cell.map(|cell| cell.binary_layout());
                let own = laid.as_deref().and_then(|cell| cell.style.as_ref());
                let own_content = laid.as_deref().and_then(|cell| cell.contents.first());
                let content_sets = |p: P| own_content.filter(|c| c.sets(p));
                // What the cell's own style, its column's, its row's and the
                // whole table's override, in that order (the column's wins
                // where it crosses a row). A table scaled as a whole states
                // each row's text height this way.
                let column_style = t.columns.get(c).and_then(|column| column.style.as_ref());
                let styled = |p: P| {
                    [own, column_style, row.style.as_ref(), t.base_style.as_ref()]
                        .into_iter()
                        .flatten()
                        .filter(move |s| s.sets(p))
                };
                let fill = match styled(P::BACKGROUND_COLOR).next() {
                    Some(s) => s.fill_enabled.then_some(s.background_color),
                    None => fill_of_kind(row_kind(r)),
                };
                if let Some(color) = fill {
                    let (w, h) = span[r][c];
                    let (x0, x1, y0, y1) = (xs[c], xs[c + w], -ys[r], -ys[r + h]);
                    let mut solid = Solid::new(
                        Vector3::new(x0, y0, 0.0),
                        Vector3::new(x1, y0, 0.0),
                        Vector3::new(x0, y1, 0.0),
                        Vector3::new(x1, y1, 0.0),
                    );
                    by_block(&mut solid.common);
                    solid.common.color = color;
                    fills.push(solid);
                }
                let text = cell
                    .and_then(|cell| cell.contents.first())
                    .map(|ct| ct.value.display().to_string())
                    .unwrap_or_default();
                let has_field = cell
                    .and_then(|cell| cell.contents.first())
                    .is_some_and(|ct| ct.field_handle.is_some());
                if text.is_empty() && !has_field && !extra.contains(&(r, c)) {
                    continue;
                }
                let kind = row_kind(r);
                let (mut height, mut align) = row_style(kind);
                // A cell, column, row or table overriding its style brings its
                // own alignment.
                if let Some(own_align) = styled(P::ALIGNMENT)
                    .map(|s| s.alignment)
                    .find(|a| (1..=9).contains(a))
                {
                    align = own_align;
                }
                if let Some(own_height) = content_sets(P::TEXT_HEIGHT)
                    .map(|c| c.text_height)
                    .filter(drawable)
                    .or_else(|| styled(P::TEXT_HEIGHT).map(|s| s.text_height).find(drawable))
                    .or_else(|| stated_height(kind))
                    .or(style_by_kind[kind].map(|s| s.height).filter(drawable))
                {
                    height = own_height;
                }
                let (w, h) = span[r][c];
                let (x0, x1, y0, y1) = (xs[c], xs[c + w], ys[r], ys[r + h]);
                // The text sits where its alignment puts it inside the margins:
                // the cell's, column's or row's own, else the whole table's, else
                // the table style's.
                let side = |p: P, of: fn(&CellStyle) -> f64, table: f64| {
                    styled(p).map(of).find(fits).unwrap_or(table)
                };
                let of_style = margins_by_kind[kind];
                let left = side(P::MARGIN_LEFT, |s| s.margin_left, across.unwrap_or(of_style[0]));
                let top = side(P::MARGIN_TOP, |s| s.margin_top, down.unwrap_or(of_style[1]));
                let right = side(P::MARGIN_RIGHT, |s| s.margin_right, across.unwrap_or(of_style[2]));
                let bottom = side(P::MARGIN_BOTTOM, |s| s.margin_bottom, down.unwrap_or(of_style[3]));
                let a = (align.clamp(1, 9) - 1) as usize;
                let x = [x0 + left, (x0 + x1) / 2.0, x1 - right][a % 3];
                let y = [-(y0 + top), -(y0 + y1) / 2.0, -(y1 - bottom)][a / 3];
                let mut m = MText::new();
                by_block(&mut m.common);
                m.value = text;
                m.height = height;
                m.rectangle_width = (x1 - x0) - left - right;
                m.insertion_point = Vector3::new(x, y, 0.0);
                m.attachment_point = attachment(align);
                m.drawing_direction = crate::entities::DrawingDirection::ByStyle;
                m.common.color = drawn_by_kind[kind].text_color;
                if let Some(color) = content_sets(P::CONTENT_COLOR)
                    .map(|c| c.color)
                    .or_else(|| styled(P::CONTENT_COLOR).map(|s| s.content_color).next())
                    .or_else(|| stated_color(kind))
                {
                    m.common.color = color;
                }
                let named = content_sets(P::TEXT_STYLE)
                    .and_then(|s| text_style(s.text_style_handle, &s.text_style_name))
                    .or_else(|| {
                        styled(P::TEXT_STYLE)
                            .find_map(|s| text_style(s.text_style_handle, &s.text_style_name))
                    })
                    .or(style_by_kind[kind]);
                if let Some(s) = named.filter(|s| !s.name.is_empty()) {
                    m.style = s.name.clone();
                }
                texts.push(((r, c), m));
            }
        }
        let line = |a: Vector3, b: Vector3, edge: &TableEdge| {
            let mut l = Line::from_points(a, b);
            by_block(&mut l.common);
            if edge.hidden {
                l.common.layer = "Defpoints".into();
            }
            l.common.color = edge.color;
            l.common.linetype.clone_from(&edge.linetype);
            l.common.line_weight = edge.line_weight;
            l
        };
        // BricsCAD draws a border that names no linetype ByLayer. The rows of a
        // style without cell styles cannot name one: theirs is ByBlock.
        let linetype = |h: Option<Handle>, none: &str| {
            h.filter(|h| !h.is_null())
                .and_then(|h| self.line_types.iter().find(|l| l.handle == h))
                .map_or_else(|| none.to_string(), |l| l.name.clone())
        };
        let named_by_kind = ["_TITLE", "_HEADER", "_DATA"]
            .map(|name| style.as_ref().is_some_and(|s| s.cell_style(name).is_some()));
        // In a table older than R2010 BricsCAD writes edges on every cell that it
        // does not draw: it goes by the second copy of the cells, where there is one.
        let second = older
            .then_some(t.common.handle)
            .and_then(|h| crate::objects::roundtrip_content(self, h))
            .and_then(|h| match self.objects.get(&h) {
                Some(ObjectType::TableContent(second)) => Some(&**second),
                _ => None,
            })
            .filter(|s| s.rows.len() == nr && s.columns.len() == nc);
        let (edged, older_record) = second.map_or((t, true), |second| (second, false));
        // How an edge looks: each property from the first that states it of the
        // cells on it (`own`), the column, the row and the whole table, the
        // older record, and else from the table style. `side` counts the edges
        // of a kind of row: top, inside horizontal, bottom, left, inside
        // vertical, right.
        let look = |own: [Option<&CellBorder>; 2], all: [Option<&CellBorder>; 3], kind: usize, side: usize| {
            let from = |p: B| {
                let mut stated = own.into_iter().chain(all).flatten();
                stated.find(|b| b.override_flags.contains(p))
            };
            let of = &drawn_by_kind[kind];
            let of = [
                &of.top_border,
                &of.horizontal_inside_border,
                &of.bottom_border,
                &of.left_border,
                &of.vertical_inside_border,
                &of.right_border,
            ][side];
            let bit = kind * 6 + side;
            let hidden = from(B::INVISIBILITY)
                .map(|b| b.invisible)
                .or_else(|| t.legacy_border_visibility.as_ref().filter(|_| older_record)?.of(bit))
                .unwrap_or(of.is_invisible);
            let linetype = match from(B::LINE_TYPE) {
                Some(b) => linetype(b.line_type_handle, "ByLayer"),
                None if named_by_kind[kind] => linetype(Some(of.line_type), "ByLayer"),
                None => linetype(Some(of.line_type), "ByBlock"),
            };
            if hidden {
                return TableEdge {
                    color: Color::from_index(8),
                    line_weight: LineWeight::from_value(0),
                    linetype,
                    hidden,
                };
            }
            TableEdge {
                color: from(B::COLOR)
                    .map(|b| b.color)
                    .or_else(|| t.legacy_border_colors.as_ref().filter(|_| older_record)?.of(bit))
                    .unwrap_or(of.color),
                line_weight: from(B::LINE_WEIGHT)
                    .map(|b| b.line_weight)
                    .or_else(|| t.legacy_border_line_weights.as_ref().filter(|_| older_record)?.of(bit))
                    .unwrap_or(of.line_weight),
                linetype,
                hidden,
            }
        };
        let cells: Vec<Vec<_>> = edged
            .rows
            .iter()
            .map(|row| row.cells.iter().map(TableCell::binary_layout).collect())
            .collect();
        // The border a cell has of its own on one of its edges: each of merged
        // cells has those of its own place.
        let own = |(r, c): (usize, usize), edge: E| {
            cells.get(r)?.get(c)?.style.as_ref()?.applied_border(edge)
        };
        fn applied(style: Option<&CellStyle>, edge: E) -> Option<&CellBorder> {
            style?.applied_border(edge)
        }
        let base = edged.base_style.as_ref();
        // A table may have columns and no rows, or the other way round.
        let of_column = |c: usize| edged.columns.get(c)?.style.as_ref();
        let of_row = |r: usize| edged.rows.get(r)?.style.as_ref();
        // The row below decides the edge between two rows, and the right cell
        // the one between two columns, unless only the other states it.
        let row_edge = |k: usize, c: usize| {
            let last = k == nr;
            let r = if last { nr.saturating_sub(1) } else { k };
            let kind = row_kind(r);
            let (edge, along, side) = match k {
                _ if last => (E::BOTTOM, E::BOTTOM, 2),
                0 => (E::TOP, E::TOP, 0),
                _ if row_kind(k - 1) == kind => (E::INSIDE_HORIZONTAL, E::INSIDE_HORIZONTAL, 1),
                _ => (E::TOP, E::INSIDE_HORIZONTAL, 0),
            };
            let below = (!last).then(|| own((k, c), E::TOP)).flatten();
            let above = (k > 0).then(|| own((k - 1, c), E::BOTTOM)).flatten();
            let column = applied(of_column(c), along);
            let row = applied(of_row(r), edge);
            look([below, above], [column, row, applied(base, along)], kind, side)
        };
        let column_edge = |r: usize, k: usize| {
            let last = k == nc;
            let c = if last { nc.saturating_sub(1) } else { k };
            let (edge, along, side) = match k {
                _ if last => (E::RIGHT, E::RIGHT, 5),
                0 => (E::LEFT, E::LEFT, 3),
                _ => (E::LEFT, E::INSIDE_VERTICAL, 4),
            };
            let after = (!last).then(|| own((r, k), E::LEFT)).flatten();
            let before = (k > 0).then(|| own((r, k - 1), E::RIGHT)).flatten();
            let column = applied(of_column(c), edge);
            let row = applied(of_row(r), along);
            look([after, before], [column, row, applied(base, along)], row_kind(r), side)
        };
        // Grid lines, skipping the inside of merged regions: each row
        // boundary top to bottom as runs left to right, then each column
        // boundary left to right as runs top to bottom. A run ends where the
        // look changes.
        let mut lines = Vec::new();
        for k in 0..=nr {
            let open = |c: usize| k == 0 || k == nr || owner[k - 1][c] != owner[k][c];
            let mut c = 0;
            while c < nc {
                if !open(c) {
                    c += 1;
                    continue;
                }
                let (start, edge) = (c, row_edge(k, c));
                while c < nc && open(c) && (c == start || row_edge(k, c) == edge) {
                    c += 1;
                }
                lines.push(line(
                    Vector3::new(xs[start], -ys[k], 0.0),
                    Vector3::new(xs[c], -ys[k], 0.0),
                    &edge,
                ));
            }
        }
        for k in 0..=nc {
            let open = |r: usize| k == 0 || k == nc || owner[r][k - 1] != owner[r][k];
            // The left edge of a cell merged down ends at its bottom.
            let ends = |r: usize| {
                let above = owner[r - 1].get(k);
                above.is_some_and(|cell| span[cell.0][cell.1].1 > 1 && Some(cell) != owner[r].get(k))
            };
            let mut r = 0;
            while r < nr {
                if !open(r) {
                    r += 1;
                    continue;
                }
                let (start, edge) = (r, column_edge(r, k));
                while r < nr
                    && open(r)
                    && (r == start || (!ends(r) && column_edge(r, k) == edge))
                {
                    r += 1;
                }
                lines.push(line(
                    Vector3::new(xs[k], -ys[start], 0.0),
                    Vector3::new(xs[k], -ys[r], 0.0),
                    &edge,
                ));
            }
        }
        let mut point = Line::from_points(Vector3::ZERO, Vector3::ZERO);
        point.common.layer = "Defpoints".into();
        point.common.color = Color::from_index(8);
        point.common.invisible = true;
        point.common.transparency = Transparency::ByBlock;
        point.common.line_weight = LineWeight::from_value(0);
        lines.push(point);
        (texts, lines, fills)
    }

    pub fn build_table_block(
        &mut self,
        table: Handle,
        fields: Vec<(usize, usize, String, Vec<NewField>)>,
    ) -> Option<Vec<Option<Handle>>> {
        let cells: Vec<(usize, usize)> = fields.iter().map(|f| (f.0, f.1)).collect();
        let texts = self.redraw_table_block(table, &cells, true)?;
        let mut out = Vec::new();
        for (r, c, template, children) in fields {
            let container = texts
                .get(&(r, c))
                .and_then(|h| self.set_text_field(*h, &template, children));
            let display = texts
                .get(&(r, c))
                .and_then(|h| match self.get_entity(*h) {
                    Some(EntityType::MText(text)) => Some(text.value.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            if let (Some(container), Some(EntityType::Table(t))) =
                (container, self.get_entity_mut(table))
            {
                if let Some(cell) = t.rows.get_mut(r).and_then(|row| row.cells.get_mut(c)) {
                    if cell.contents.is_empty() {
                        cell.contents
                            .push(crate::entities::table::CellContent::new());
                    }
                    let content = &mut cell.contents[0];
                    content.content_type = crate::entities::table::TableCellContentType::Field;
                    content.value = CellValue::text(&display);
                    content.block_handle = None;
                    content.field_handle = Some(container);
                }
                t.field_handles.push(container);
            }
            out.push(container);
        }
        Some(out)
    }

    pub fn refresh_table_block(&mut self, table: Handle) -> bool {
        self.redraw_table_block(table, &[], false).is_some()
    }

    fn redraw_table_block(
        &mut self,
        table: Handle,
        extra: &[(usize, usize)],
        always: bool,
    ) -> Option<std::collections::HashMap<(usize, usize), Handle>> {
        let Some(EntityType::Table(t)) = self.get_entity(table) else {
            return None;
        };
        let t = (**t).clone();
        let (texts, lines, fills) = along_table_direction(&t, self.table_block_plan(&t, extra));
        let record = t
            .block_record_handle
            .and_then(|h| self.block_records.iter().find(|r| r.handle == h))
            .or_else(|| {
                self.block_records
                    .get(&t.block_name)
                    .filter(|_| !t.block_name.is_empty())
            })
            .map(|r| (r.handle, r.name.clone(), r.entity_handles.clone()));
        // A table that let go of its block (found by name) keeps drawing from
        // its own data, which shows more than the block plan does (borders,
        // block cells, row and table backgrounds); only the block is brought
        // up to date for readers that draw it.

        // What the block shows now, against what it should show.
        let key = |e: &EntityType| -> Option<String> {
            let r = |v: f64| format!("{:.9}", v + 0.0);
            match e {
                EntityType::MText(m) => Some(format!(
                    "T {} {} {} {} {} {} {:?} {:?} {:?} {:?}",
                    r(m.insertion_point.x),
                    r(m.insertion_point.y),
                    r(m.rotation),
                    r(m.height),
                    r(m.rectangle_width),
                    m.attachment_point as i32,
                    m.common.color,
                    m.common.layer,
                    m.style,
                    if m.common.xdictionary_handle.is_some() {
                        ""
                    } else {
                        m.value.as_str()
                    }
                )),
                EntityType::Line(l) => Some(format!(
                    "L {} {} {} {} {:?} {:?} {:?} {:?}",
                    r(l.start.x),
                    r(l.start.y),
                    r(l.end.x),
                    r(l.end.y),
                    l.common.color,
                    l.common.line_weight,
                    Some(l.common.linetype.to_ascii_lowercase())
                        .filter(|name| !name.is_empty())
                        .unwrap_or_else(|| "bylayer".into()),
                    l.common.layer
                )),
                EntityType::Solid(f) => Some(format!(
                    "S {} {} {} {} {:?} {:?}",
                    r(f.first_corner.x),
                    r(f.first_corner.y),
                    r(f.fourth_corner.x),
                    r(f.fourth_corner.y),
                    f.common.color,
                    f.common.layer
                )),
                _ => None,
            }
        };
        let field_cells: Vec<(usize, usize)> = t
            .rows
            .iter()
            .enumerate()
            .flat_map(|(r, row)| {
                row.cells
                    .iter()
                    .enumerate()
                    .filter(|(_, cell)| {
                        cell.contents
                            .first()
                            .is_some_and(|ct| ct.field_handle.is_some())
                    })
                    .map(move |(c, _)| (r, c))
            })
            .collect();
        if let (false, Some((_, _, old))) = (always, record.as_ref()) {
            let mut now: Vec<String> = old
                .iter()
                .filter_map(|h| self.get_entity(*h))
                .filter_map(key)
                .collect();
            let mut want: Vec<String> = texts
                .iter()
                .map(|(cell, m)| {
                    let mut m = m.clone();
                    if field_cells.contains(cell) {
                        m.common.xdictionary_handle = Some(Handle::NULL);
                    }
                    key(&EntityType::MText(Box::new(m))).unwrap_or_default()
                })
                .chain(
                    lines
                        .iter()
                        .filter_map(|l| key(&EntityType::Line(l.clone()))),
                )
                .chain(
                    fills
                        .iter()
                        .filter_map(|f| key(&EntityType::Solid(Box::new(f.clone())))),
                )
                .collect();
            now.sort();
            want.sort();
            if now == want {
                return None;
            }
        }

        // Field cells keep their text's dictionary (the field) and value.
        let mut carried: std::collections::HashMap<(usize, usize), (Handle, String)> =
            std::collections::HashMap::new();
        for (cell, container) in t.rows.iter().enumerate().flat_map(|(r, row)| {
            row.cells.iter().enumerate().filter_map(move |(c, cell)| {
                cell.contents
                    .first()
                    .and_then(|ct| ct.field_handle)
                    .map(|h| ((r, c), h))
            })
        }) {
            let owner_of = |h: Handle| match self.objects.get(&h) {
                Some(ObjectType::Field(f)) => Some(f.owner),
                Some(ObjectType::Dictionary(d)) => Some(d.owner),
                _ => None,
            };
            // container › TEXT dictionary › extension dictionary › MTEXT
            let xdict = owner_of(container).and_then(owner_of);
            let host = xdict.and_then(owner_of);
            if let (Some(xdict), Some(EntityType::MText(m))) =
                (xdict, host.and_then(|h| self.get_entity(h)))
            {
                carried.insert(cell, (xdict, m.value.clone()));
            }
        }

        // Detach the kept dictionaries so removing the old texts does not take
        // the cell fields with them; they are reattached to the new texts below.
        #[expect(clippy::iter_over_hash_type, reason = "each value is changed on its own")]
        for (xdict, _) in carried.values() {
            if let Some(ObjectType::Dictionary(d)) = self.objects.get_mut(xdict) {
                d.owner = Handle::NULL;
            }
        }

        let owner = match record {
            Some((handle, _, old)) => {
                for h in &old {
                    self.remove_entity(*h);
                }
                if let Some(r) = self.block_records.iter_mut().find(|r| r.handle == handle) {
                    r.entity_handles.clear();
                }
                handle
            }
            None => {
                let mut index = 1;
                while self.block_records.get(&format!("*T{index}")).is_some() {
                    index += 1;
                }
                let mut record = crate::tables::BlockRecord::new(format!("*T{index}"));
                record.handle = self.allocate_handle();
                record.block_entity_handle = self.allocate_handle();
                record.block_end_handle = self.allocate_handle();
                record.flags.anonymous = true;
                let handle = record.handle;
                let name = record.name.clone();
                self.block_records.add(record).ok()?;
                if let Some(EntityType::Table(t)) = self.get_entity_mut(table) {
                    t.block_name = name;
                    t.block_record_handle = Some(handle);
                }
                handle
            }
        };
        if !self.layers.contains("Defpoints") {
            let mut layer = crate::tables::Layer::new("Defpoints");
            layer.handle = self.allocate_handle();
            layer.is_plottable = false;
            self.layers.add_or_replace(layer);
        }
        let mut handles = std::collections::HashMap::new();
        // Cell backgrounds first, under the texts and the grid.
        for mut f in fills {
            f.common.owner_handle = owner;
            self.push_entity(EntityType::Solid(Box::new(f)));
        }
        for (cell, mut m) in texts {
            m.common.owner_handle = owner;
            if let Some((xdict, value)) = carried.get(&cell) {
                m.common.xdictionary_handle = Some(*xdict);
                m.value = value.clone();
            }
            if let Ok(h) = self.add_entity(EntityType::MText(Box::new(m))) {
                if let Some((xdict, _)) = carried.get(&cell) {
                    if let Some(ObjectType::Dictionary(d)) = self.objects.get_mut(xdict) {
                        d.owner = h;
                    }
                }
                handles.insert(cell, h);
            }
        }
        for mut l in lines {
            l.common.owner_handle = owner;
            self.push_entity(EntityType::Line(l));
        }
        Some(handles)
    }

    /// Puts a field into a table cell: a `_text` field owned by the table
    /// (its children owned by it) becomes the cell's only content, with the
    /// format the cell's content had, listed among the table's fields. Returns the container field, or `None`
    /// when the table or the cell does not exist.
    pub fn set_table_cell_field(
        &mut self,
        table: Handle,
        row: usize,
        column: usize,
        template: &str,
        children: Vec<NewField>,
    ) -> Option<Handle> {
        use crate::entities::table::{CellContent, TableCellContentType};
        match self.get_entity(table)? {
            EntityType::Table(t) if t.cell(row, column).is_some() => {}
            _ => return None,
        }
        let display = template_display(template, &children, false)?;
        self.remove_table_cell_field(table, row, column);
        for (dxf, cpp) in [("FIELD", "AcDbField"), ("FIELDLIST", "AcDbFieldList")] {
            if !self.classes.contains(dxf) {
                let mut class = crate::classes::DxfClass::new(dxf, cpp);
                class.proxy_flags = crate::classes::ProxyFlags(1152);
                self.classes.add_or_update(class);
            }
        }
        let container = self.allocate_handle();
        let child_handles: Vec<Handle> = children.iter().map(|_| self.allocate_handle()).collect();
        let mut empty = CellValue::new();
        empty.flags = 3;
        let container_field = Field {
            handle: container,
            owner: table,
            evaluator_id: "_text".into(),
            code: template.into(),
            child_fields: child_handles.clone(),
            evaluation_option: 63,
            state: 9,
            evaluation_status: 2,
            value: empty,
            ..Field::default()
        };
        let mut all = vec![container_field];
        for (child, handle) in children.into_iter().zip(&child_handles) {
            self.push_field_tree(child, *handle, container, &mut all);
        }
        self.register_fields(all);
        let Some(EntityType::Table(t)) = self.get_entity_mut(table) else {
            return None;
        };
        let cell = t.cell_mut(row, column)?;
        let mut content = CellContent::text(&display);
        content.content_type = TableCellContentType::Field;
        content.field_handle = Some(container);
        if let Some(old) = cell.contents.first() {
            content = CellContent {
                content_type: content.content_type,
                value: content.value,
                field_handle: content.field_handle,
                block_handle: None,
                attributes: Vec::new(),
                geometry: None,
                ..old.clone()
            };
        }
        cell.contents = vec![content];
        cell.cell_type = CellType::Text;
        if !t.field_handles.contains(&container) {
            t.field_handles.push(container);
        }
        Some(container)
    }

    /// Takes a table cell's field away (the field objects too); the cell
    /// keeps the text it showed. Returns whether there was one.
    pub fn remove_table_cell_field(&mut self, table: Handle, row: usize, column: usize) -> bool {
        let Some(EntityType::Table(t)) = self.get_entity_mut(table) else {
            return false;
        };
        let Some(cell) = t.cell_mut(row, column) else {
            return false;
        };
        // The cell keeps the text the field showed, as a value of its own:
        // a field content with no field would be written without its text.
        let fields: Vec<Handle> = cell
            .contents
            .iter_mut()
            .filter_map(|content| {
                let field = content.field_handle.take()?;
                if content.content_type == crate::entities::TableCellContentType::Field {
                    content.content_type = crate::entities::TableCellContentType::Value;
                }
                Some(field)
            })
            .collect();
        if fields.is_empty() {
            return false;
        }
        t.field_handles.retain(|handle| !fields.contains(handle));
        let doomed = self.with_child_fields(&fields);
        self.remove_fields(&doomed);
        true
    }

    /// A number as a field picture shows it (`%lu2%pr3%ps[$,]`, `%au1%pr2`
    /// — an angle in radians); table cells format their values this way.
    pub fn format_with_picture(&self, value: f64, picture: &str) -> String {
        format_number(self, value, picture)
    }

    /// A point as a field picture shows it (`%lu2%pt7%ps[,]`).
    pub fn format_point_with_picture(&self, point: [f64; 3], picture: &str) -> String {
        format_point(self, point, picture)
    }

    /// The fields a table lists that no cell shows any more (typed text
    /// replaced a field, a row or column went away), with their child
    /// fields. Their cells were rewritten, so nothing reaches them.
    pub fn orphan_table_fields(&self, table: Handle) -> Vec<Handle> {
        let Some(EntityType::Table(t)) = self.get_entity(table) else {
            return Vec::new();
        };
        let shown: std::collections::HashSet<Handle> = t
            .rows
            .iter()
            .flat_map(|row| row.cells.iter())
            .flat_map(|cell| cell.contents.iter())
            .filter_map(|content| content.field_handle)
            .collect();
        let orphans: Vec<Handle> = t
            .field_handles
            .iter()
            .copied()
            .filter(|handle| !shown.contains(handle))
            .collect();
        self.with_child_fields(&orphans)
    }

    /// Takes away the fields a table lists but no cell shows (see
    /// [`Self::orphan_table_fields`]). Returns the removed field objects.
    pub fn prune_table_fields(&mut self, table: Handle) -> Vec<Handle> {
        let doomed = self.orphan_table_fields(table);
        if doomed.is_empty() {
            return doomed;
        }
        if let Some(EntityType::Table(t)) = self.get_entity_mut(table) {
            t.field_handles.retain(|handle| !doomed.contains(handle));
        }
        self.remove_fields(&doomed);
        doomed
    }

    fn with_child_fields(&self, fields: &[Handle]) -> Vec<Handle> {
        let mut all = fields.to_vec();
        for field in fields {
            if let Some(ObjectType::Field(f)) = self.objects.get(field) {
                all.extend(f.child_fields.iter().copied());
            }
        }
        all
    }

    /// Drops field objects and their field-list entries.
    pub fn remove_fields(&mut self, doomed: &[Handle]) {
        for handle in doomed {
            self.objects.remove(handle);
            self.fields.remove(handle);
        }
        #[expect(clippy::iter_over_hash_type, reason = "each value is changed on its own")]
        for object in self.objects.values_mut() {
            if let ObjectType::FieldList(list) = object {
                list.fields.retain(|handle| !doomed.contains(handle));
            }
        }
    }

    /// `field` and, for a formula written with its operand fields inline,
    /// the operands as child FIELDs the formula refers to as
    /// `%<\_FldIdx n>%`, the way a drawing stores them.
    fn push_field_tree(
        &mut self,
        field: NewField,
        handle: Handle,
        owner: Handle,
        all: &mut Vec<Field>,
    ) {
        let (field, operands) = split_operands(field);
        let handles: Vec<Handle> = operands.iter().map(|_| self.allocate_handle()).collect();
        let mut stored = child_field(field, handle, owner);
        stored.child_fields = handles.clone();
        all.push(stored);
        for (operand, operand_handle) in operands.into_iter().zip(handles) {
            self.push_field_tree(operand, operand_handle, handle, all);
        }
    }

    /// Install newly allocated fields in the object store and the runtime
    /// field index, and register them in the drawing's FIELDLIST.
    pub fn register_fields(&mut self, all: Vec<Field>) {
        let list = self.field_list_handle();
        if let Some(ObjectType::FieldList(l)) = self.objects.get_mut(&list) {
            l.fields.extend(all.iter().map(|f| f.handle));
        }
        for f in all {
            self.fields.insert(
                f.handle,
                FieldDef {
                    handle: f.handle,
                    owner: f.owner,
                    evaluator: f.evaluator_id.clone(),
                    code: f.code.clone(),
                    objects: f.referenced_objects.clone(),
                },
            );
            self.objects.insert(f.handle, ObjectType::Field(Box::new(f)));
        }
    }

    pub fn remove_text_field(&mut self, host: Handle) -> bool {
        let Some(Some(xdict)) = self.text_host(host, |common, _, _| common.xdictionary_handle)
        else {
            return false;
        };
        let Some(ObjectType::Dictionary(x)) = self.objects.get(&xdict) else {
            return false;
        };
        let Some(field_dict) = x.get("ACAD_FIELD") else {
            return false;
        };
        let doomed: Vec<Handle> = self
            .objects
            .keys()
            .copied()
            .filter(|h| self.object_or_field_reaches(*h, field_dict))
            .collect();
        for h in &doomed {
            self.objects.remove(h);
            self.fields.remove(h);
        }
        #[expect(clippy::iter_over_hash_type, reason = "each value is changed on its own")]
        for obj in self.objects.values_mut() {
            if let ObjectType::FieldList(l) = obj {
                l.fields.retain(|h| !doomed.contains(h));
            }
        }
        let now_empty = match self.objects.get_mut(&xdict) {
            Some(ObjectType::Dictionary(x)) => {
                x.entries
                    .retain(|(k, _)| !k.eq_ignore_ascii_case("ACAD_FIELD"));
                x.entries.is_empty()
            }
            _ => false,
        };
        if now_empty {
            self.objects.remove(&xdict);
            self.text_host(host, |common, _, _| common.xdictionary_handle = None);
        }
        true
    }

    pub fn attach_attribute_fields(
        &mut self,
        insert: Handle,
        ctx: &dyn FieldContext,
    ) -> Vec<Handle> {
        self.attach_attribute_fields_mapped(insert, ctx, &|code: &str| code.to_string())
    }

    pub fn attach_attribute_fields_mapped(
        &mut self,
        insert: Handle,
        ctx: &dyn FieldContext,
        map: &dyn Fn(&str) -> String,
    ) -> Vec<Handle> {
        // ATTRIBs need handles to host fields.
        let unset = match self.get_entity(insert) {
            Some(EntityType::Insert(i)) => i
                .attributes
                .iter()
                .filter(|a| a.common.handle.is_null())
                .count(),
            _ => return Vec::new(),
        };
        let fresh: Vec<Handle> = (0..unset).map(|_| self.allocate_handle()).collect();
        if let Some(EntityType::Insert(i)) = self.get_entity_mut(insert) {
            let owner = i.common.handle;
            let mut fresh = fresh.into_iter();
            for a in i
                .attributes
                .iter_mut()
                .filter(|a| a.common.handle.is_null())
            {
                a.common.handle = fresh.next().unwrap_or_default();
                a.common.owner_handle = owner;
            }
        }
        let Some(EntityType::Insert(ins)) = self.get_entity(insert) else {
            return Vec::new();
        };
        let mut plans = Vec::new();
        for attrib in &ins.attributes {
            let Some(def) = self
                .entities_in_block(&ins.block_name)
                .find_map(|e| match e {
                    EntityType::AttributeDefinition(d)
                        if d.tag.eq_ignore_ascii_case(&attrib.tag) =>
                    {
                        Some(d.common.handle)
                    }
                    _ => None,
                })
            else {
                continue;
            };
            let Some(container) = container_for_host(self, def) else {
                continue;
            };
            let children = child_fields(self, container.handle)
                .iter()
                .map(|k| {
                    // A formula comes with its operands written inline, so
                    // the copy stores them as fields of its own.
                    let (code, mut objects) = inline_code(self, k.handle)
                        .unwrap_or_else(|| (k.code.clone(), k.objects.clone()));
                    let code = if code.contains("?BlockRefId") {
                        let at = format!("%<\\_ObjIdx {}>%", objects.len());
                        objects.push(insert);
                        code.replace("?BlockRefId", &at)
                    } else {
                        code
                    };
                    let code = map(&code);
                    let stored = match self.objects.get(&k.handle) {
                        Some(ObjectType::Field(f)) => Some(f),
                        _ => None,
                    };
                    let cached = stored
                        .map(|f| f.value.display().to_string())
                        .unwrap_or_default();
                    let shown =
                        evaluate_code(self, &code, &objects, Some(attrib.common.handle), ctx)
                            .unwrap_or(cached);
                    let mut child = NewField::new(code, shown);
                    child.objects = objects;
                    if let Some(f) = stored {
                        child.evaluation_option = f.evaluation_option;
                    }
                    child
                })
                .collect::<Vec<_>>();
            plans.push((attrib.common.handle, container.code.clone(), children));
        }
        plans
            .into_iter()
            .filter_map(|(attrib, template, children)| {
                self.set_text_field(attrib, &template, children)
                    .map(|_| attrib)
            })
            .collect()
    }

    pub fn stamp_plot_fields(&mut self, ctx: &dyn FieldContext) -> Vec<Handle> {
        let plot = Plotting(ctx);
        self.restamp_fields(&plot, ctx, &|_, f| f.evaluation_option & 4 != 0, None)
            .0
    }

    pub fn update_fields(
        &mut self,
        ctx: &dyn FieldContext,
        event: i32,
        hosts: Option<&[Handle]>,
    ) -> (Vec<Handle>, usize) {
        self.restamp_fields(ctx, ctx, &|_, f| f.evaluation_option & event != 0, hosts)
    }

    /// Re-evaluate the FIELD objects referenced directly by a table's cells
    /// on an explicit UPDATEFIELD, including their child fields.
    pub fn update_table_cell_fields(
        &mut self,
        ctx: &dyn FieldContext,
        host: Handle,
    ) -> (bool, usize) {
        let Some(EntityType::Table(table)) = self.get_entity(host) else {
            return (false, 0);
        };
        let mut pending: Vec<_> = table
            .rows
            .iter()
            .flat_map(|row| &row.cells)
            .flat_map(|cell| &cell.contents)
            .filter_map(|item| item.field_handle)
            .collect();
        let mut seen = std::collections::HashSet::new();
        let mut values = Vec::new();
        let mut found = 0;
        while let Some(handle) = pending.pop() {
            if !seen.insert(handle) {
                continue;
            }
            let (Some(field), Some(ObjectType::Field(stored))) =
                (self.fields.get(&handle), self.objects.get(&handle))
            else {
                continue;
            };
            pending.extend(stored.child_fields.iter().copied());
            if field.evaluator != "_text" {
                found += 1;
            }
            let fresh = if field.evaluator == "AcExpr" {
                eval_acexpr_value(self, field, ctx, host)
            } else {
                eval_field(self, field, ctx, host).map(|shown| (shown, None))
            };
            let Some((shown, number)) = fresh else {
                continue;
            };
            if field.evaluator.starts_with("AcSm") && shown == "####" {
                continue;
            }
            let old = &stored.value;
            let number = number.or_else(|| {
                matches!(old.value_type, CellValueType::Long | CellValueType::Double)
                    .then(|| shown.parse::<f64>().ok())
                    .flatten()
            });
            let value = match number {
                Some(number) => {
                    let mut value =
                        if matches!(old.value_type, CellValueType::Long | CellValueType::Double) {
                            old.clone()
                        } else {
                            CellValue::number(number)
                        };
                    if value.value_type == CellValueType::Long
                        && (number.fract() != 0.0
                            || number < i32::MIN as f64
                            || number > i32::MAX as f64)
                    {
                        value.value_type = CellValueType::Double;
                        value.raw_type_code = CellValueType::Double as i32;
                    }
                    value.numeric_value = number;
                    value.text = shown.clone();
                    value.formatted_value = shown.clone();
                    value
                }
                None => plot_value(field, &shown, ctx.now_julian()),
            };
            if value != *old || shown != stored.value_string {
                values.push((handle, value, shown));
            }
        }
        let changed = !values.is_empty();
        for (handle, value, shown) in values {
            if let Some(ObjectType::Field(field)) = self.objects.get_mut(&handle) {
                field.value_string_length = shown.encode_utf16().count() as i32;
                field.value_string = shown;
                field.evaluation_status = 2;
                field.value = value;
            }
        }
        (changed, found)
    }

    pub fn refresh_table_formulas(&mut self, ctx: &dyn FieldContext, table: Handle) -> Vec<Handle> {
        let hosts = match self.get_entity(table) {
            Some(EntityType::Table(t)) => t
                .block_record_handle
                .and_then(|h| self.block_records.iter().find(|r| r.handle == h))
                .map(|r| r.entity_handles.clone()),
            _ => None,
        };
        match hosts {
            Some(hosts) => {
                self.restamp_fields(ctx, ctx, &|kid, _| kid.evaluator == "AcExpr", Some(&hosts))
                    .0
            }
            None => Vec::new(),
        }
    }

    pub fn refresh_sheet_set_fields(&mut self, ctx: &dyn FieldContext) -> Vec<Handle> {
        self.restamp_fields(ctx, ctx, &|kid, _| kid.evaluator.starts_with("AcSm"), None)
            .0
    }

    fn restamp_fields(
        &mut self,
        eval_ctx: &dyn FieldContext,
        ctx: &dyn FieldContext,
        pick: &dyn Fn(&FieldDef, &Field) -> bool,
        only: Option<&[Handle]>,
    ) -> (Vec<Handle>, usize) {
        let mut found = 0;
        let plot = eval_ctx;
        let mut values: Vec<(Handle, CellValue)> = Vec::new();
        let mut hosts: Vec<(Handle, Handle, String)> = Vec::new();
        for container in self.fields.values().filter(|f| f.evaluator == "_text") {
            let Some(host) = host_of(self, container) else {
                continue;
            };
            if only.is_some_and(|only| !only.contains(&host)) {
                continue;
            }
            let kids = child_fields(self, container.handle);
            found += kids.len();
            let mut shown = Vec::new();
            let mut changed = false;
            for kid in kids {
                let Some(ObjectType::Field(stored)) = self.objects.get(&kid.handle) else {
                    shown.push(String::new());
                    continue;
                };
                let cached = match stored.value.display() {
                    "" => stored.value_string.clone(),
                    shown => shown.to_string(),
                };
                let fresh = pick(kid, stored)
                    .then(|| eval_field(self, kid, plot, host))
                    .flatten();
                // A sheet set field with no set open to answer it keeps the
                // value it was saved with rather than `####`.
                let unanswered = |text: &str| kid.evaluator.starts_with("AcSm") && text == "####";
                match fresh {
                    Some(text) if text != cached && !unanswered(&text) => {
                        changed = true;
                        values.push((kid.handle, plot_value(kid, &text, ctx.now_julian())));
                        shown.push(text);
                    }
                    _ => shown.push(cached),
                }
            }
            let mtext = matches!(
                self.get_entity(host),
                Some(EntityType::MText(_) | EntityType::MultiLeader(_))
            );
            if let Some(text) = changed
                .then(|| fill_template(&container.code, &shown, mtext))
                .flatten()
            {
                hosts.push((host, container.handle, text));
            }
        }
        for (h, value) in values {
            if let Some(ObjectType::Field(f)) = self.objects.get_mut(&h) {
                f.value_string = value.display().to_string();
                f.value_string_length = f.value_string.encode_utf16().count() as i32;
                f.evaluation_status = 2;
                f.value = value;
            }
        }
        let mut changed = Vec::new();
        for (host, container, text) in hosts {
            if let Some(ObjectType::Field(c)) = self.objects.get_mut(&container) {
                for cv in &mut c.child_values {
                    if cv.key == "ACFD_FIELDTEXT_CHECKSUM" {
                        cv.value.numeric_value = field_text_checksum(&text);
                    }
                }
            }
            let replaced = self.text_host(host, |_, t, _| std::mem::replace(t, text.clone()));
            if replaced.is_some_and(|old| old != text) {
                changed.push(host);
            }
        }
        (changed, found)
    }

    fn object_or_field_reaches(&self, start: Handle, target: Handle) -> bool {
        let mut cur = start;
        for _ in 0..16 {
            if cur == target {
                return true;
            }
            let next = match self.objects.get(&cur) {
                Some(ObjectType::Field(f)) => Some(f.owner),
                _ => self.object_owner(cur),
            };
            match next {
                Some(n) if n != cur && !n.is_null() => cur = n,
                _ => return false,
            }
        }
        false
    }

    fn field_list_handle(&mut self) -> Handle {
        let nod = self.header.named_objects_dict_handle;
        let in_nod = match self.objects.get(&nod) {
            Some(ObjectType::Dictionary(d)) => d.get("ACAD_FIELDLIST"),
            _ => None,
        };
        if let Some(h) =
            in_nod.filter(|h| matches!(self.objects.get(h), Some(ObjectType::FieldList(_))))
        {
            return h;
        }
        if let Some(h) = self
            .objects
            .iter()
            .find_map(|(h, o)| matches!(o, ObjectType::FieldList(_)).then_some(*h))
        {
            return h;
        }
        let h = self.allocate_handle();
        self.objects.insert(
            h,
            ObjectType::FieldList(FieldList {
                handle: h,
                owner: nod,
                ..FieldList::default()
            }),
        );
        if let Some(ObjectType::Dictionary(d)) = self.objects.get_mut(&nod) {
            d.add_entry("ACAD_FIELDLIST", h);
        }
        h
    }

    fn text_host<R>(
        &mut self,
        host: Handle,
        f: impl FnOnce(&mut EntityCommon, &mut String, TextHostKind) -> R,
    ) -> Option<R> {
        if self.get_entity(host).is_some() {
            return match self.get_entity_mut(host)? {
                EntityType::MText(e) => Some(f(&mut e.common, &mut e.value, TextHostKind::MText)),
                EntityType::Text(e) => Some(f(&mut e.common, &mut e.value, TextHostKind::Text)),
                EntityType::AttributeDefinition(e) => Some(f(
                    &mut e.common,
                    &mut e.default_value,
                    TextHostKind::AttributeDefinition,
                )),
                EntityType::AttributeEntity(e) => {
                    Some(f(&mut e.common, &mut e.value, TextHostKind::Attribute))
                }
                EntityType::MultiLeader(e)
                    if e.content_type == LeaderContentType::MText
                        && e.context.has_text_contents =>
                {
                    Some(f(
                        &mut e.common,
                        &mut e.context.text_string,
                        TextHostKind::MText,
                    ))
                }
                _ => None,
            };
        }
        let insert = self.entities().find_map(|e| match e {
            EntityType::Insert(i) if i.attributes.iter().any(|a| a.common.handle == host) => {
                Some(i.common.handle)
            }
            _ => None,
        })?;
        let EntityType::Insert(i) = self.get_entity_mut(insert)? else {
            return None;
        };
        let a = i.attributes.iter_mut().find(|a| a.common.handle == host)?;
        Some(f(&mut a.common, &mut a.value, TextHostKind::Attribute))
    }
}

/// A formula's operand fields written inline (`%<\AcObjProp …>%`), taken out
/// as fields of their own: the formula refers to the n-th as
/// `%<\_FldIdx n>%`, and each keeps the objects its `%<\_ObjIdx k>%` name.
#[expect(
    clippy::string_slice,
    reason = "offsets come from `find` and `field_marker_len` on the same string"
)]
fn split_operands(mut field: NewField) -> (NewField, Vec<NewField>) {
    if field.evaluator != "AcExpr" {
        return (field, Vec::new());
    }
    let mut code = String::new();
    let mut operands = Vec::new();
    let mut rest = field.code.as_str();
    while let Some(at) = rest.find("%<") {
        // `%<\_ObjIdx k>%` and the like are references, not fields.
        let operand = field_marker_len(&rest[at..])
            .map(|len| (len, rest[at + 2..at + len - 2].trim()))
            .filter(|(_, inner)| inner.starts_with('\\') && !inner.starts_with("\\_"));
        let Some((len, inner)) = operand else {
            code.push_str(&rest[..at + 2]);
            rest = &rest[at + 2..];
            continue;
        };
        code.push_str(&rest[..at]);
        write!(code, "%<\\_FldIdx {}>%", operands.len()).unwrap();
        let mut objects = Vec::new();
        let mut operand = NewField::new(renumber_objects(inner, &field.objects, &mut objects), "");
        operand.objects = objects;
        operands.push(operand);
        rest = &rest[at + len..];
    }
    if operands.is_empty() {
        return (field, operands);
    }
    code.push_str(rest);
    let mut objects = Vec::new();
    field.code = renumber_objects(&code, &field.objects, &mut objects);
    field.objects = objects;
    (field, operands)
}

/// `code` with each `%<\_ObjIdx j>%`, an index into `from`, renumbered to
/// that object's place in `into`, where it is added if it is not yet.
#[expect(
    clippy::string_slice,
    reason = "offsets come from `find` on the same string plus ASCII delimiter lengths"
)]
fn renumber_objects(code: &str, from: &[Handle], into: &mut Vec<Handle>) -> String {
    const KEY: &str = "%<\\_ObjIdx ";
    let mut out = String::new();
    let mut rest = code;
    while let Some(at) = rest.find(KEY) {
        let after = &rest[at + KEY.len()..];
        let Some(end) = after.find(">%") else {
            break;
        };
        out.push_str(&rest[..at]);
        match after[..end]
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|j| from.get(j))
        {
            Some(object) => {
                let k = into.iter().position(|h| h == object).unwrap_or_else(|| {
                    into.push(*object);
                    into.len() - 1
                });
                write!(out, "{KEY}{k}>%").unwrap();
            }
            None => out.push_str(&rest[at..at + KEY.len() + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    out
}

/// A field's code with its child fields written inline, as the Field dialog
/// shows a formula: each `%<\_FldIdx n>%` becomes `%<code>%` of the n-th
/// child, and every `%<\_ObjIdx k>%` indexes the one object list returned
/// with it. The inverse of how `set_text_field` stores a formula.
pub fn inline_code(doc: &CadDocument, field: Handle) -> Option<(String, Vec<Handle>)> {
    inline_code_at(doc, doc.fields.get(&field)?, 0)
}

#[expect(
    clippy::string_slice,
    reason = "offsets come from `find` on the same string plus ASCII delimiter lengths"
)]
fn inline_code_at(doc: &CadDocument, field: &FieldDef, depth: u8) -> Option<(String, Vec<Handle>)> {
    // A damaged drawing can link child fields in a loop.
    if depth >= 16 {
        return None;
    }
    const KEY: &str = "%<\\_FldIdx ";
    let kids = child_fields(doc, field.handle);
    let mut objects = field.objects.clone();
    let mut out = String::new();
    let mut rest = field.code.as_str();
    while let Some(at) = rest.find(KEY) {
        let after = &rest[at + KEY.len()..];
        let Some(end) = after.find(">%") else {
            break;
        };
        out.push_str(&rest[..at]);
        match after[..end]
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|n| kids.get(n))
        {
            Some(kid) => {
                let (code, kid_objects) = inline_code_at(doc, kid, depth + 1)?;
                let code = renumber_objects(&code, &kid_objects, &mut objects);
                write!(out, "%<{code}>%").unwrap();
            }
            None => out.push_str(&rest[at..at + KEY.len() + end + 2]),
        }
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Some((out, objects))
}

fn child_field(child: NewField, handle: Handle, owner: Handle) -> Field {
    let mut child_values = Vec::new();
    if child.evaluator.starts_with("AcVar") {
        if let Some(name) = code_word(&child.code, 1) {
            // A hyperlink (`\href`) names no variable.
            let name = if name.starts_with('\\') { "" } else { name };
            let mut v = CellValue::text(name);
            v.flags = 2;
            v.formatted_value.clear();
            child_values.push(FieldChildValue {
                key: "Variable".into(),
                value: v,
            });
        }
    }
    if child.evaluator == "AcDiesel" {
        let expr = child.code.trim().trim_start_matches("\\AcDiesel").trim();
        let mut v = CellValue::text(expr);
        v.flags = 2;
        v.formatted_value.clear();
        child_values.push(FieldChildValue {
            key: "DieselExpression".into(),
            value: v,
        });
    }
    if child.evaluator.starts_with("AcObjProp") {
        if let Some(&object) = child.objects.first() {
            let mut id = CellValue::new();
            id.value_type = CellValueType::Handle;
            id.raw_type_code = 0x40;
            id.handle_value = Some(object);
            id.flags = 2;
            child_values.push(FieldChildValue {
                key: "ObjectPropertyId".into(),
                value: id,
            });
        }
        if let Some(prop) = child
            .code
            .split(").")
            .nth(1)
            .and_then(|s| s.split([' ', '\\']).next())
        {
            let mut v = CellValue::text(prop);
            v.flags = 2;
            v.formatted_value.clear();
            child_values.push(FieldChildValue {
                key: "ObjectPropertyName".into(),
                value: v,
            });
        }
        // `Object(<id>,1)`: the option, as a number and as text.
        let object_arg = between(&child.code, "Object(", ").").unwrap_or("");
        if let Some((_, option)) = object_arg.rsplit_once(',') {
            let option = option.trim();
            let mut n = CellValue::integer(option.parse().unwrap_or(0));
            n.flags = 2;
            n.formatted_value.clear();
            let mut s = CellValue::text(option);
            s.flags = 2;
            s.formatted_value.clear();
            child_values.push(FieldChildValue {
                key: "ObjectPropertyOption".into(),
                value: n,
            });
            child_values.push(FieldChildValue {
                key: "ObjectPropertyOptionString".into(),
                value: s,
            });
        }
        // A block placeholder names its object only on insertion.
        if object_arg.starts_with("?BlockRefId") {
            let mut v = CellValue::text("?BlockRefId");
            v.flags = 2;
            v.formatted_value.clear();
            child_values.push(FieldChildValue {
                key: "ObjectPropertyUnresolvedId".into(),
                value: v,
            });
        }
    }
    if child.evaluator.starts_with("AcCount") {
        // The count's JSON query, kept beside the code.
        let body = child.code.trim().trim_start_matches('\\');
        let json = body
            .split_once(char::is_whitespace)
            .map(|(_, j)| j.trim())
            .unwrap_or("");
        if !json.is_empty() {
            let mut v = CellValue::text(json);
            v.flags = 2;
            v.formatted_value.clear();
            child_values.push(FieldChildValue {
                key: "CountJsonString".into(),
                value: v,
            });
        }
    }
    // A sheet set field names its component and property; in a drawing that
    // is no sheet it is left unevaluated (`####`).
    let mut unevaluated = false;
    if child.evaluator.starts_with("AcSm") {
        for (key, text) in crate::sheet_set::field_child_values(&child.code) {
            let mut v = CellValue::text(&text);
            v.flags = 2;
            v.formatted_value.clear();
            child_values.push(FieldChildValue {
                key: key.into(),
                value: v,
            });
        }
        unevaluated = child.value.display() == "####";
    }
    let shown = child.value.display().to_string();
    let xdata = hyperlink_xdata(&child.code).unwrap_or_default();
    let value = if unevaluated {
        let mut v = CellValue::new();
        v.flags = 1;
        v.format = child.value.format.clone();
        v
    } else if shown == "----" && child.evaluator.starts_with("AcSm") {
        // A property without a value keeps an empty string; only the shown
        // text is `----`.
        let mut v = CellValue::text("");
        v.format = child.value.format.clone();
        v
    } else {
        child.value.clone()
    };
    let (state, evaluation_status, evaluation_error_code) = if unevaluated {
        (43, 32, 22)
    } else {
        (59, 2, 0)
    };
    Field {
        handle,
        owner,
        // Pre-R2007 files keep the format on the field itself.
        format: child.value.format.clone(),
        evaluator_id: child.evaluator,
        code: child.code,
        referenced_objects: child.objects,
        evaluation_option: child.evaluation_option,
        state,
        evaluation_status,
        evaluation_error_code,
        value,
        value_string_length: shown.encode_utf16().count() as i32,
        value_string: shown,
        xdata,
        child_values,
        ..Field::default()
    }
}

fn template_display(template: &str, children: &[NewField], mtext: bool) -> Option<String> {
    let shown: Vec<&str> = children.iter().map(|c| c.value.display()).collect();
    fill_template(template, &shown, mtext)
}

fn fill_template<S: AsRef<str>>(template: &str, shown: &[S], mtext: bool) -> Option<String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some((before, after)) = rest.split_once("%<\\_FldIdx ") {
        out.push_str(before);
        let (idx, next) = after.split_once(">%")?;
        let idx: usize = idx.trim().parse().ok()?;
        let shown = shown.get(idx)?.as_ref();
        out.push_str(&if mtext {
            mtext_escape(shown)
        } else {
            shown.to_string()
        });
        rest = next;
    }
    out.push_str(rest);
    Some(out)
}

pub fn field_spans(
    doc: &CadDocument,
    host: Handle,
    text: &str,
) -> Option<Vec<std::ops::Range<usize>>> {
    let container = container_for_host(doc, host)?;
    let shown = cached_children(doc, container);
    let mtext = matches!(doc.get_entity(host), Some(EntityType::MText(_)));
    let mut out = String::new();
    let mut spans = Vec::new();
    let mut rest = container.code.as_str();
    while let Some((before, after)) = rest.split_once("%<\\_FldIdx ") {
        out.push_str(before);
        let (idx, next) = after.split_once(">%")?;
        let idx: usize = idx.trim().parse().ok()?;
        let value = shown.get(idx)?;
        let start = out.len();
        out.push_str(&if mtext {
            mtext_escape(value)
        } else {
            value.clone()
        });
        spans.push(start..out.len());
        rest = next;
    }
    out.push_str(rest);
    (out == text).then_some(spans)
}

fn cached_value(doc: &CadDocument, field: Handle) -> String {
    match doc.objects.get(&field) {
        Some(ObjectType::Field(stored)) => match stored.value.display() {
            "" => stored.value_string.clone(),
            shown => shown.to_string(),
        },
        _ => String::new(),
    }
}

fn cached_children(doc: &CadDocument, container: &FieldDef) -> Vec<String> {
    child_fields(doc, container.handle)
        .iter()
        .map(|kid| cached_value(doc, kid.handle))
        .collect()
}

pub fn cell_field_text(
    doc: &CadDocument,
    field: Handle,
    table: Handle,
    ctx: &dyn FieldContext,
) -> Option<String> {
    let def = doc.fields.get(&field)?;
    if def.evaluator != "_text" {
        return if def.evaluator == "AcExpr" {
            resolve_handle(doc, field, table, ctx)
        } else {
            Some(cached_value(doc, field))
        };
    }
    let formula = doc
        .fields
        .values()
        .any(|f| f.owner == def.handle && f.evaluator == "AcExpr");
    if formula {
        return resolve_handle(doc, field, table, ctx);
    }
    fill_template(&def.code, &cached_children(doc, def), false)
}

struct Plotting<'a>(&'a dyn FieldContext);

impl FieldContext for Plotting<'_> {
    fn now_julian(&self) -> f64 {
        self.0.now_julian()
    }
    fn file_times(&self) -> Option<(f64, f64)> {
        self.0.file_times()
    }
    fn plotting(&self) -> bool {
        true
    }
    fn login(&self) -> Option<String> {
        self.0.login()
    }
    fn getenv(&self, name: &str) -> Option<String> {
        self.0.getenv(name)
    }
    fn getvar(&self, name: &str) -> Option<String> {
        self.0.getvar(name)
    }
    fn file_size(&self) -> Option<u64> {
        self.0.file_size()
    }
    fn date_locale(&self) -> DateLocale {
        self.0.date_locale()
    }
    fn sheet_sets(
        &self,
        f: &mut dyn FnMut(&crate::sheet_set::SheetSetDatabase) -> Option<String>,
    ) -> Option<String> {
        self.0.sheet_sets(f)
    }
}

fn plot_value(field: &FieldDef, shown: &str, jd: f64) -> CellValue {
    let format = code_format(&field.code);
    let mut v = CellValue::text(shown);
    if code_word(&field.code, 1) == Some("PlotDate") {
        let (y, mo, d, h, mi, s) = julian_parts(jd);
        let wd = weekday(jd);
        v.value_type = CellValueType::Date;
        v.raw_type_code = CellValueType::Date as i32;
        v.text.clear();
        v.data_size = 16;
        v.binary_value = [y as u32, mo, wd, d, h, mi, s, 0]
            .iter()
            .flat_map(|x| (*x as u16).to_le_bytes())
            .collect();
    }
    v.flags = 4;
    v.format = if format.is_empty() && v.value_type == CellValueType::Date {
        "%x".into()
    } else {
        format.to_string()
    };
    v
}

pub const BLOCK_PLACEHOLDER_PROPERTIES: [(&str, &str, &str); 17] = [
    ("Block Unit", "InsUnits", "%tc4"),
    ("Color", "TrueColor", "%tc4"),
    ("Layer", "Layer", "%tc4"),
    ("Linetype", "Linetype", "%tc4"),
    ("Linetype scale", "LinetypeScale", "%lu6"),
    ("Lineweight", "Lineweight", "%.2f mm%lw1"),
    ("Material", "Material", "%tc4"),
    ("Name", "EffectiveName", "%tc4"),
    ("Object name", "ObjectName", "%tc4"),
    ("Plot style", "PlotStyleName", "%tc4"),
    ("Position", "InsertionPoint", "%lu6"),
    ("Rotation", "Rotation", "%au5"),
    ("Scale X", "XEffectiveScaleFactor", "%lu6"),
    ("Scale Y", "YEffectiveScaleFactor", "%lu6"),
    ("Scale Z", "ZEffectiveScaleFactor", "%lu6"),
    ("Transparency", "EntityTransparency", "%tc4"),
    ("Unit factor", "InsUnitsFactor", "%lu6"),
];

pub const ANGLE_FORMATS: [(&str, &str); 7] = [
    ("(none)", ""),
    ("Current units", "%au5"),
    ("Decimal degrees", "%au0"),
    ("Deg/min/sec", "%au1"),
    ("Grads", "%au2"),
    ("Radians", "%au3"),
    ("Surveyor's units", "%au4"),
];

pub const LINEWEIGHT_FORMATS: [(&str, &str); 2] =
    [("Millimeters", "%.2f mm%lw1"), ("Inches", "%.3f\"%lw2")];

fn hyperlink_xdata(code: &str) -> Option<crate::xdata::ExtendedData> {
    use crate::xdata::{ExtendedData, ExtendedDataRecord, XDataValue};
    let rest = code
        .split_once("\\href")?
        .1
        .trim_start()
        .strip_prefix('"')?;
    let (target, _) = rest.split_once('"')?;
    let (url, rest) = target.split_once('#').unwrap_or((target, ""));
    let (location, rest) = rest.split_once('#').unwrap_or(("", rest));
    let (text, flags) = rest.rsplit_once('#').unwrap_or((rest, "0"));
    let mut rec = ExtendedDataRecord::new("PE_URL");
    rec.add_value(XDataValue::String(url.into()));
    rec.add_value(XDataValue::ControlString("{".into()));
    for s in [text, location] {
        if !s.is_empty() {
            rec.add_value(XDataValue::String(s.into()));
        }
    }
    rec.add_value(XDataValue::ControlString("{".into()));
    rec.add_value(XDataValue::Integer32(flags.trim().parse().unwrap_or(0)));
    rec.add_value(XDataValue::ControlString("}".into()));
    rec.add_value(XDataValue::ControlString("}".into()));
    let mut xdata = ExtendedData::new();
    xdata.add_record(rec);
    Some(xdata)
}

pub fn evaluate_code(
    doc: &CadDocument,
    code: &str,
    objects: &[Handle],
    host: Option<Handle>,
    ctx: &dyn FieldContext,
) -> Option<String> {
    let mut code = code.trim();
    if let Some(inner) = code.strip_prefix("%<").and_then(|c| c.strip_suffix(">%")) {
        code = inner.trim();
    }
    let field = FieldDef {
        handle: Handle::NULL,
        owner: Handle::NULL,
        evaluator: code_evaluator(code).to_string(),
        code: code.to_string(),
        objects: objects.to_vec(),
    };
    eval_field(doc, &field, ctx, host.unwrap_or(Handle::NULL)).or_else(|| {
        // A new PlotDate field has never been plotted.
        (field.evaluator.starts_with("AcVar") && code_word(code, 1) == Some("PlotDate"))
            .then(|| NO_VALUE.into())
    })
}

fn attachment(align: i32) -> crate::entities::AttachmentPoint {
    use crate::entities::AttachmentPoint as A;
    match align {
        1 => A::TopLeft,
        2 => A::TopCenter,
        3 => A::TopRight,
        4 => A::MiddleLeft,
        6 => A::MiddleRight,
        7 => A::BottomLeft,
        8 => A::BottomCenter,
        9 => A::BottomRight,
        _ => A::MiddleCenter,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn julian_and_edtime() {
        // 2452257.345 = 2001-12-13, a Thursday.
        assert_eq!(julian_parts(2452257.345).0, 2001);
        assert_eq!(julian_parts(2452257.345).1, 12);
        assert_eq!(julian_parts(2452257.345).2, 13);
        assert_eq!(weekday(2452257.345), 4);
        assert_eq!(edtime(2452257.345, "YYYY/MO/DD"), "2001/12/13");
        assert_eq!(
            edtime(2452257.345, "DDDD, MONTH D, YYYY"),
            "Thursday, December 13, 2001"
        );
        assert_eq!(edtime(2452257.345, "DD.MON.YY"), "13.Dec.01");
        assert_eq!(
            format_dt(julian_parts(2452257.345), "yyyy/MM/dd"),
            "2001/12/13"
        );
        assert_eq!(num_str(5.0), "5");
        assert_eq!(rtos(1.23456, Some(2)), "1.23");
    }

    #[test]
    fn nested_field_markers() {
        let marker = "%<\\AcObjProp Object(%<\\_ObjId 42>%).Area \\f \"%lu2\">%";
        assert_eq!(
            field_marker_len(&format!("{marker}*2)")),
            Some(marker.len())
        );
        assert_eq!(field_marker_len("%<\\_FldIdx 0"), None);
        assert_eq!(field_marker_len("(1+2)"), None);

        let code = format!("({marker}*2) \\f \"%lu2%pr2\"");
        assert_eq!(top_level_find(&code, "\\f "), code.rfind("\\f "));
        assert_eq!(top_level_find(marker, "\\f "), None);
    }

    #[test]
    fn numbers_written_in_text() {
        for (text, n) in [
            ("+1.25", 1.25),
            ("-3", -3.0),
            ("1,234.50", 1234.5),
            ("1.234,50", 1234.5),
            ("1,234,567", 1234567.0),
            ("12,5", 12.5),
            ("{\\H2;12.5}", 12.5),
            ("Kot: -0.45 m", -0.45),
        ] {
            assert_eq!(number_in_text(text), Some(n), "{text}");
        }
        assert_eq!(number_in_text("----"), None);
        assert_eq!(mtext_plain("{\\fArial|b0;A}\\PB"), "A B");
    }
}
