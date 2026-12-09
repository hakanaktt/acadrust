//! The expressions of a part table's `ColumnCalc` columns: the subset the
//! installed catalogs use.
//!
//! ```text
//! expr  := term (("+" | "-") term)*
//! term  := unary (("*" | "/") unary)*
//! unary := "-" unary | atom
//! atom  := number | "text" | $name | name "(" [expr ("," expr)*] ")" | "(" expr ")"
//! ```
//!
//! `+` adds two numbers and concatenates when either side is a text. Calls:
//! `FormatNumber(value, decimals)` and `sqr` (the square root; the catalogs
//! use it for a rectangle's diagonal, `sqr($SFL*$SFL+$SFW*$SFW)`). Those two
//! are the only functions in every installed family table; anything else is
//! refused.
//!
//! `FormatNumber` rounds to `decimals` places (half away from zero), groups
//! the whole part with commas and trims trailing zeros and the decimal
//! point: `FormatNumber($PID,0)` prints 1500.0 as "1,500" (the metric
//! structures' size names) and 18.0 as "18" (the semantic gate's "18 inch
//! Concrete Pipe"); the PVC table's `FormatNumber($PID,1)` prints 8.0 as
//! "8" ("8 inch PVC Pipe"). Grouping follows the en-US convention the corpus
//! shows; other locales are not observed here.

use super::Value;
use crate::error::DxfError;

fn fail(m: impl Into<String>) -> DxfError {
    DxfError::Parse(format!("part table expression: {}", m.into()))
}

/// The text a value prints as inside a concatenation: texts as they are,
/// flags as 0/1, numbers with [`format_number`]'s trimming at the value's
/// shortest exact form (a raw `+` with a number does not occur in the
/// installed catalogs; the rule here only keeps the operation total).
fn text_of(v: &Value) -> String {
    match v {
        Value::Text(t) => t.clone(),
        Value::Flag(b) => if *b { "1" } else { "0" }.to_string(),
        Value::Number(n) => format_number(*n, 6),
    }
}

/// `FormatNumber(value, decimals)`: see the module docs.
pub fn format_number(value: f64, decimals: u32) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let rounded = (value * 10f64.powi(decimals as i32)).round() / 10f64.powi(decimals as i32);
    let printed = if rounded == rounded.trunc() && decimals == 0 {
        format!("{}", rounded.trunc() as i128)
    } else {
        format!("{:.*}", decimals as usize, rounded)
    };
    let (whole, fraction) = match printed.split_once('.') {
        Some((w, f)) => (w, Some(f)),
        None => (printed.as_str(), None),
    };
    let (sign, digits) = whole.strip_prefix('-').map_or(("", whole), |d| ("-", d));
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (k, c) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let mut out = String::from(sign);
    out.push_str(&grouped);
    if let Some(mut f) = fraction {
        while f.ends_with('0') {
            f = &f[..f.len() - 1];
        }
        if !f.is_empty() {
            out.push('.');
            out.push_str(f);
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Num(f64),
    Str(String),
    Var(String),
    Name(String),
    Op(String),
}

fn tokens(s: &str) -> Result<Vec<Tok>, DxfError> {
    let c: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            i += 1;
        } else if ch == '"' {
            let st = i + 1;
            i = st;
            while i < c.len() && c[i] != '"' {
                i += 1;
            }
            if i >= c.len() {
                return Err(fail("unterminated text"));
            }
            out.push(Tok::Str(c[st..i].iter().collect()));
            i += 1;
        } else if ch == '$' {
            i += 1;
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            if i == st {
                return Err(fail("$ without a name"));
            }
            out.push(Tok::Var(c[st..i].iter().collect()));
        } else if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let st = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '.') {
                i += 1;
            }
            let t: String = c[st..i].iter().collect();
            out.push(Tok::Num(t.parse().map_err(|_| fail(format!("number {t}")))?));
        } else if ch.is_alphabetic() || ch == '_' {
            let st = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Name(c[st..i].iter().collect()));
        } else if "+-*/(),".contains(ch) {
            out.push(Tok::Op(ch.to_string()));
            i += 1;
        } else {
            return Err(fail(format!("character {ch:?}")));
        }
    }
    Ok(out)
}

/// How a `$name` resolves: the row's column values.
pub trait Vars {
    fn get(&self, name: &str) -> Option<Value>;
}

struct Parser<'a> {
    toks: Vec<Tok>,
    at: usize,
    vars: &'a dyn Vars,
    depth: u32,
}

/// How deep `expr` may nest (`(...)` levels and `-` chains); a file's
/// `((((…` or `----…` must refuse, not overflow the stack.
const DEPTH_LIMIT: u32 = 64;

impl<'a> Parser<'a> {
    fn take(&mut self) -> Result<Tok, DxfError> {
        let t = self.toks.get(self.at).cloned().ok_or_else(|| fail("ends too soon"))?;
        self.at += 1;
        Ok(t)
    }

    fn op(&mut self, ops: &[&str]) -> Option<String> {
        match self.toks.get(self.at) {
            Some(Tok::Op(o)) if ops.contains(&o.as_str()) => {
                let o = o.clone();
                self.at += 1;
                Some(o)
            }
            _ => None,
        }
    }

    fn expr(&mut self) -> Result<Value, DxfError> {
        if self.depth >= DEPTH_LIMIT {
            return Err(fail("nested too deep"));
        }
        self.depth += 1;
        let out = self.expr_inner();
        self.depth -= 1;
        out
    }

    fn expr_inner(&mut self) -> Result<Value, DxfError> {
        let mut left = self.term()?;
        while let Some(o) = self.op(&["+", "-"]) {
            let right = self.term()?;
            left = match (o.as_str(), &left, &right) {
                ("+", _, _) if matches!(left, Value::Text(_)) || matches!(right, Value::Text(_)) => {
                    Value::Text(format!("{}{}", text_of(&left), text_of(&right)))
                }
                ("+", Value::Number(a), Value::Number(b)) => Value::Number(a + b),
                ("-", Value::Number(a), Value::Number(b)) => Value::Number(a - b),
                _ => return Err(fail(format!("{o} of {} and {}", left, right))),
            };
        }
        Ok(left)
    }

    fn term(&mut self) -> Result<Value, DxfError> {
        let mut left = self.unary()?;
        while let Some(o) = self.op(&["*", "/"]) {
            let (Value::Number(a), Value::Number(b)) = (left, self.unary()?) else {
                return Err(fail(format!("{o} of a text")));
            };
            left = Value::Number(if o == "*" { a * b } else { a / b });
        }
        Ok(left)
    }

    fn unary(&mut self) -> Result<Value, DxfError> {
        if self.depth >= DEPTH_LIMIT {
            return Err(fail("nested too deep"));
        }
        self.depth += 1;
        let out = if self.op(&["-"]).is_some() {
            match self.unary()? {
                Value::Number(n) => Ok(Value::Number(-n)),
                v => Err(fail(format!("- of {v}"))),
            }
        } else {
            self.atom()
        };
        self.depth -= 1;
        out
    }

    fn atom(&mut self) -> Result<Value, DxfError> {
        match self.take()? {
            Tok::Num(n) => Ok(Value::Number(n)),
            Tok::Str(s) => Ok(Value::Text(literal(&s, self.vars))),
            Tok::Var(name) => self.vars.get(&name).ok_or_else(|| fail(format!("${name}"))),
            Tok::Name(name) => {
                self.op(&["("]).ok_or_else(|| fail(format!("bare name {name}")))?;
                let mut args = Vec::new();
                if self.op(&[")"]).is_none() {
                    loop {
                        args.push(self.expr()?);
                        if self.op(&[","]).is_some() {
                            continue;
                        }
                        self.op(&[")"]).ok_or_else(|| fail(format!("{name} without its )")))?;
                        break;
                    }
                }
                call(&name, &args)
            }
            Tok::Op(o) if o == "(" => {
                let v = self.expr()?;
                self.op(&[")"]).ok_or_else(|| fail("missing )"))?;
                Ok(v)
            }
            t => Err(fail(format!("{t:?}"))),
        }
    }
}

/// A string literal's `$name` tokens resolve against the row's columns (the
/// CM and HDPE pipe tables size-name with `"$PrtD"`); a name that resolves
/// to nothing stays as written. The catalogs only embed text columns this
/// way; how a number would print inside a literal is not observed (no
/// in-DWG ground truth) and keeps the same [`format_number`] form.
fn literal(s: &str, vars: &dyn Vars) -> String {
    let c: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < c.len() {
        if c[i] == '$' {
            let st = i + 1;
            let mut j = st;
            while j < c.len() && (c[j].is_alphanumeric() || c[j] == '_') {
                j += 1;
            }
            let name: String = c[st..j].iter().collect();
            if !name.is_empty() {
                if let Some(v) = vars.get(&name) {
                    out.push_str(&text_of(&v));
                    i = j;
                    continue;
                }
            }
        }
        out.push(c[i]);
        i += 1;
    }
    out
}

fn call(name: &str, args: &[Value]) -> Result<Value, DxfError> {
    match (name, args) {
        ("FormatNumber", [Value::Number(v), Value::Number(d)]) if (0.0..=30.0).contains(d) && d.fract() == 0.0 => {
            Ok(Value::Text(format_number(*v, *d as u32)))
        }
        ("FormatNumber", _) => Err(fail("FormatNumber(value, decimals)")),
        ("sqr" | "Sqr" | "SQR", [Value::Number(v)]) => Ok(Value::Number(v.sqrt())),
        ("sqr" | "Sqr" | "SQR", _) => Err(fail("sqr(value)")),
        (name, _) => Err(fail(format!("unknown function {name}"))),
    }
}

/// Evaluates a part table expression; `$name` resolves through `vars`.
pub fn eval(text: &str, vars: &dyn Vars) -> Result<Value, DxfError> {
    let toks = tokens(text)?;
    let mut p = Parser { toks, at: 0, vars, depth: 0 };
    let v = p.expr()?;
    if p.at != p.toks.len() {
        return Err(fail("trailing input"));
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn vars(pairs: &[(&str, f64)]) -> BTreeMap<String, Value> {
        pairs.iter().map(|(n, v)| (n.to_string(), Value::Number(*v))).collect()
    }

    impl Vars for BTreeMap<String, Value> {
        fn get(&self, name: &str) -> Option<Value> {
            BTreeMap::get(self, name).cloned()
        }
    }

    #[test]
    fn format_number_rounds_groups_and_trims() {
        // The three corpus-verified forms (see the module docs).
        assert_eq!(format_number(1500.0, 0), "1,500");
        assert_eq!(format_number(18.0, 0), "18");
        assert_eq!(format_number(8.0, 1), "8");
        assert_eq!(format_number(3.6, 1), "3.6");
        assert_eq!(format_number(450.0, 0), "450");
        assert_eq!(format_number(1234567.891, 2), "1,234,567.89");
        assert_eq!(format_number(-2.5, 0), "-3");
        assert_eq!(format_number(0.05, 1), "0.1");
    }

    #[test]
    fn size_name_expressions_evaluate() {
        let v = vars(&[("PID", 18.0)]);
        assert_eq!(eval(r#"FormatNumber($PID,0) + " inch Concrete Pipe""#, &v).unwrap(), Value::Text("18 inch Concrete Pipe".into()));
        // The structure tables' longest form.
        let v = vars(&[("SID", 48.0), ("SFD", 18.0), ("SCH", 24.0), ("WTh", 5.0), ("FTh", 6.0)]);
        assert_eq!(
            eval(r#""Concentric Structure " + FormatNumber($SID,0) + " dia " + FormatNumber($SFD,0) + " frame " + FormatNumber($SCH,0) + " cone " + FormatNumber($WTh,0) + " wall " + FormatNumber($FTh,0) + " floor""#, &v).unwrap(),
            Value::Text("Concentric Structure 48 dia 18 frame 24 cone 5 wall 6 floor".into()),
        );
    }

    #[test]
    fn arithmetic_and_diagonal() {
        let v = vars(&[("SRS", 60.0), ("FTh", 6.0), ("SCH", 24.0), ("SFH", 4.0), ("WTh", 5.0), ("SFL", 3.0), ("SFW", 4.0), ("SFD", 18.0)]);
        assert_eq!(eval("$SRS + $FTh - ($SCH + $SFH)", &v).unwrap(), Value::Number(38.0));
        assert_eq!(eval("$SFD + (2.0 * $WTh)", &v).unwrap(), Value::Number(28.0));
        assert_eq!(eval("sqr($SFL*$SFL+$SFW*$SFW)", &v).unwrap(), Value::Number(5.0));
        assert_eq!(eval("-$SFL + 1", &v).unwrap(), Value::Number(-2.0));
    }

    #[test]
    fn literals_resolve_dollar_names() {
        let mut v = vars(&[("PID", 18.0)]);
        v.insert("PrtD".into(), Value::Text("Corrugated Metal Pipe".into()));
        assert_eq!(eval(r#"FormatNumber($PID,0) + " inch " + "$PrtD""#, &v).unwrap(), Value::Text("18 inch Corrugated Metal Pipe".into()));
        // A literal name without a column stays as written.
        assert_eq!(eval(r#""$Nope" + "!""#, &v).unwrap(), Value::Text("$Nope!".into()));
    }

    #[test]
    fn unknown_forms_fail() {
        let v = vars(&[("PID", 18.0)]);
        assert!(eval("FormatNumber($PID)", &v).is_err());
        assert!(eval("Round($PID, 0)", &v).is_err());
        assert!(eval("$WTh + ", &v).is_err());
        assert!(eval("FormatNumber($PID,0) 1", &v).is_err());
        assert!(eval("\"open", &v).is_err());
        // nesting beyond the depth limit refuses instead of overflowing
        assert!(eval(&format!("{}1{}", "(".repeat(65), ")".repeat(65)), &v).is_err());
        assert!(eval(&format!("{}1", "-".repeat(65)), &v).is_err());
        // a depth the limit allows still evaluates (N parens nest the
        // innermost expression at level N + 1)
        assert_eq!(
            eval(&format!("{}1{}", "(".repeat(31), ")".repeat(31)), &v).unwrap(),
            Value::Number(1.0)
        );
        assert_eq!(
            eval(&format!("{}1", "-".repeat(61)), &v).unwrap(),
            Value::Number(-1.0)
        );
    }
}
