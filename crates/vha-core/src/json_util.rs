//! Shared JSON object field accessors.

use serde_json::{Map, Value};

pub(crate) fn string_field(object: &Map<String, Value>, key: &str) -> String {
  object
    .get(key)
    .and_then(Value::as_str)
    .unwrap_or_default()
    .to_string()
}

pub(crate) fn number_field(object: &Map<String, Value>, key: &str) -> f64 {
  object.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde_json::json;

  #[test]
  fn string_field_returns_value_or_empty() {
    let object = json!({ "a": "hello", "b": 1 }).as_object().unwrap().clone();
    assert_eq!(string_field(&object, "a"), "hello");
    assert_eq!(string_field(&object, "b"), "");
    assert_eq!(string_field(&object, "missing"), "");
  }

  #[test]
  fn number_field_returns_value_or_zero() {
    let object = json!({ "a": 2.5, "b": "x" }).as_object().unwrap().clone();
    assert_eq!(number_field(&object, "a"), 2.5);
    assert_eq!(number_field(&object, "b"), 0.0);
    assert_eq!(number_field(&object, "missing"), 0.0);
  }
}
