//! A2UI 1.0 server-side macros in Rust, modeled on the Python SDK's
//! `@macro` / `MacroExpander` (a2ui-agent-sdk 0.12.1).
//!
//! A macro is published to the model as a component of an inference-only
//! sidecar catalog (`https://a2ui.org/catalogs/macros`), so the model writes one
//! line such as `root = RateCard("USD", "EUR", 250)`. After compilation,
//! [`MacroExpander::expand`] replaces each macro component with the catalog
//! components its Rust function builds, with ids `<instance>__<name>_<n>`, and
//! the sidecar never reaches the renderer.
//!
//! A2UI 1.0 writes the component envelope mixins with an `@` prefix
//! (`@catalogId`, `@metadata`, `@accessibility`, `@checks`). The expander reads
//! them from a macro instance, falling back to the legacy bare key unless the
//! macro declares a parameter of that name, and copies `@accessibility`,
//! `@checks` and `@metadata` onto the expanded root.

use super::ExpressError;
use super::catalog::{Catalog, ENVELOPE_MIXIN_NAMES};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};

pub const MACRO_CATALOG_ID: &str = "https://a2ui.org/catalogs/macros";

/// A component tree a macro returns. Child slots hold nested trees.
#[derive(Debug, Clone)]
pub struct UiNode {
    pub component: String,
    pub catalog_id: String,
    pub props: Vec<(String, Prop)>,
}

#[derive(Debug, Clone)]
pub enum Prop {
    Value(Value),
    Child(Box<UiNode>),
    Children(Vec<UiNode>),
}

impl UiNode {
    pub fn new(component: &str, catalog_id: &str) -> Self {
        Self {
            component: component.into(),
            catalog_id: catalog_id.into(),
            props: Vec::new(),
        }
    }
    pub fn prop(mut self, k: &str, v: impl Into<Value>) -> Self {
        self.props.push((k.into(), Prop::Value(v.into())));
        self
    }
    pub fn child(mut self, k: &str, c: UiNode) -> Self {
        self.props.push((k.into(), Prop::Child(Box::new(c))));
        self
    }
    pub fn children(mut self, k: &str, cs: Vec<UiNode>) -> Self {
        self.props.push((k.into(), Prop::Children(cs)));
        self
    }
}

/// A static macro parameter (the model passes a literal).
#[derive(Debug, Clone)]
pub struct MacroParam {
    pub name: &'static str,
    /// JSON Schema type: "string", "number" or "integer".
    pub json_type: &'static str,
    pub description: &'static str,
    pub required: bool,
}

pub type MacroFn = fn(&Map<String, Value>) -> Result<UiNode, String>;

#[derive(Clone)]
pub struct Macro {
    pub name: &'static str,
    pub description: &'static str,
    pub params: Vec<MacroParam>,
    pub expand: MacroFn,
}

pub struct MacroExpander {
    macros: Vec<Macro>,
}

impl MacroExpander {
    pub fn new(macros: Vec<Macro>) -> Self {
        Self { macros }
    }

    /// The sidecar catalog that makes the macros visible to the compiler and prompt.
    pub fn sidecar_catalog(&self) -> Catalog {
        let mut components = Map::new();
        let mut any = Vec::new();
        for m in &self.macros {
            let mut props = Map::new();
            props.insert("component".into(), json!({"const": m.name}));
            let mut required = vec![json!("component")];
            for p in &m.params {
                props.insert(
                    p.name.into(),
                    json!({"type": p.json_type, "description": p.description}),
                );
                if p.required {
                    required.push(json!(p.name));
                }
            }
            components.insert(
                m.name.into(),
                json!({"type": "object", "description": m.description,
                       "properties": props, "required": required}),
            );
            any.push(json!({"$ref": format!("#/components/{}", m.name)}));
        }
        let doc = json!({
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "catalogId": MACRO_CATALOG_ID,
            "protocolVersion": "1.0",
            "components": components,
            "$defs": {"anyComponent": {"oneOf": any, "discriminator": {"propertyName": "component"}},
                      "anyFunction": {"not": {}}}
        });
        Catalog::from_json(&doc).expect("macro sidecar catalog")
    }

    /// Expands every macro component in the messages into catalog components.
    pub fn expand(&self, messages: Vec<Value>) -> Result<Vec<Value>, ExpressError> {
        let by_name: HashMap<&str, &Macro> = self.macros.iter().map(|m| (m.name, m)).collect();
        let mut out = Vec::with_capacity(messages.len());
        for mut msg in messages {
            for op in ["createSurface", "updateComponents"] {
                if let Some(Value::Array(comps)) =
                    msg.get_mut(op).and_then(|b| b.get_mut("components"))
                {
                    let mut expanded = Vec::with_capacity(comps.len());
                    for comp in comps.drain(..) {
                        let name = comp["component"].as_str().unwrap_or_default().to_string();
                        let Some(m) = by_name.get(name.as_str()) else {
                            expanded.push(comp);
                            continue;
                        };
                        let declared: Vec<&str> = m.params.iter().map(|p| p.name).collect();
                        let cat = instance_envelope(&comp, "catalogId", &declared);
                        match cat {
                            Some(c) if c.as_str() != Some(MACRO_CATALOG_ID) => expanded.push(comp),
                            _ => {
                                let id = comp["id"].as_str().unwrap_or("root").to_string();
                                let args: Map<String, Value> = comp
                                    .as_object()
                                    .unwrap()
                                    .iter()
                                    .filter(|(k, _)| {
                                        !(k.as_str() == "id"
                                            || k.as_str() == "component"
                                            || is_envelope_key(k, &declared))
                                    })
                                    .map(|(k, v)| (k.clone(), v.clone()))
                                    .collect();
                                let tree = (m.expand)(&args).map_err(|e| {
                                    ExpressError::Validation(format!(
                                        "Macro {name}({id}) failed: {e}"
                                    ))
                                })?;
                                let start = expanded.len();
                                flatten(&tree, &id, &id, &mut HashMap::new(), &mut expanded);
                                if let Some(root) = expanded[start..]
                                    .iter_mut()
                                    .find(|c| c["id"].as_str() == Some(id.as_str()))
                                    .and_then(|c| c.as_object_mut())
                                {
                                    apply_envelope_fields(&comp, root, &declared);
                                }
                            }
                        }
                    }
                    *comps = expanded;
                }
            }
            out.push(msg);
        }
        Ok(out)
    }
}

/// Reads an envelope mixin from a macro instance: `@<name>` wins, and the bare
/// key is the legacy fallback unless the macro declares a parameter of that name.
fn instance_envelope<'a>(comp: &'a Value, name: &str, declared: &[&str]) -> Option<&'a Value> {
    if let Some(v) = comp.get(format!("@{name}")) {
        return Some(v).filter(|v| !v.is_null());
    }
    if declared.contains(&name) {
        return None;
    }
    comp.get(name).filter(|v| !v.is_null())
}

/// Whether a component key holds an envelope mixin rather than a parameter.
fn is_envelope_key(key: &str, declared: &[&str]) -> bool {
    if let Some(bare) = key.strip_prefix('@') {
        return ENVELOPE_MIXIN_NAMES.contains(&bare);
    }
    ENVELOPE_MIXIN_NAMES.contains(&key) && !declared.contains(&key)
}

/// Copies the instance's `@accessibility`, `@checks` and `@metadata` onto the
/// expanded root: maps merge (instance wins, `extensions` merged one level
/// down), check lists append. `@catalogId` names the macro catalog, so it is
/// never copied.
fn apply_envelope_fields(comp: &Value, root: &mut Map<String, Value>, declared: &[&str]) {
    if let Some(a11y) = instance_envelope(comp, "accessibility", declared) {
        match (root.get_mut("@accessibility"), a11y) {
            (Some(Value::Object(dst)), Value::Object(src)) => dst.extend(src.clone()),
            _ => {
                root.insert("@accessibility".into(), a11y.clone());
            }
        }
    }
    if let Some(checks) = instance_envelope(comp, "checks", declared) {
        match (root.get_mut("@checks"), checks) {
            (Some(Value::Array(dst)), Value::Array(src)) => dst.extend(src.iter().cloned()),
            _ => {
                root.insert("@checks".into(), checks.clone());
            }
        }
    }
    if let Some(meta) = instance_envelope(comp, "metadata", declared) {
        match (root.get_mut("@metadata"), meta) {
            (Some(Value::Object(dst)), Value::Object(src)) => {
                let merged_ext = match (dst.get("extensions"), src.get("extensions")) {
                    (Some(Value::Object(a)), Some(Value::Object(b))) => {
                        let mut e = a.clone();
                        e.extend(b.clone());
                        Some(Value::Object(e))
                    }
                    _ => None,
                };
                dst.extend(src.clone());
                if let Some(e) = merged_ext {
                    dst.insert("extensions".into(), e);
                }
            }
            _ => {
                root.insert("@metadata".into(), meta.clone());
            }
        }
    }
}

/// Post-order flattening: children first, the macro's root takes `id`.
fn flatten(
    node: &UiNode,
    id: &str,
    instance: &str,
    counters: &mut HashMap<String, usize>,
    out: &mut Vec<Value>,
) {
    let mut obj = Map::new();
    let child_id = |n: &UiNode, counters: &mut HashMap<String, usize>| {
        let key = n.component.to_lowercase();
        let c = counters.entry(key.clone()).or_insert(0);
        *c += 1;
        format!("{instance}__{key}_{c}")
    };
    let mut pending: Vec<(String, Value)> = Vec::new();
    for (k, p) in &node.props {
        match p {
            Prop::Value(v) => pending.push((k.clone(), v.clone())),
            Prop::Child(c) => {
                let cid = child_id(c, counters);
                flatten(c, &cid, instance, counters, out);
                pending.push((k.clone(), json!(cid)));
            }
            Prop::Children(cs) => {
                let mut ids = Vec::new();
                for c in cs {
                    let cid = child_id(c, counters);
                    flatten(c, &cid, instance, counters, out);
                    ids.push(json!(cid));
                }
                pending.push((k.clone(), Value::Array(ids)));
            }
        }
    }
    obj.insert("id".into(), json!(id));
    obj.insert("component".into(), json!(node.component));
    obj.insert("@catalogId".into(), json!(node.catalog_id));
    for (k, v) in pending {
        obj.insert(k, v);
    }
    out.push(Value::Object(obj));
}

/// Checks expanded messages against the catalogs the renderer implements:
/// every component is declared by the catalog it names, carries its required
/// properties and only declared ones, and every child id it names exists.
pub fn check_transport(messages: &[Value], catalogs: &[Catalog]) -> Result<(), ExpressError> {
    let err = |m: String| ExpressError::Validation(m);
    for msg in messages {
        for op in ["createSurface", "updateComponents"] {
            let Some(comps) = msg
                .get(op)
                .and_then(|b| b.get("components"))
                .and_then(|c| c.as_array())
            else {
                continue;
            };
            let ids: HashSet<&str> = comps.iter().filter_map(|c| c["id"].as_str()).collect();
            for c in comps {
                let name = c["component"].as_str().unwrap_or_default();
                let custom = |cat: &Catalog, k: &str| {
                    cat.custom_envelope(name).is_some_and(|s| s.contains(k))
                };
                // `@catalogId` wins; a bare `catalogId` is the legacy key.
                let named = c
                    .get("@catalogId")
                    .or_else(|| c.get("catalogId"))
                    .and_then(|v| v.as_str());
                let cat = match named {
                    Some(id) => catalogs.iter().find(|k| k.catalog_id == id),
                    None if catalogs.len() == 1 => catalogs.first(),
                    None => None,
                }
                .ok_or_else(|| {
                    err(format!(
                        "Component '{name}' names no catalog the renderer implements."
                    ))
                })?;
                if !cat.defines_component(name) {
                    return Err(err(format!(
                        "Catalog '{}' does not define '{name}'.",
                        cat.catalog_id
                    )));
                }
                let props = cat.component_properties(name);
                for req in cat.component_required(name) {
                    if req != "component"
                        && req != "checks"
                        && req != "@checks"
                        && c.get(req).is_none()
                    {
                        return Err(err(format!(
                            "Component '{name}' is missing required '{req}'."
                        )));
                    }
                }
                for (k, v) in c.as_object().unwrap() {
                    if k == "id" || k == "component" {
                        continue;
                    }
                    if let Some(bare) = k.strip_prefix('@') {
                        if ENVELOPE_MIXIN_NAMES.contains(&bare) {
                            continue;
                        }
                    } else if ENVELOPE_MIXIN_NAMES.contains(&k.as_str()) && !custom(cat, k) {
                        continue;
                    }
                    if !props.iter().any(|p| p == k) {
                        return Err(err(format!(
                            "Component '{name}' has undeclared property '{k}'."
                        )));
                    }
                    if k == "child"
                        && let Some(r) = v.as_str()
                        && !ids.contains(r)
                    {
                        return Err(err(format!(
                            "Component '{name}' child '{r}' does not exist."
                        )));
                    }
                    if k == "children"
                        && let Some(list) = v.as_array()
                    {
                        for r in list.iter().filter_map(|r| r.as_str()) {
                            if !ids.contains(r) {
                                return Err(err(format!(
                                    "Component '{name}' child '{r}' does not exist."
                                )));
                            }
                        }
                    }
                }
            }
        }
    }
    Ok(())
}
