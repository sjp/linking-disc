//! Deterministic JSON output.
//!
//! Every machine-readable output goes through [`Json`], so that the same value always
//! gives the same bytes: object keys are kept in a `BTreeMap` and written in sorted
//! (byte) order, there are no floating-point numbers, and the text ends with a newline.

use std::collections::BTreeMap;
use std::fmt::Write as _;

/// A JSON value without floating-point numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Json {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A signed integer.
    Int(i64),
    /// An unsigned integer.
    UInt(u64),
    /// A string.
    String(String),
    /// An array, written in the order given.
    Array(Vec<Json>),
    /// An object, written with its keys in sorted order.
    Object(BTreeMap<String, Json>),
}

impl Json {
    /// An empty object.
    pub fn object() -> Self {
        Json::Object(BTreeMap::new())
    }

    /// Adds (or replaces) `key` in an object and returns it, for building objects in one
    /// expression.
    ///
    /// # Panics
    ///
    /// If `self` is not an object.
    #[must_use]
    pub fn with(mut self, key: impl Into<String>, value: impl Into<Json>) -> Self {
        match &mut self {
            Json::Object(map) => {
                map.insert(key.into(), value.into());
            }
            _ => panic!("Json::with called on a non-object"),
        }
        self
    }

    /// The value as pretty-printed JSON text (two-space indent) with a trailing newline.
    pub fn to_pretty_string(&self) -> String {
        let mut out = String::new();
        self.write_pretty(&mut out, 0);
        out.push('\n');
        out
    }

    fn write_pretty(&self, out: &mut String, depth: usize) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(n) => write!(out, "{n}").unwrap(),
            Json::UInt(n) => write!(out, "{n}").unwrap(),
            Json::String(s) => write_string(out, s),
            Json::Array(items) if items.is_empty() => out.push_str("[]"),
            Json::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    newline(out, depth + 1);
                    item.write_pretty(out, depth + 1);
                }
                newline(out, depth);
                out.push(']');
            }
            Json::Object(map) if map.is_empty() => out.push_str("{}"),
            Json::Object(map) => {
                out.push('{');
                for (i, (key, value)) in map.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    newline(out, depth + 1);
                    write_string(out, key);
                    out.push_str(": ");
                    value.write_pretty(out, depth + 1);
                }
                newline(out, depth);
                out.push('}');
            }
        }
    }
}

fn newline(out: &mut String, depth: usize) {
    out.push('\n');
    for _ in 0..depth {
        out.push_str("  ");
    }
}

/// Writes `s` as a JSON string literal. Only `"`, `\` and control characters are
/// escaped; everything else is written as UTF-8.
fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if c < ' ' || c == '\u{7f}' => write!(out, "\\u{:04x}", c as u32).unwrap(),
            c => out.push(c),
        }
    }
    out.push('"');
}

impl From<bool> for Json {
    fn from(b: bool) -> Self {
        Json::Bool(b)
    }
}

impl From<i64> for Json {
    fn from(n: i64) -> Self {
        Json::Int(n)
    }
}

impl From<i32> for Json {
    fn from(n: i32) -> Self {
        Json::Int(n.into())
    }
}

impl From<u64> for Json {
    fn from(n: u64) -> Self {
        Json::UInt(n)
    }
}

impl From<u32> for Json {
    fn from(n: u32) -> Self {
        Json::UInt(n.into())
    }
}

impl From<&str> for Json {
    fn from(s: &str) -> Self {
        Json::String(s.to_owned())
    }
}

impl From<String> for Json {
    fn from(s: String) -> Self {
        Json::String(s)
    }
}

impl<T: Into<Json>> From<Vec<T>> for Json {
    fn from(items: Vec<T>) -> Self {
        Json::Array(items.into_iter().map(Into::into).collect())
    }
}

impl<K: Into<String>, V: Into<Json>> From<BTreeMap<K, V>> for Json {
    fn from(map: BTreeMap<K, V>) -> Self {
        Json::Object(map.into_iter().map(|(k, v)| (k.into(), v.into())).collect())
    }
}

impl<T: Into<Json>> From<Option<T>> for Json {
    fn from(value: Option<T>) -> Self {
        value.map_or(Json::Null, Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_sorted_whatever_the_insertion_order() {
        let a = Json::object()
            .with("b", 1u64)
            .with("a", true)
            .with("C", "x");
        let b = Json::object()
            .with("C", "x")
            .with("a", true)
            .with("b", 1u64);
        assert_eq!(a.to_pretty_string(), b.to_pretty_string());
        assert_eq!(
            a.to_pretty_string(),
            "{\n  \"C\": \"x\",\n  \"a\": true,\n  \"b\": 1\n}\n"
        );
    }

    #[test]
    fn nested_values_are_indented() {
        let value = Json::object()
            .with("list", vec![Json::Null, Json::Int(-3), Json::object()])
            .with("empty", Vec::<Json>::new());
        assert_eq!(
            value.to_pretty_string(),
            "{\n  \"empty\": [],\n  \"list\": [\n    null,\n    -3,\n    {}\n  ]\n}\n"
        );
    }

    #[test]
    fn scalars_end_with_a_newline() {
        assert_eq!(
            Json::UInt(u64::MAX).to_pretty_string(),
            "18446744073709551615\n"
        );
        assert_eq!(
            Json::Int(i64::MIN).to_pretty_string(),
            "-9223372036854775808\n"
        );
    }

    #[test]
    fn strings_are_escaped() {
        let s = Json::from("q\" b\\ n\n t\t c\u{1} d\u{7f} é");
        assert_eq!(
            s.to_pretty_string(),
            "\"q\\\" b\\\\ n\\n t\\t c\\u0001 d\\u007f é\"\n"
        );
    }
}
