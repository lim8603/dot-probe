//! The standard's own JSON schemas, held against what goes over the wire in tests.

use std::collections::HashMap;
use std::sync::LazyLock;

use jsonschema::Validator;
use serde_json::Value;

macro_rules! schema {
    ($name:literal) => {
        (
            $name,
            include_str!(concat!("../../../../data/vda5050/3.0.1/", $name, ".schema")),
        )
    };
}

static SCHEMAS: LazyLock<HashMap<&'static str, Validator>> = LazyLock::new(|| {
    [
        schema!("connection"),
        schema!("factsheet"),
        schema!("instantActions"),
        schema!("order"),
        schema!("state"),
    ]
    .into_iter()
    .map(|(name, text)| {
        let schema: Value = serde_json::from_str(text).unwrap();
        (name, jsonschema::validator_for(&schema).unwrap())
    })
    .collect()
});

/// Fails the test when `message` is not one of the topic `name`.
pub fn check(name: &str, message: &Value) {
    let wrong: Vec<String> = SCHEMAS[name]
        .iter_errors(message)
        .map(|e| format!("{}: {e}", e.instance_path()))
        .collect();
    assert!(wrong.is_empty(), "{name}: {wrong:#?}\n{message:#}");
}
