use mido_conformance::{protocol_version, schemas, sdk_version};
use serde_json::Value;
use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let output = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("generated"));
    fs::create_dir_all(&output).expect("create output directory");
    let mut typescript = format!("export const MIDO_PROTOCOL_VERSION = {:?};\nexport const MIDO_SDK_VERSION = {:?};\n\nexport type JsonValue = string | number | boolean | null | JsonValue[] | {{ [key: string]: JsonValue }};\n\n", protocol_version(), sdk_version());
    let schema_values = schemas();
    for (name, schema) in &schema_values {
        typescript.push_str(&format!(
            "export type {} = {};\n\n",
            pascal_case(name),
            schema_to_typescript(schema)
        ));
    }
    fs::write(output.join("mido-protocol.ts"), typescript).expect("write TypeScript bindings");
    fs::write(output.join("MidoProtocolVersion.swift"), format!("public enum MidoGeneratedVersion {{\n  public static let protocolVersion = {:?}\n  public static let sdkVersion = {:?}\n}}\n", protocol_version(), sdk_version())).expect("write Swift bindings");
    let schema_dir = output.join("schemas");
    fs::create_dir_all(&schema_dir).expect("create schema directory");
    let mut swift = String::from("import Foundation\n\npublic enum MidoGeneratedSchemas {\n");
    for (name, schema) in schemas() {
        let serialized = serde_json::to_string(&schema).expect("serialize schema");
        fs::write(
            schema_dir.join(format!("{name}.json")),
            serde_json::to_vec_pretty(&schema).expect("serialize schema"),
        )
        .expect("write schema");
        swift.push_str(&format!("  public static let {name} = {:?}\n", serialized));
    }
    swift.push_str("}\n");
    fs::write(output.join("MidoProtocolSchemas.swift"), swift)
        .expect("write Swift schema bindings");
}

fn pascal_case(value: &str) -> String {
    value
        .split(['_', '-'])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

fn schema_to_typescript(schema: &Value) -> String {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        return reference
            .rsplit('/')
            .next()
            .map(pascal_case)
            .unwrap_or_else(|| "JsonValue".into());
    }
    if let Some(one_of) = schema.get("oneOf").and_then(Value::as_array) {
        return one_of
            .iter()
            .map(schema_to_typescript)
            .collect::<Vec<_>>()
            .join(" | ");
    }
    if let Some(any_of) = schema.get("anyOf").and_then(Value::as_array) {
        return any_of
            .iter()
            .map(schema_to_typescript)
            .collect::<Vec<_>>()
            .join(" | ");
    }
    if let Some(all_of) = schema.get("allOf").and_then(Value::as_array) {
        return all_of
            .iter()
            .map(schema_to_typescript)
            .collect::<Vec<_>>()
            .join(" & ");
    }
    if let Some(constant) = schema.get("const") {
        return match constant {
            Value::String(value) => format!("{:?}", value),
            _ => constant.to_string(),
        };
    }
    if let Some(enumeration) = schema.get("enum").and_then(Value::as_array) {
        return enumeration
            .iter()
            .map(|value| match value {
                Value::String(value) => format!("{:?}", value),
                _ => value.to_string(),
            })
            .collect::<Vec<_>>()
            .join(" | ");
    }
    match schema.get("type").and_then(Value::as_str) {
        Some("string") => "string".into(),
        Some("number") | Some("integer") => "number".into(),
        Some("boolean") => "boolean".into(),
        Some("array") => format!(
            "Array<{}>",
            schema
                .get("items")
                .map(schema_to_typescript)
                .unwrap_or_else(|| "JsonValue".into())
        ),
        Some("object") => {
            let required = schema
                .get("required")
                .and_then(Value::as_array)
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<std::collections::HashSet<_>>()
                })
                .unwrap_or_default();
            let mut fields = Vec::new();
            if let Some(properties) = schema.get("properties").and_then(Value::as_object) {
                for (key, value) in properties {
                    fields.push(format!(
                        "  {}{}: {};",
                        key,
                        if required.contains(key.as_str()) {
                            ""
                        } else {
                            "?"
                        },
                        schema_to_typescript(value)
                    ));
                }
            }
            if schema.get("additionalProperties").and_then(Value::as_bool) == Some(true) {
                fields.push("  [key: string]: JsonValue;".into());
            }
            format!("{{\n{}\n}}", fields.join("\n"))
        }
        _ => "JsonValue".into(),
    }
}
