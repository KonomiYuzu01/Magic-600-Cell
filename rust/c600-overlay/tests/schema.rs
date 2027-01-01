//! The published JSON schema matches the reader's fields and validates whole valid and invalid overlay documents.

mod common;

use c600_kernel::json::{self, Value};
use c600_overlay::form::{BINDING_FIELDS, CONTEXTS, FILE_OPTIONAL_FIELDS, LAYOUT_FIELDS, THEME_FIELDS, TOOL_FIELDS};
use c600_overlay::{Overlay, FORMAT, VERSION};
use common::WITH_TOOL as FULL;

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

fn number_value(value: &Value) -> Option<f64> {
    match value {
        Value::Int(n) => Some(*n as f64),
        Value::Number(lexeme) => lexeme.parse().ok().filter(|n: &f64| n.is_finite()),
        _ => None,
    }
}

fn matches_schema_pattern(pattern: &str, text: &str) -> bool {
    match pattern {
        r"^[^\u0000-\u001f\u007f-\u009f]*$" => !text.chars().any(char::is_control),
        r"^[a-z0-9_-]+$" => {
            !text.is_empty() && text.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
        }
        r"^[0-9a-f]{64}$" => text.len() == 64 && text.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')),
        other => panic!("unsupported schema pattern in validator: {other}"),
    }
}

/// Validates `instance` against Draft 2020-12 `node` with `$defs` from `root`.
fn validate(root: &Value, node: &Value, instance: &Value, path: &str) -> Result<(), String> {
    let supported = [
        "$schema",
        "title",
        "description",
        "$defs",
        "$ref",
        "const",
        "enum",
        "oneOf",
        "type",
        "minLength",
        "maxLength",
        "pattern",
        "minimum",
        "maximum",
        "minItems",
        "prefixItems",
        "items",
        "required",
        "properties",
        "additionalProperties",
    ];
    if let Value::Object(map) = node {
        for key in map.keys() {
            assert!(supported.contains(&key.as_str()), "unsupported schema keyword at {path}: {key}");
        }
    }
    if let Some(reference) = node.get("$ref").and_then(Value::as_str) {
        let def = reference
            .strip_prefix("#/$defs/")
            .unwrap_or_else(|| panic!("unsupported $ref: {reference}"));
        let target = at(root, &["$defs", def]);
        validate(root, target, instance, path)?;
    }
    if let Some(expected) = node.get("const") {
        if instance != expected {
            return Err(format!("{path}: const mismatch"));
        }
    }
    if let Some(allowed) = node.get("enum").and_then(Value::as_array) {
        if !allowed.contains(instance) {
            return Err(format!("{path}: value not in enum"));
        }
    }
    if let Some(one_of) = node.get("oneOf").and_then(Value::as_array) {
        let passed = one_of.iter().filter(|branch| validate(root, branch, instance, path).is_ok()).count();
        if passed != 1 {
            return Err(format!("{path}: expected exactly 1 oneOf branch to match, got {passed}"));
        }
    }
    if let Some(kind) = node.get("type").and_then(Value::as_str) {
        let ok = match kind {
            "object" => matches!(instance, Value::Object(_)),
            "array" => matches!(instance, Value::Array(_)),
            "string" => matches!(instance, Value::String(_)),
            "boolean" => matches!(instance, Value::Bool(_)),
            "integer" => matches!(instance, Value::Int(_)),
            "number" => number_value(instance).is_some(),
            "null" => matches!(instance, Value::Null),
            other => panic!("unsupported schema type: {other}"),
        };
        if !ok {
            return Err(format!("{path}: expected type {kind}"));
        }
    }
    if let Value::String(text) = instance {
        let len = text.chars().count();
        if let Some(min) = node.get("minLength").and_then(Value::as_i64) {
            if (len as i64) < min {
                return Err(format!("{path}: shorter than minLength {min}"));
            }
        }
        if let Some(max) = node.get("maxLength").and_then(Value::as_i64) {
            if (len as i64) > max {
                return Err(format!("{path}: longer than maxLength {max}"));
            }
        }
        if let Some(pattern) = node.get("pattern").and_then(Value::as_str) {
            if !matches_schema_pattern(pattern, text) {
                return Err(format!("{path}: does not match pattern {pattern}"));
            }
        }
    }
    if let Some(num) = number_value(instance) {
        if let Some(min) = node.get("minimum").and_then(number_value) {
            if num < min {
                return Err(format!("{path}: {num} < minimum {min}"));
            }
        }
        if let Some(max) = node.get("maximum").and_then(number_value) {
            if num > max {
                return Err(format!("{path}: {num} > maximum {max}"));
            }
        }
    }
    if let Value::Array(items) = instance {
        if let Some(min) = node.get("minItems").and_then(Value::as_i64) {
            if (items.len() as i64) < min {
                return Err(format!("{path}: fewer than {min} items"));
            }
        }
        let mut prefix_len = 0;
        if let Some(prefix) = node.get("prefixItems").and_then(Value::as_array) {
            prefix_len = prefix.len();
            for (i, (item_schema, item)) in prefix.iter().zip(items.iter()).enumerate() {
                validate(root, item_schema, item, &format!("{path}[{i}]"))?;
            }
        }
        if let Some(item_schema) = node.get("items") {
            for (i, item) in items.iter().enumerate().skip(prefix_len) {
                if item_schema == &Value::Bool(false) {
                    return Err(format!("{path}[{i}]: additional items disallowed"));
                }
                validate(root, item_schema, item, &format!("{path}[{i}]"))?;
            }
        }
    }
    if let Value::Object(map) = instance {
        if let Some(required) = node.get("required").and_then(Value::as_array) {
            for req in required.iter().filter_map(Value::as_str) {
                if !map.contains_key(req) {
                    return Err(format!("{path}: missing required field `{req}`"));
                }
            }
        }
        let props = node.get("properties").and_then(Value::as_object);
        let additional = node.get("additionalProperties");
        for (key, val) in map {
            let child_path = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
            if let Some(prop_schema) = props.and_then(|p| p.get(key)) {
                validate(root, prop_schema, val, &child_path)?;
            } else if let Some(add) = additional {
                if add == &Value::Bool(false) {
                    return Err(format!("{child_path}: additional property disallowed"));
                }
                if matches!(add, Value::Object(_)) {
                    validate(root, add, val, &child_path)?;
                }
            }
        }
    }
    Ok(())
}

#[test]
fn the_schema_has_the_readers_fields_and_required_roots() {
    let schema = json::parse(SCHEMA.as_bytes()).unwrap();
    assert_eq!(fields(&schema), sorted(FILE_OPTIONAL_FIELDS.into_iter().chain(["format", "version"])));
    let root_required = at(&schema, &["required"]).as_array().unwrap();
    assert_eq!(sorted(root_required.iter().filter_map(Value::as_str)), ["format", "version"]);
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

/// K0: where the pair stands is kept as it was said, and an arrangement from before the rooms, which does not say it, is written
/// without it: that is no other word for the main place.
#[test]
fn the_place_of_the_pair_is_kept_as_it_was_said() {
    let schema = json::parse(SCHEMA.as_bytes()).unwrap();
    let with = |pair: &str| {
        format!(
            r#"{{"format": "magic600-overlay", "version": 1, "layouts": [{{"id": "a", "name": "A", "arrangement": {{"docks": {{"left": null, "right": null, "bottom": null}}, "pair": {pair}, "focus": false, "centre": {{"tabs": ["pair"], "active": 0}}}}}}]}}"#
        )
    };
    let read = |pair: &str| {
        let text = with(pair);
        validate(&schema, &schema, &json::parse(text.as_bytes()).unwrap(), "").unwrap();
        Overlay::parse(text.as_bytes()).unwrap()
    };
    let before = read(r#"{"arrangement": "side", "ratio": 0.5}"#);
    let main = read(r#"{"arrangement": "side", "ratio": 0.5, "place": "main"}"#);
    let corner = read(r#"{"arrangement": "side", "ratio": 0.5, "place": "corner"}"#);
    assert!(!before.text().contains("place"));
    for (said, place) in [(&main, r#""place":"main""#), (&corner, r#""place":"corner""#)] {
        assert!(said.text().contains(place) && *said != before);
        assert_eq!(&Overlay::parse(said.text().as_bytes()).unwrap(), said);
    }
    assert!(main != corner);
    let nowhere = with(r#"{"arrangement": "side", "ratio": 0.5, "place": "nowhere"}"#);
    assert!(validate(&schema, &schema, &json::parse(nowhere.as_bytes()).unwrap(), "").is_err());
}

#[test]
fn the_schema_validates_whole_valid_and_invalid_overlay_documents() {
    let schema = json::parse(SCHEMA.as_bytes()).unwrap();

    // Valid whole examples must pass both the schema and Overlay::parse.
    let minimal = r#"{"format": "magic600-overlay", "version": 1}"#;
    let with_prev_null = Overlay::default().text_with_previous(None);
    let with_prev_sha = Overlay::default().text_with_previous(Some(&"a".repeat(64)));
    for (name, text) in [
        ("minimal", minimal.to_owned()),
        ("default", Overlay::default().text()),
        ("with previous null", with_prev_null),
        ("with previous digest", with_prev_sha),
        ("full", FULL.to_owned()),
    ] {
        let doc = json::parse(text.as_bytes()).unwrap();
        validate(&schema, &schema, &doc, "").unwrap_or_else(|e| panic!("valid example `{name}` failed schema: {e}"));
        Overlay::parse(text.as_bytes()).unwrap_or_else(|e| panic!("valid example `{name}` failed parser: {e}"));
    }

    // Invalid whole examples must be rejected by the schema.
    let invalid = [
        ("missing format", r#"{"version": 1}"#),
        ("missing version", r#"{"format": "magic600-overlay"}"#),
        ("wrong version", r#"{"format": "magic600-overlay", "version": 2}"#),
        ("bad previous digest", r#"{"format": "magic600-overlay", "version": 1, "previous": "not-a-digest"}"#),
        ("bad previous type", r#"{"format": "magic600-overlay", "version": 1, "previous": 42}"#),
        ("unknown root field", r#"{"format": "magic600-overlay", "version": 1, "scripts": []}"#),
        ("bad binding context", r#"{"format": "magic600-overlay", "version": 1, "keymap": [{"key": "F8", "context": "anywhere", "command": ""}]}"#),
        ("control char in command", r#"{"format": "magic600-overlay", "version": 1, "keymap": [{"key": "F8", "context": "global", "command": "a\nb"}]}"#),
        ("pair ratio out of range", r#"{"format": "magic600-overlay", "version": 1, "layouts": [{"id": "a", "name": "A", "arrangement": {"docks": {"left": null, "right": null, "bottom": null}, "pair": {"arrangement": "side", "ratio": 0.05}, "focus": false, "centre": {"tabs": ["pair"], "active": 0}}}]}"#),
        ("malformed nested workspace pane", r#"{"format": "magic600-overlay", "version": 1, "layouts": [{"id": "a", "name": "A", "arrangement": {"docks": {"left": null, "right": null, "bottom": null}, "pair": {"arrangement": "side", "ratio": 0.5}, "focus": false, "centre": {"tabs": [], "active": 0}}}]}"#),
        ("colour of 4 items", r#"{"format": "magic600-overlay", "version": 1, "theme": {"colours": {"atlas": {"state.stale": [0.5, 0.1, 80, 1]}}}}"#),
        ("colour out of range", r#"{"format": "magic600-overlay", "version": 1, "theme": {"colours": {"atlas": {"state.stale": [0.5, 0.9, 80]}}}}"#),
        ("short tool digest", r#"{"format": "magic600-overlay", "version": 1, "tools": [{"replaces": "r", "module": "m", "digest": "abcd"}]}"#),
    ];
    for (name, text) in invalid {
        let doc = json::parse(text.as_bytes()).unwrap();
        assert!(validate(&schema, &schema, &doc, "").is_err(), "invalid example `{name}` passed schema");
    }

    // Mutating the schema by removing its root `required` list must fail validation of a versionless document check.
    let mut weakened = schema.clone();
    if let Value::Object(ref mut map) = weakened {
        map.remove("required");
    }
    let missing_version = json::parse(br#"{"format": "magic600-overlay"}"#).unwrap();
    assert!(validate(&weakened, &weakened, &missing_version, "").is_ok());
    assert!(validate(&schema, &schema, &missing_version, "").is_err());
}
