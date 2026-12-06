//! The A2UI binding, the counterpart of `@horizonloop/a2ui`'s `a2ui.tsx`: the engine's surfaces become [`El`] trees
//! of catalog names and resolved props for the views; the user's input goes back as data model writes and actions.

use std::collections::HashMap;

use horizon_a2ui_core::catalog::{ComponentDef, RefStep, reference_values};
use horizon_a2ui_core::data_model;
use horizon_a2ui_core::eval::Scope;
use horizon_a2ui_core::processor::{MessageProcessor, Surface};
use horizon_a2ui_core::resolve::{expand_children, instance_key, is_action};
use horizon_a2ui_core::serde_json::{Map, Value};
use horizon_a2ui_core::{Catalog, ValidationConfig};
use horizon_tui::views::El;

/// Where each instance of a surface sits: instance key → (component id, scope).
pub type Instances = HashMap<String, (String, Scope)>;

/// The processor this renderer applies messages with: the Basic and HorizonUI catalogs, strict validation.
pub fn processor() -> MessageProcessor {
    MessageProcessor::new([Catalog::basic(), Catalog::horizon()]).with_validation(ValidationConfig::STRICT)
}

/// The surface's element tree from `root`, and where each instance sits.
pub fn tree(processor: &MessageProcessor, surface: &Surface) -> Option<(El, Instances)> {
    if !surface.has_root() {
        return None;
    }
    let mut instances = Instances::new();
    let el = build(processor, surface, "root", &Scope::root(), &mut Vec::new(), &mut instances);
    Some((el, instances))
}

fn build(
    processor: &MessageProcessor,
    surface: &Surface,
    id: &str,
    scope: &Scope,
    path: &mut Vec<String>,
    instances: &mut Instances,
) -> El {
    let key = instance_key(id, scope);
    instances.insert(key.clone(), (id.to_owned(), scope.clone()));
    let mut el = El { key, id: id.to_owned(), ..Default::default() };
    let Some(component) = surface.component(id) else {
        el.name = "Missing".into();
        return el;
    };
    el.name = component.get("component").and_then(Value::as_str).unwrap_or_default().to_owned();
    if path.iter().any(|seen| seen == id) || path.len() > processor.validation().max_depth {
        el.name = "Missing".into();
        return el;
    }
    let resolved = processor.resolve(surface, id, scope).unwrap_or_default();
    el.props = resolved.props;
    for (k, v) in component {
        if let Some(p) = v.get("@path").and_then(Value::as_str) {
            el.bindings.insert(k.clone(), Value::String(data_model::resolve(&scope.path, p)));
        }
        if is_action(v) {
            el.actions.push(k.clone());
        }
    }
    let Some(def) = processor.component_def(surface, component) else { return el };
    let env = processor.env(surface);
    let raw = Value::Object(component.clone());
    path.push(id.to_owned());
    for reference in &def.refs {
        let Some(RefStep::Key(slot)) = reference.steps.first() else { continue };
        let single = ComponentDef { refs: vec![reference.clone()], ..def.clone() };
        let kids: Vec<El> = reference_values(&single, &raw)
            .into_iter()
            .flat_map(|list| expand_children(&env, list, scope))
            .map(|(child, child_scope)| build(processor, surface, &child, &child_scope, path, instances))
            .collect();
        match el.slots.iter_mut().find(|(k, _)| k == slot) {
            Some((_, v)) => v.extend(kids),
            None => el.slots.push((slot.clone(), kids)),
        }
    }
    path.pop();
    el
}

/// A JSON object from pairs.
pub fn obj(pairs: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    Value::Object(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect::<Map<_, _>>())
}

/// `{"version": "1.0", <name>: body}`.
pub fn line(name: &'static str, body: Value) -> String {
    obj([("version", Value::String("1.0".into())), (name, body)]).to_string()
}
