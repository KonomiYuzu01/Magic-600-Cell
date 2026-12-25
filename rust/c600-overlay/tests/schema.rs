//! The published JSON schema and the reader name the same fields.

use c600_kernel::json::{self, Value};
use c600_overlay::form::{BINDING_FIELDS, CONTEXTS, LAYOUT_FIELDS, PARTS, THEME_FIELDS, TOOL_FIELDS};
use c600_overlay::{FORMAT, VERSION};

const SCHEMA: &str = include_str!("../../../schemas/customisation-overlay.schema.json");

fn sorted<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut names: Vec<String> = names.into_iter().map(str::to_owned).collect();
    names.sort();
    names
}

fn at<'a>(mut value: &'a Value, path: &[&str]) -> &'a Value {
    for name in path {
        value = value.get(name).unwrap_or_else(|| panic!("the schema has no {name} of {path:?}"));
    }
    value
}

/// The fields of the object `schema`, which takes no other.
fn fields(schema: &Value) -> Vec<String> {
    assert_eq!(schema.get("additionalProperties"), Some(&Value::Bool(false)));
    sorted(at(schema, &["properties"]).as_object().unwrap().keys().map(String::as_str))
}

#[test]
fn the_schema_has_the_readers_fields_and_no_other() {
    let schema = json::parse(SCHEMA.as_bytes()).unwrap();
    assert_eq!(fields(&schema), sorted(PARTS.into_iter().chain(["format", "version"])));
    assert_eq!(at(&schema, &["properties", "format", "const"]).as_str(), Some(FORMAT));
    assert_eq!(at(&schema, &["properties", "version", "const"]).as_i64(), Some(VERSION));
    let kinds: [(&str, &[&str], usize); 4] = [
        ("layout", &LAYOUT_FIELDS, 3),
        ("binding", &BINDING_FIELDS, 3),
        ("theme", &THEME_FIELDS, 0),
        ("tool", &TOOL_FIELDS, 3),
    ];
    for (name, known, needed) in kinds {
        let kind = at(&schema, &["$defs", name]);
        assert_eq!(fields(kind), sorted(known.iter().copied()), "{name}");
        let required = kind.get("required").and_then(Value::as_array).unwrap_or_default();
        assert_eq!(
            sorted(required.iter().filter_map(Value::as_str)),
            sorted(known[..needed].iter().copied()),
            "{name}"
        );
    }
    let contexts = at(&schema, &["$defs", "binding", "properties", "context", "enum"]).as_array().unwrap();
    assert_eq!(contexts.iter().filter_map(Value::as_str).collect::<Vec<_>>(), CONTEXTS);
}
