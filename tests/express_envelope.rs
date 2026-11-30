//! The A2UI 1.0 component envelope keys (`@catalogId`, `@metadata`,
//! `@accessibility`, `@checks`), as a2ui-agent-sdk 0.12.x writes and reads them.

use currency_agent::express::macros::{Macro, MacroExpander, MacroParam, UiNode};
use currency_agent::express::{Catalog, Compiler};
use serde_json::{Map, Value, json};

const CAT: &str = "test/envelope";

fn catalog() -> Catalog {
    Catalog::from_json(&json!({
        "catalogId": CAT,
        "protocolVersion": "1.0",
        "components": {
            // Declares its own `checks`, a plain string: an ordinary property.
            "Note": {
                "type": "object",
                "properties": {
                    "component": {"const": "Note"},
                    "text": {"type": "string"},
                    "checks": {"type": "string"}
                },
                "required": ["component", "text", "checks"]
            },
            // Declares the mixin inline as `@checks`: checkable.
            "Field": {
                "type": "object",
                "properties": {
                    "component": {"const": "Field"},
                    "value": {"$ref": "common_types.json#/$defs/DynamicString"},
                    "@checks": {"type": "array"}
                },
                "required": ["component"]
            }
        },
        "functions": {
            "required": {
                "type": "object",
                "properties": {
                    "@call": {"const": "required"},
                    "args": {"type": "object", "properties": {"value": {}}, "required": ["value"]},
                    "returnType": {"const": "boolean"}
                },
                "required": ["@call", "args"]
            }
        }
    }))
    .unwrap()
}

fn compile(src: &str) -> Value {
    let msgs = Compiler::new(vec![catalog()]).compile(src, "main").unwrap();
    msgs[0]["createSurface"]["components"][0].clone()
}

#[test]
fn custom_checks_property_is_an_ordinary_parameter() {
    let c = compile(r#"root = Note("hi", "strict")"#);
    assert_eq!(c["checks"], "strict");
    assert!(c.get("@checks").is_none());
}

#[test]
fn custom_required_checks_property_must_be_given() {
    let err = Compiler::new(vec![catalog()])
        .compile(r#"root = Note("hi")"#, "main")
        .unwrap_err();
    assert!(
        err.to_string()
            .contains("missing required property 'checks'"),
        "{err}"
    );
}

#[test]
fn inline_at_checks_makes_a_component_checkable() {
    let c = compile(r#"root = Field($/x, [?required("Needed")])"#);
    assert_eq!(c["@checks"][0]["message"], "Needed");
    assert!(c.get("checks").is_none());
}

fn demo(_: &Map<String, Value>) -> Result<UiNode, String> {
    Ok(UiNode::new("Text", "basic").prop("text", "x"))
}

fn expander() -> MacroExpander {
    MacroExpander::new(vec![Macro {
        name: "Demo",
        description: "demo",
        params: vec![MacroParam {
            name: "label",
            json_type: "string",
            description: "",
            required: false,
        }],
        expand: demo,
    }])
}

#[test]
fn macro_root_takes_instance_envelope_and_at_catalog_id() {
    let msgs = vec![
        json!({"version": "1.0", "createSurface": {"surfaceId": "main", "components": [{
            "id": "root", "component": "Demo", "@catalogId": "https://a2ui.org/catalogs/macros",
            "label": "l", "@accessibility": {"label": "Demo"}, "checks": [{"message": "legacy"}]
        }]}}),
    ];
    let out = expander().expand(msgs).unwrap();
    let root = &out[0]["createSurface"]["components"][0];
    assert_eq!(root["@catalogId"], "basic");
    assert_eq!(root["@accessibility"], json!({"label": "Demo"}));
    assert_eq!(root["@checks"], json!([{"message": "legacy"}]));
    assert!(root.get("checks").is_none() && root.get("catalogId").is_none());
}

#[test]
fn macro_instance_with_legacy_bare_catalog_id_of_another_catalog_is_kept() {
    let comp = json!({"id": "root", "component": "Demo", "catalogId": "other"});
    let msgs = vec![
        json!({"version": "1.0", "createSurface": {"surfaceId": "main", "components": [comp.clone()]}}),
    ];
    let out = expander().expand(msgs).unwrap();
    assert_eq!(out[0]["createSurface"]["components"][0], comp);
}
