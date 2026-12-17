//! `{var}` / `{item.field}` interpolation, `NodeCondition` evaluation, timestamp & Wysiwyg extraction.

use crate::schema::NodeCondition;
use serde_json::Value;
use std::collections::HashMap;

/// Zero-copy lexical evaluation scope for nested `List` / `Table` iterations.
/// Eliminates cloning the root `responses` HashMap (which can be 300KB+ on Fourlines).
pub enum EvalScope<'a> {
    Root(&'a HashMap<String, Value>),
    Bind {
        key: &'a str,
        val: &'a Value,
        index: Option<usize>,
        parent: &'a EvalScope<'a>,
    },
}

impl<'a> EvalScope<'a> {
    pub fn get_var(&self, name: &str) -> Option<&Value> {
        match self {
            EvalScope::Root(map) => map.get(name),
            EvalScope::Bind {
                key, val, parent, ..
            } => {
                if *key == name {
                    Some(val)
                } else {
                    parent.get_var(name)
                }
            }
        }
    }

    pub fn collect_all(&self, out: &mut HashMap<String, Value>) {
        match self {
            EvalScope::Root(map) => {
                for (k, v) in *map {
                    out.insert(k.clone(), v.clone());
                }
            }
            EvalScope::Bind {
                key, val, parent, ..
            } => {
                parent.collect_all(out);
                out.insert((*key).to_string(), (*val).clone());
            }
        }
    }

    pub fn get_nested(&self, path: &str) -> Option<&Value> {
        if let Some(direct) = self.get_var(path) {
            return Some(direct);
        }
        let mut parts = path.split('.');
        let first = parts.next()?;
        let mut cur = self.get_var(first)?;
        for seg in parts {
            match cur {
                Value::Object(map) => cur = map.get(seg)?,
                Value::Array(arr) => {
                    let idx: usize = seg.parse().ok()?;
                    cur = arr.get(idx)?;
                }
                _ => return None,
            }
        }
        Some(cur)
    }

    pub fn get_index(&self) -> Option<usize> {
        match self {
            EvalScope::Root(_) => None,
            EvalScope::Bind { index, parent, .. } => index.or_else(|| parent.get_index()),
        }
    }
}

pub fn get_nested<'a>(inputs: &'a HashMap<String, Value>, path: &str) -> Option<&'a Value> {
    if let Some(direct) = inputs.get(path) {
        return Some(direct);
    }
    let mut parts = path.split('.');
    let first = parts.next()?;
    let mut cur = inputs.get(first)?;
    for seg in parts {
        match cur {
            Value::Object(map) => cur = map.get(seg)?,
            Value::Array(arr) => {
                let idx: usize = seg.parse().ok()?;
                cur = arr.get(idx)?;
            }
            _ => return None,
        }
    }
    Some(cur)
}

pub fn value_to_display_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn is_template_key(key: &str) -> bool {
    let mut chars = key.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_' || first == '$') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '$')
}

pub fn interpolate(inputs: &HashMap<String, Value>, template: &str) -> String {
    interpolate_scope(&EvalScope::Root(inputs), template)
}

pub fn interpolate_scope(scope: &EvalScope<'_>, template: &str) -> String {
    if !template.contains('{') {
        return template.to_string();
    }
    let mut out = String::with_capacity(template.len());
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' {
            if let Some(rel_end) = template[i + 1..].find('}') {
                let key = template[i + 1..i + 1 + rel_end].trim();
                if is_template_key(key) {
                    if key == "$index" {
                        if let Some(idx) = scope.get_index() {
                            out.push_str(&idx.to_string());
                        }
                    } else if let Some(v) = scope.get_nested(key) {
                        out.push_str(&value_to_display_string(v));
                    }
                    // Unresolved template vars render empty (matches Tawks workflow-ui)
                    i = i + 1 + rel_end + 1;
                    continue;
                }
            }
        }
        let ch = template[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

pub fn interpolate_value(inputs: &HashMap<String, Value>, val: &Value) -> Value {
    interpolate_value_scope(&EvalScope::Root(inputs), val)
}

pub fn interpolate_value_scope(scope: &EvalScope<'_>, val: &Value) -> Value {
    match val {
        Value::String(s) => Value::String(interpolate_scope(scope, s)),
        Value::Array(arr) => {
            Value::Array(arr.iter().map(|v| interpolate_value_scope(scope, v)).collect())
        }
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| (k.clone(), interpolate_value_scope(scope, v)))
                .collect(),
        ),
        other => other.clone(),
    }
}

pub fn is_truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|x| x != 0.0).unwrap_or(false),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

pub fn evaluate_condition(cond: &NodeCondition, inputs: &HashMap<String, Value>) -> bool {
    evaluate_condition_scope(cond, &EvalScope::Root(inputs))
}

pub fn evaluate_condition_scope(cond: &NodeCondition, scope: &EvalScope<'_>) -> bool {
    match cond {
        NodeCondition::Always => true,
        // Matches real Tawks `workflow-ui`: empty strings and null count as not existing
        NodeCondition::ResponseExists(key) => match scope.get_nested(key) {
            None | Some(Value::Null) => false,
            Some(Value::String(s)) => !s.is_empty(),
            Some(_) => true,
        },
        NodeCondition::ResponseEquals { field, value }
        | NodeCondition::ContextEquals { field, value } => match scope.get_nested(field) {
            Some(actual) => actual == value,
            None => value.is_null(),
        },
        NodeCondition::ResponseListEmpty(key) => match scope.get_nested(key) {
            None | Some(Value::Null) => true,
            Some(Value::Array(a)) => a.is_empty(),
            _ => false,
        },
        NodeCondition::Gte { field, value } => {
            let lhs = scope.get_nested(field).and_then(|v| v.as_f64());
            let rhs = value.as_f64();
            match (lhs, rhs) {
                (Some(a), Some(b)) => a >= b,
                _ => false,
            }
        }
        NodeCondition::SomeInList {
            list,
            r#as,
            condition,
        } => match scope.get_nested(list) {
            Some(Value::Array(arr)) => arr.iter().enumerate().any(|(idx, item)| {
                let child_scope = EvalScope::Bind {
                    key: r#as.as_str(),
                    val: item,
                    index: Some(idx),
                    parent: scope,
                };
                evaluate_condition_scope(condition, &child_scope)
            }),
            _ => false,
        },
        NodeCondition::Equals { key, value } => scope.get_nested(key) == Some(value),
        NodeCondition::NotEquals { key, value } => scope.get_nested(key) != Some(value),
        NodeCondition::Truthy { key } => is_truthy(scope.get_nested(key)),
        NodeCondition::Falsy { key } => !is_truthy(scope.get_nested(key)),
        NodeCondition::And(list) => list.iter().all(|c| evaluate_condition_scope(c, scope)),
        NodeCondition::Or(list) => list.iter().any(|c| evaluate_condition_scope(c, scope)),
        NodeCondition::Not(inner) => !evaluate_condition_scope(inner, scope),
        NodeCondition::Unknown => false,
    }
}

/// Format an ISO-8601 timestamp or human date string cleanly for display.
pub fn format_time_display(raw: &str) -> String {
    let s = raw.trim();
    if s.len() >= 10 && s.as_bytes()[4] == b'-' && s.as_bytes()[7] == b'-' {
        let month = match &s[5..7] {
            "01" => "Jan",
            "02" => "Feb",
            "03" => "Mar",
            "04" => "Apr",
            "05" => "May",
            "06" => "Jun",
            "07" => "Jul",
            "08" => "Aug",
            "09" => "Sep",
            "10" => "Oct",
            "11" => "Nov",
            "12" => "Dec",
            _ => &s[5..7],
        };
        let day = s[8..10].trim_start_matches('0');
        if s.len() >= 16 && (s.as_bytes()[10] == b'T' || s.as_bytes()[10] == b' ') {
            return format!("{month} {day} · {}", &s[11..16]);
        }
        return format!("{month} {day}");
    }
    s.to_string()
}

/// Extract plain readable text from a TipTap / ProseMirror JSON document or plain string.
pub fn extract_wysiwyg_text(val: &Value) -> String {
    fn walk(v: &Value, out: &mut String) {
        match v {
            Value::String(s) => out.push_str(s),
            Value::Array(arr) => {
                for item in arr {
                    walk(item, out);
                }
            }
            Value::Object(map) => {
                if let Some(Value::String(t)) = map.get("text") {
                    out.push_str(t);
                }
                if let Some(content) = map.get("content") {
                    let before = out.len();
                    walk(content, out);
                    if out.len() > before
                        && matches!(
                            map.get("type").and_then(|t| t.as_str()),
                            Some("paragraph" | "heading" | "listItem")
                        )
                    {
                        out.push(' ');
                    }
                }
            }
            _ => {}
        }
    }
    let mut out = String::new();
    walk(val, &mut out);
    out.trim().to_string()
}
