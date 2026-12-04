//! Scene documents: a scene's `doc` is either a JSON string or an object. These helpers read and
//! write it in whichever form the scene already uses, as upstream does.

use serde_json::{Map, Value};

/// The scene's document as an object (`JSON.parse(scene.doc)` for the string form).
pub fn parse_doc(scene: &Value) -> Option<Value> {
    match scene.get("doc")? {
        Value::String(text) => serde_json::from_str(text).ok(),
        other => Some(other.clone()),
    }
}

/// `{ ...scene, doc, docBytes }` with `doc` stored in the scene's original form.
pub fn with_doc(scene: &Value, doc: Value) -> Map<String, Value> {
    let text = doc.to_string();
    let mut out = scene.as_object().cloned().unwrap_or_default();
    let as_string = matches!(scene.get("doc"), Some(Value::String(_)));
    out.insert("docBytes".into(), Value::from(text.len()));
    out.insert("doc".into(), if as_string { Value::String(text) } else { doc });
    out
}

fn is_bot(actor: &Value) -> bool {
    actor.pointer("/body/shape").and_then(Value::as_str) == Some("humanoid")
}

/// The humanoid actors of a document.
pub fn bots(doc: &Value) -> Vec<&Value> {
    doc.get("actors")
        .and_then(Value::as_array)
        .map(|actors| actors.iter().filter(|a| is_bot(a)).collect())
        .unwrap_or_default()
}

/// The humanoid actors of a document, mutable.
pub fn bots_mut(doc: &mut Value) -> Vec<&mut Value> {
    doc.get_mut("actors")
        .and_then(Value::as_array_mut)
        .map(|actors| actors.iter_mut().filter(|a| is_bot(a)).collect())
        .unwrap_or_default()
}
