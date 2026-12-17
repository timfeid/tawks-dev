//! Photo uploads: `InputType::Photo`. The picture goes up to Tawks on its own
//! and the input sends back where it landed, so the only thing checked here is
//! that the address is one Tawks itself handed out for a form photo.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Value, json};

use crate::select::{page_keys, places, to_value, value_at};
use crate::{NodeCondition, ui};

/// The first renderer that draws a `Photo` input.
pub const PHOTO_RENDERER: u32 = 5;

/// Where uploaded form photos are kept, under the CDN's root.
pub const PHOTO_FOLDER: &str = "form-photos";

struct PhotoInput<'a> {
    id: &'a str,
    required: bool,
    photo: &'a Value,
}

fn photo_of(input: &Value) -> Option<&Value> {
    input.get("input")?.get("type")?.get("Photo")
}

fn photo_inputs<'a>(value: &'a Value, found: &mut Vec<PhotoInput<'a>>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| photo_inputs(item, found)),
        Value::Object(map) => {
            if let Some(input) = map.get("Input") {
                if let (Some(id), Some(photo)) =
                    (input.get("id").and_then(Value::as_str), photo_of(input))
                {
                    found.push(PhotoInput {
                        id,
                        required: input["input"]["required"].as_bool().unwrap_or(false),
                        photo,
                    });
                }
            }
            map.values().for_each(|item| photo_inputs(item, found));
        }
        _ => {}
    }
}

fn name_of(input: &PhotoInput) -> String {
    match input
        .photo
        .get("label")
        .and_then(Value::as_str)
        .map(|label| label.trim().trim_end_matches(':').trim_end())
        .filter(|label| !label.is_empty())
    {
        Some(label) => label.to_string(),
        None => "the photo".to_string(),
    }
}

/// Whether `url` is a form photo stored under `cdn_base`.
pub fn is_form_photo(url: &str, cdn_base: &str) -> bool {
    let prefix = format!("{}/{PHOTO_FOLDER}/", cdn_base.trim_end_matches('/'));
    let Some(rest) = url.strip_prefix(&prefix) else {
        return false;
    };
    !rest.is_empty()
        && rest.len() <= 200
        && rest
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.'))
        && rest
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'/'))
}

fn settle(input: &PhotoInput, given: &Value, cdn_base: &str) -> Result<(), String> {
    let blank = given.is_null() || given.as_str().is_some_and(|text| text.trim().is_empty());
    if blank {
        return if input.required {
            Err(format!("Add a photo for {}.", name_of(input)))
        } else {
            Ok(())
        };
    }
    if given
        .as_str()
        .is_some_and(|url| is_form_photo(url, cdn_base))
    {
        Ok(())
    } else {
        Err(format!(
            "That photo for {} did not upload. Pick it again.",
            name_of(input)
        ))
    }
}

/// Checks what a client sent for the photo inputs on these nodes. A blank
/// optional one is let through; anything else has to be a form photo under
/// `cdn_base`, so a page never shows a picture from somewhere else.
pub fn check_submitted(
    nodes: &Value,
    inputs: &mut HashMap<String, Value>,
    cdn_base: &str,
) -> Result<(), String> {
    if inputs.is_empty() {
        return Ok(());
    }
    let mut found = Vec::new();
    photo_inputs(nodes, &mut found);
    if found.is_empty() {
        return Ok(());
    }
    let mut ids = HashSet::new();
    let mut carried = HashSet::new();
    page_keys(nodes, &mut ids, &mut carried);

    let mut grouped: BTreeMap<&str, Vec<&PhotoInput>> = BTreeMap::new();
    for input in &found {
        grouped.entry(input.id).or_default().push(input);
    }
    for (id, group) in grouped {
        for path in places(id, inputs, &ids, &carried) {
            let Some(at) = value_at(inputs, &path) else {
                continue;
            };
            let mut settled = group.iter().map(|input| settle(input, at, cdn_base));
            let first = settled.next().unwrap_or(Ok(()));
            if let Err(refusal) = first {
                settled.find_map(Result::ok).ok_or(refusal)?;
            }
        }
    }
    Ok(())
}

fn current_gate() -> NodeCondition {
    ui::renderer_at_least(PHOTO_RENDERER)
}

fn older_gate() -> NodeCondition {
    NodeCondition::Not(Box::new(current_gate()))
}

/// Whether `display` is one half of a photo input's stand-in pair.
pub(crate) fn is_gate(display: &Value) -> bool {
    let Some(condition) = display
        .get("type")
        .and_then(|kind| kind.get("Condition"))
        .and_then(|condition| condition.get("condition"))
    else {
        return false;
    };
    [current_gate(), older_gate()]
        .iter()
        .any(|gate| serde_json::to_value(gate).is_ok_and(|gate| gate == *condition))
}

/// An older build has no way to pick a file, so it says to update instead.
fn stand_in(display: &Value) -> Option<Vec<Value>> {
    let input = display.get("type")?.get("Input")?;
    photo_of(input)?;
    let current: crate::WorkflowDisplay = serde_json::from_value(display.clone()).ok()?;
    let note = json!({ "type": { "Input": {
        "id": input.get("id")?.as_str()?,
        "input": {
            "readonly": null,
            "type": { "Display": { "content": "Update Tawks to add a photo." } },
            "default_value": null,
            "required": false,
            "on_change_action": null,
        }
    }}});
    let note: crate::WorkflowDisplay = serde_json::from_value(note).ok()?;
    Some(vec![
        to_value(ui::when(current_gate(), vec![current])),
        to_value(ui::when(older_gate(), vec![note])),
    ])
}

/// Gives every photo input in a definition what older builds need.
pub(crate) fn add_stand_ins(value: &mut Value) {
    match value {
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for mut item in std::mem::take(items) {
                if is_gate(&item) {
                    out.push(item);
                } else if let Some(replacement) = stand_in(&item) {
                    out.extend(replacement);
                } else {
                    add_stand_ins(&mut item);
                    out.push(item);
                }
            }
            *items = out;
        }
        Value::Object(map) => map.values_mut().for_each(add_stand_ins),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::condition::eval_condition;
    use crate::select::add_old_client_stand_ins;

    const CDN: &str = "https://cdn.tawks.app";

    fn photo_input(required: bool) -> Value {
        json!({ "type": { "Input": { "id": "save_recipe.photo", "input": {
            "readonly": null, "default_value": null, "required": required, "on_change_action": null,
            "type": { "Photo": { "label": "Photo of the dish" } }
        }}}})
    }

    fn press(nodes: &Value, sent: Value) -> Result<(), String> {
        let mut inputs: HashMap<String, Value> =
            serde_json::from_value(json!({ "save_recipe": { "photo": sent } })).unwrap();
        check_submitted(nodes, &mut inputs, CDN)
    }

    #[test]
    fn only_a_form_photo_from_tawks_goes_through() {
        let nodes = json!([photo_input(false)]);
        assert!(
            press(
                &nodes,
                json!("https://cdn.tawks.app/form-photos/u1/a-b.jpg")
            )
            .is_ok()
        );
        assert!(press(&nodes, json!("")).is_ok());
        assert!(press(&nodes, Value::Null).is_ok());
        let refusal = "That photo for Photo of the dish did not upload. Pick it again.";
        for bad in [
            json!("https://evil.example/x.jpg"),
            json!("https://cdn.tawks.app/avatars/u1/a.jpg"),
            json!("https://cdn.tawks.app/form-photos/"),
            json!("https://cdn.tawks.app/form-photos/../avatars/a.jpg"),
            json!("https://cdn.tawks.app/form-photos/u1/a.jpg?x=<b>"),
            json!("https://cdn.tawks.app.evil.example/form-photos/a.jpg"),
            json!({ "$gt": "" }),
            json!(["https://cdn.tawks.app/form-photos/u1/a.jpg"]),
        ] {
            assert_eq!(press(&nodes, bad.clone()).unwrap_err(), refusal, "{bad}");
        }
    }

    #[test]
    fn a_required_photo_has_to_be_there() {
        let nodes = json!([photo_input(true)]);
        assert_eq!(
            press(&nodes, json!(" ")).unwrap_err(),
            "Add a photo for Photo of the dish."
        );
    }

    #[test]
    fn older_builds_are_told_to_update() {
        let mut page = json!({ "content": [photo_input(true)] });
        add_old_client_stand_ins(&mut page);
        let content = page["content"].as_array().unwrap();
        assert_eq!(content.len(), 2);
        let shown = |index: usize, renderer: u32| -> bool {
            let condition: NodeCondition =
                serde_json::from_value(content[index]["type"]["Condition"]["condition"].clone())
                    .unwrap();
            let responses =
                HashMap::from([("$client".to_string(), json!({ "renderer": renderer }))]);
            eval_condition(&condition, &responses, &HashMap::new())
        };
        assert!(shown(0, PHOTO_RENDERER));
        assert!(!shown(0, PHOTO_RENDERER - 1));
        assert!(shown(1, PHOTO_RENDERER - 1));
        assert!(!shown(1, PHOTO_RENDERER));
        let note = &content[1]["type"]["Condition"]["content"][0]["type"]["Input"];
        assert_eq!(note["id"], "save_recipe.photo");
        assert_eq!(note["input"]["required"], false);

        let again = page.clone();
        add_old_client_stand_ins(&mut page);
        assert_eq!(page, again);
    }

    #[test]
    fn a_photo_names_the_field_its_words_go_in_only_when_it_reads_them() {
        let reading = crate::builder::InputTypeBuilder::photo_reading_into(
            "Recipe card",
            "save_recipe.steps",
        );
        assert_eq!(
            serde_json::to_value(&reading).unwrap(),
            json!({ "Photo": { "label": "Recipe card", "read_into": "save_recipe.steps" } })
        );
        let plain = crate::builder::InputTypeBuilder::photo("Dish");
        assert_eq!(
            serde_json::to_value(&plain).unwrap(),
            json!({ "Photo": { "label": "Dish" } })
        );
        let older: crate::InputType =
            serde_json::from_value(json!({ "Photo": { "label": "Dish" } })).unwrap();
        assert!(matches!(
            older,
            crate::InputType::Photo { read_into: None, .. }
        ));
    }
}
