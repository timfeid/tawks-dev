//! Day pickers: `InputType::Date`. What a client submits for one is checked
//! here: a real day, written `YYYY-MM-DD`, inside the input's `min` and `max`.
//! Desktop builds that bundle an older renderer get a text box that is held to
//! the same rules, since the server can't tell who is asking.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde_json::{Value, json};

use crate::select::{fill, page_keys, places, to_value, value_at};
use crate::{NodeCondition, ui};

/// The first renderer that draws a `Date` input.
pub const DATE_RENDERER: u32 = 4;

const MAX_OFFSET_DAYS: i64 = 36_500;

/// A day as a workflow writes it: a fixed one, or one counted from today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Day {
    On(NaiveDate),
    FromToday(i64),
}

fn fixed_day(text: &str) -> Option<NaiveDate> {
    let mut parts = text.trim().split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    let digits = |part: &str, most: usize| {
        !part.is_empty() && part.len() <= most && part.bytes().all(|byte| byte.is_ascii_digit())
    };
    if parts.next().is_some() || year.len() != 4 || !digits(year, 4) {
        return None;
    }
    if !digits(month, 2) || !digits(day, 2) {
        return None;
    }
    NaiveDate::from_ymd_opt(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?)
}

/// Reads `YYYY-MM-DD`, `today`, `today+7` or `today-30`.
pub fn parse_day(text: &str) -> Option<Day> {
    let text = text.trim();
    let Some(rest) = text
        .get(..5)
        .filter(|head| head.eq_ignore_ascii_case("today"))
        .map(|_| text[5..].trim())
    else {
        return fixed_day(text).map(Day::On);
    };
    if rest.is_empty() {
        return Some(Day::FromToday(0));
    }
    let sign = match rest.as_bytes()[0] {
        b'+' => 1,
        b'-' => -1,
        _ => return None,
    };
    let count = rest[1..].trim();
    if count.is_empty() || !count.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let days: i64 = count.parse().ok()?;
    (days <= MAX_OFFSET_DAYS).then_some(Day::FromToday(sign * days))
}

pub fn iso(day: NaiveDate) -> String {
    day.format("%Y-%m-%d").to_string()
}

fn spoken(day: NaiveDate) -> String {
    day.format("%b %-d, %Y").to_string()
}

/// Today somewhere on Earth: the earliest and latest day it can be right now.
/// A bound counted from today is the viewer's own day, which the server
/// can't know, so it allows whichever of these lets the day through.
fn todays(now: DateTime<Utc>) -> (NaiveDate, NaiveDate) {
    (
        (now - Duration::hours(12)).date_naive(),
        (now + Duration::hours(14)).date_naive(),
    )
}

struct DateInput<'a> {
    id: &'a str,
    required: bool,
    date: &'a Value,
}

fn date_of(input: &Value) -> Option<&Value> {
    input.get("input")?.get("type")?.get("Date")
}

fn date_inputs<'a>(value: &'a Value, found: &mut Vec<DateInput<'a>>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| date_inputs(item, found)),
        Value::Object(map) => {
            if let Some(input) = map.get("Input") {
                if let (Some(id), Some(date)) =
                    (input.get("id").and_then(Value::as_str), date_of(input))
                {
                    found.push(DateInput {
                        id,
                        required: input["input"]["required"].as_bool().unwrap_or(false),
                        date,
                    });
                }
            }
            map.values().for_each(|item| date_inputs(item, found));
        }
        _ => {}
    }
}

fn name_of(input: &DateInput) -> String {
    match input
        .date
        .get("label")
        .and_then(Value::as_str)
        .map(|label| label.trim().trim_end_matches(':').trim_end())
        .filter(|label| !label.is_empty())
    {
        Some(label) => label.to_string(),
        None => input
            .id
            .rsplit('.')
            .next()
            .unwrap_or(input.id)
            .replace('_', " "),
    }
}

fn bound(input: &DateInput, key: &str, responses: &HashMap<String, Value>) -> Option<Day> {
    parse_day(&fill(input.date.get(key)?.as_str()?, responses))
}

/// The stored value of what was sent, or why it can't stand. A refusal never
/// repeats what was sent: only a plain sentence reaches the person, and a
/// slash or a lower-case start would cost them the whole message.
fn settle(
    input: &DateInput,
    given: &Value,
    responses: &HashMap<String, Value>,
    now: DateTime<Utc>,
) -> Result<Option<String>, String> {
    let name = name_of(input);
    if given.is_null() || given.as_str().is_some_and(|text| text.trim().is_empty()) {
        return if input.required {
            Err(format!("Pick a day for {name}."))
        } else {
            Ok(None)
        };
    }
    let Some(day) = given.as_str().and_then(fixed_day) else {
        return Err(format!(
            "That is not a real day for {name}. Pick one from the calendar, or type it like 2026-11-12."
        ));
    };
    let text = given.as_str().unwrap_or_default();
    let (earliest_today, latest_today) = todays(now);
    let earliest = bound(input, "min", responses).map(|day| match day {
        Day::On(day) => day,
        Day::FromToday(days) => earliest_today + Duration::days(days),
    });
    let latest = bound(input, "max", responses).map(|day| match day {
        Day::On(day) => day,
        Day::FromToday(days) => latest_today + Duration::days(days),
    });
    if let Some(earliest) = earliest.filter(|earliest| day < *earliest) {
        return Err(format!(
            "Pick a day on or after {} for {name}.",
            spoken(earliest)
        ));
    }
    if let Some(latest) = latest.filter(|latest| day > *latest) {
        return Err(format!(
            "Pick a day on or before {} for {name}.",
            spoken(latest)
        ));
    }
    let stored = iso(day);
    Ok((stored != text).then_some(stored))
}

/// Checks what a client sent for the day pickers on these nodes. A day typed
/// loosely into an older build's text box is stored as `YYYY-MM-DD`. The
/// refusal is written for the person pressing.
pub fn check_submitted(
    nodes: &Value,
    inputs: &mut HashMap<String, Value>,
    responses: &HashMap<String, Value>,
) -> Result<(), String> {
    check_submitted_at(nodes, inputs, responses, Utc::now())
}

fn check_submitted_at(
    nodes: &Value,
    inputs: &mut HashMap<String, Value>,
    responses: &HashMap<String, Value>,
    now: DateTime<Utc>,
) -> Result<(), String> {
    if inputs.is_empty() {
        return Ok(());
    }
    let mut found = Vec::new();
    date_inputs(nodes, &mut found);
    if found.is_empty() {
        return Ok(());
    }
    let mut ids = HashSet::new();
    let mut carried = HashSet::new();
    page_keys(nodes, &mut ids, &mut carried);

    let mut grouped: BTreeMap<&str, Vec<&DateInput>> = BTreeMap::new();
    for input in &found {
        grouped.entry(input.id).or_default().push(input);
    }
    for (id, group) in grouped {
        for path in places(id, inputs, &ids, &carried) {
            let Some(at) = value_at(inputs, &path) else {
                continue;
            };
            // Two pickers may share an id on different nodes; either's rules will do.
            let mut settled = group.iter().map(|input| settle(input, at, responses, now));
            let first = settled.next().unwrap_or(Ok(None));
            let stored = match first {
                Ok(stored) => stored,
                Err(refusal) => settled.find_map(Result::ok).ok_or(refusal)?,
            };
            if let Some(stored) = stored {
                *at = Value::String(stored);
            }
        }
    }
    Ok(())
}

fn current_gate() -> NodeCondition {
    ui::renderer_at_least(DATE_RENDERER)
}

fn older_gate() -> NodeCondition {
    NodeCondition::Not(Box::new(current_gate()))
}

/// Whether `display` is one half of a day picker's stand-in pair.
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

/// What an older build shows in place of a day picker: a text box under the
/// same id. A default counted from today is left out, since only a build that
/// knows the input can work it out for the viewer's own day.
fn stand_in(display: &Value) -> Option<Vec<Value>> {
    let input = display.get("type")?.get("Input")?;
    let date = date_of(input)?;
    let id = input.get("id")?.as_str()?;
    let label = date
        .get("label")
        .and_then(Value::as_str)
        .unwrap_or_default();
    // A typed day never runs the picker's on_change_action, so whatever that
    // loads stays as it was on an older build.
    let loads = !input["input"]
        .get("on_change_action")
        .is_none_or(Value::is_null);
    let update = if loads {
        "Update Tawks to pick from a calendar and see what the day brings up."
    } else {
        "Update Tawks to pick from a calendar."
    };
    let hint = if label.trim().is_empty() {
        format!("Type a day as YYYY-MM-DD. {update}")
    } else {
        format!("{label}: type a day as YYYY-MM-DD. {update}")
    };
    let default = input["input"]
        .get("default_value")
        .filter(|default| {
            default
                .as_str()
                .is_some_and(|text| text.contains('{') || fixed_day(text).is_some())
        })
        .cloned()
        .unwrap_or(Value::Null);
    let text_input = json!({
        "type": { "Input": {
            "id": id,
            "input": {
                "readonly": input["input"].get("readonly").cloned().unwrap_or(Value::Null),
                "type": { "Text": { "placeholder": "YYYY-MM-DD" } },
                "default_value": default,
                "required": input["input"].get("required").cloned().unwrap_or(Value::Bool(false)),
                "on_change_action": Value::Null,
            }
        }}
    });
    let text_input: crate::WorkflowDisplay = serde_json::from_value(text_input).ok()?;
    let current: crate::WorkflowDisplay = serde_json::from_value(display.clone()).ok()?;
    Some(vec![
        to_value(ui::when(current_gate(), vec![current])),
        to_value(ui::when(older_gate(), vec![ui::fine(hint), text_input])),
    ])
}

/// Gives every day picker in a definition what older builds need.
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
    use chrono::TimeZone;

    fn played(required: bool, min: Value, max: Value, default: Value) -> Value {
        json!({ "type": { "Input": { "id": "log_game.played_on", "input": {
            "readonly": null, "default_value": default, "required": required, "on_change_action": null,
            "type": { "Date": { "label": "Played on", "placeholder": "Pick a day", "min": min, "max": max } }
        }}}})
    }

    fn eleven_utc() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 12, 11, 0, 0).unwrap()
    }

    fn press_at(
        nodes: &Value,
        inputs: Value,
        responses: Value,
        now: DateTime<Utc>,
    ) -> Result<HashMap<String, Value>, String> {
        let mut inputs: HashMap<String, Value> = serde_json::from_value(inputs).unwrap();
        let responses: HashMap<String, Value> = serde_json::from_value(responses).unwrap();
        check_submitted_at(nodes, &mut inputs, &responses, now).map(|_| inputs)
    }

    fn press(nodes: &Value, day: Value) -> Result<HashMap<String, Value>, String> {
        press_at(
            nodes,
            json!({ "log_game": { "played_on": day } }),
            json!({}),
            eleven_utc(),
        )
    }

    #[test]
    fn days_read_as_fixed_or_counted_from_today() {
        assert_eq!(
            parse_day("2026-02-28"),
            Some(Day::On(NaiveDate::from_ymd_opt(2026, 2, 28).unwrap()))
        );
        assert_eq!(parse_day("today"), Some(Day::FromToday(0)));
        assert_eq!(parse_day(" Today + 7 "), Some(Day::FromToday(7)));
        assert_eq!(parse_day("today-30"), Some(Day::FromToday(-30)));
        for bad in [
            "",
            "tomorrow",
            "today+",
            "today*2",
            "today+99999",
            "2026-02-30",
            "26-02-01",
            "2026/02/01",
            "2026-02-01T00:00:00Z",
            "2026-02-01-01",
            "todayé",
        ] {
            assert_eq!(parse_day(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_real_day_goes_through_and_anything_else_is_refused() {
        let nodes = json!([played(true, Value::Null, Value::Null, Value::Null)]);
        assert!(press(&nodes, json!("2026-11-03")).is_ok());
        assert!(press(&nodes, json!("2024-02-29")).is_ok());
        let not_a_day = "That is not a real day for Played on. Pick one from the calendar, or type it like 2026-11-12.";
        assert_eq!(press(&nodes, json!("2026-02-30")).unwrap_err(), not_a_day);
        assert!(press(&nodes, json!("next tuesday")).is_err());
        assert!(press(&nodes, json!("today")).is_err());
        assert_eq!(press(&nodes, json!(20261103)).unwrap_err(), not_a_day);
        assert!(press(&nodes, json!({ "$gt": "" })).is_err());
        assert!(press(&nodes, json!(["2026-11-03"])).is_err());
    }

    #[test]
    fn a_refusal_never_repeats_what_was_sent() {
        let nodes = json!([played(false, Value::Null, Value::Null, Value::Null)]);
        let refused = press(&nodes, json!("11/3/2026 <b>")).unwrap_err();
        assert!(
            !refused.contains("11/3") && !refused.contains('<'),
            "{refused}"
        );
    }

    #[test]
    fn a_label_ending_in_a_colon_is_named_without_it() {
        let mut input = played(true, Value::Null, Value::Null, Value::Null);
        input["type"]["Input"]["input"]["type"]["Date"]["label"] = json!("Played on: ");
        assert_eq!(
            press(&json!([input]), json!("")).unwrap_err(),
            "Pick a day for Played on."
        );
    }

    #[test]
    fn blank_is_refused_only_when_required() {
        let required = json!([played(true, Value::Null, Value::Null, Value::Null)]);
        assert_eq!(
            press(&required, json!("")).unwrap_err(),
            "Pick a day for Played on."
        );
        assert!(press(&required, Value::Null).is_err());
        let optional = json!([played(false, Value::Null, Value::Null, Value::Null)]);
        assert!(press(&optional, json!(" ")).is_ok());
    }

    #[test]
    fn a_day_outside_min_and_max_is_refused() {
        let nodes = json!([played(
            false,
            json!("2026-10-01"),
            json!("2026-11-30"),
            Value::Null
        )]);
        assert!(press(&nodes, json!("2026-10-01")).is_ok());
        assert!(press(&nodes, json!("2026-11-30")).is_ok());
        assert_eq!(
            press(&nodes, json!("2026-09-30")).unwrap_err(),
            "Pick a day on or after Oct 1, 2026 for Played on."
        );
        assert_eq!(
            press(&nodes, json!("2026-12-01")).unwrap_err(),
            "Pick a day on or before Nov 30, 2026 for Played on."
        );
    }

    #[test]
    fn bounds_counted_from_today_allow_the_viewers_own_day() {
        let nodes = json!([played(false, json!("today-7"), json!("today"), Value::Null)]);
        assert!(press(&nodes, json!("2026-11-12")).is_ok());
        assert!(press(&nodes, json!("2026-11-05")).is_ok());
        // At 11:00 UTC it is already the 13th on Kiritimati and still the 11th on Baker Island.
        assert!(press(&nodes, json!("2026-11-13")).is_ok());
        assert!(press(&nodes, json!("2026-11-04")).is_ok());
        assert!(press(&nodes, json!("2026-11-14")).is_err());
        assert!(press(&nodes, json!("2026-11-03")).is_err());
    }

    #[test]
    fn a_bound_can_read_the_page() {
        let nodes = json!([played(
            false,
            json!("{season.opens}"),
            Value::Null,
            Value::Null
        )]);
        let held = json!({ "season": { "opens": "2026-10-07" } });
        let sent = |day: &str| {
            press_at(
                &nodes,
                json!({ "log_game": { "played_on": day } }),
                held.clone(),
                eleven_utc(),
            )
        };
        assert!(sent("2026-10-07").is_ok());
        assert!(sent("2026-10-06").is_err());
    }

    #[test]
    fn a_day_typed_loosely_is_stored_whole() {
        let nodes = json!([played(false, Value::Null, Value::Null, Value::Null)]);
        let sent = press(&nodes, json!(" 2026-3-7 ")).unwrap();
        assert_eq!(sent["log_game"]["played_on"], json!("2026-03-07"));
    }

    #[test]
    fn a_forged_day_cant_go_round_by_the_names_a_rule_also_reads() {
        let nodes = json!([played(false, json!("2026-10-01"), Value::Null, Value::Null)]);
        let sent = |inputs: Value| press_at(&nodes, inputs, json!({}), eleven_utc());
        assert!(sent(json!({ "played_on": "1999-01-01" })).is_err());
        assert!(sent(json!({ "other_rule": { "played_on": "nope" } })).is_err());
        assert!(sent(json!({ "unrelated": "anything" })).is_ok());
    }

    #[test]
    fn a_page_with_no_day_picker_is_left_alone() {
        let nodes = json!([{ "type": { "Input": { "id": "note", "input": { "required": true, "type": { "Text": { "placeholder": "x" } } } } } }]);
        let sent = press_at(
            &nodes,
            json!({ "note": "2026-99-99" }),
            json!({}),
            eleven_utc(),
        );
        assert_eq!(sent.unwrap()["note"], json!("2026-99-99"));
    }

    #[test]
    fn the_builder_writes_what_is_checked_and_matches_the_js_sdk() {
        let date = crate::builder::InputTypeBuilder::date(
            "Played on",
            Some("today-7".into()),
            Some("today".into()),
            None,
        );
        // The `dates` entry in open/sdk/bot-js/src/builder.test.ts holds this same text.
        assert_eq!(
            serde_json::to_string(&[&date]).unwrap(),
            r#"[{"Date":{"label":"Played on","placeholder":null,"min":"today-7","max":"today"}}]"#
        );
    }

    #[test]
    fn workflows_from_before_the_input_still_read() {
        let stored = json!([
            { "readonly": null, "type": { "Text": { "placeholder": "Name" } }, "default_value": null, "required": false, "on_change_action": null },
            { "readonly": null, "type": { "Number": { "min": 1, "max": null } }, "default_value": null, "required": true, "on_change_action": null },
            { "readonly": null, "type": { "Select": { "filter": null, "items_key": "opts", "as": "o", "value": "{o.id}", "content": [], "selected_content": null, "unselected_content": null } }, "default_value": null, "required": false, "on_change_action": null },
            { "readonly": null, "type": "Switch", "default_value": null, "required": false, "on_change_action": null },
        ]);
        let read: Vec<crate::WorkflowInput> = serde_json::from_value(stored.clone()).unwrap();
        assert_eq!(read.len(), 4);
        let bare: crate::InputType = serde_json::from_value(json!({ "Date": {} })).unwrap();
        assert!(matches!(
            bare,
            crate::InputType::Date {
                label: None,
                min: None,
                max: None,
                ..
            }
        ));
    }

    fn shown_to(display: &Value, client: Value) -> Vec<Value> {
        let responses = HashMap::from([("$client".to_string(), client)]);
        let condition: NodeCondition =
            serde_json::from_value(display["type"]["Condition"]["condition"].clone()).unwrap();
        if eval_condition(&condition, &responses, &HashMap::new()) {
            display["type"]["Condition"]["content"]
                .as_array()
                .unwrap()
                .clone()
        } else {
            Vec::new()
        }
    }

    #[test]
    fn older_builds_get_a_text_box_under_the_same_id() {
        let mut page =
            json!({ "content": [played(true, Value::Null, Value::Null, json!("today"))] });
        add_old_client_stand_ins(&mut page);
        let content = page["content"].as_array().unwrap();
        assert_eq!(content.len(), 2);
        let current = json!({ "desktop": false, "renderer": DATE_RENDERER });
        let new_view = shown_to(&content[0], current.clone());
        assert!(new_view[0]["type"]["Input"]["input"]["type"]["Date"].is_object());
        assert_eq!(
            new_view[0]["type"]["Input"]["input"]["default_value"],
            "today"
        );
        assert!(shown_to(&content[1], current).is_empty());
        for old in [
            json!({ "desktop": true, "os": "windows" }),
            json!({ "desktop": true, "renderer": 3 }),
        ] {
            assert!(shown_to(&content[0], old.clone()).is_empty());
            let old_view = shown_to(&content[1], old);
            assert!(
                old_view[0]
                    .to_string()
                    .contains("Played on: type a day as YYYY-MM-DD")
            );
            let input = &old_view[1]["type"]["Input"];
            assert_eq!(input["id"], "log_game.played_on");
            assert_eq!(input["input"]["type"]["Text"]["placeholder"], "YYYY-MM-DD");
            assert_eq!(input["input"]["required"], true);
            assert_eq!(input["input"]["default_value"], Value::Null);
        }
    }

    #[test]
    fn an_older_build_is_told_when_a_day_would_have_loaded_something() {
        let mut picker = played(false, Value::Null, Value::Null, Value::Null);
        picker["type"]["Input"]["input"]["on_change_action"] = json!(["load_games", {}]);
        let mut page = json!([picker]);
        add_old_client_stand_ins(&mut page);
        let old_view = shown_to(&page[1], json!({ "desktop": true, "renderer": 3 }));
        assert!(
            old_view[0]
                .to_string()
                .contains("Update Tawks to pick from a calendar and see what the day brings up.")
        );
        let input = &old_view[1]["type"]["Input"]["input"];
        assert_eq!(input["on_change_action"], Value::Null);
        let new_view = shown_to(&page[0], json!({ "renderer": DATE_RENDERER }));
        assert_eq!(
            new_view[0]["type"]["Input"]["input"]["on_change_action"][0],
            "load_games"
        );
    }

    #[test]
    fn a_fixed_default_reaches_the_text_box() {
        let mut page = json!([played(false, Value::Null, Value::Null, json!("2026-11-01"))]);
        add_old_client_stand_ins(&mut page);
        let old_view = shown_to(&page[1], json!({ "desktop": true }));
        assert_eq!(
            old_view[1]["type"]["Input"]["input"]["default_value"],
            "2026-11-01"
        );
    }

    #[test]
    fn stand_ins_go_in_once_and_the_page_still_parses() {
        let mut page = json!([{ "type": { "Div": { "content": [
            played(false, Value::Null, Value::Null, Value::Null),
            played(false, Value::Null, Value::Null, Value::Null),
        ] } } }]);
        add_old_client_stand_ins(&mut page);
        let once = page.clone();
        add_old_client_stand_ins(&mut page);
        assert_eq!(page, once);
        assert_eq!(
            page[0]["type"]["Div"]["content"].as_array().unwrap().len(),
            4
        );
        let _: Vec<crate::WorkflowDisplay> = serde_json::from_value(page).unwrap();
    }

    #[test]
    fn a_dropdown_of_rows_after_a_day_picker_still_gains_its_label() {
        let games = json!({ "type": { "Input": { "id": "log_game.game", "input": {
            "readonly": null, "default_value": null, "required": false, "on_change_action": null,
            "type": { "Select": {
                "filter": null, "selected_content": null, "unselected_content": null,
                "label": "Game", "items_key": "data.games.rows", "as": "g", "value": "{g.id}", "option_label": "{g.name}"
            }}
        }}}});
        let mut page = json!([played(false, Value::Null, Value::Null, Value::Null), games]);
        add_old_client_stand_ins(&mut page);
        let content = page.as_array().unwrap();
        assert_eq!(content.len(), 4);
        let label = shown_to(&content[2], json!({ "desktop": true }));
        assert!(label[0].to_string().contains("Game"));
        let once = page.clone();
        add_old_client_stand_ins(&mut page);
        assert_eq!(page, once);
    }

    #[test]
    fn a_day_picker_in_a_pop_up_is_stood_in_for_every_older_build() {
        let dialog = serde_json::to_value(ui::dialog(
            "Log a game",
            "Log a game",
            vec![
                serde_json::from_value(played(false, Value::Null, Value::Null, Value::Null))
                    .unwrap(),
            ],
        ))
        .unwrap();
        let mut page = json!([dialog]);
        add_old_client_stand_ins(&mut page);
        let content = page.as_array().unwrap();
        let three = json!({ "desktop": true, "renderer": 3 });
        let drawn = shown_to(&content[0], three.clone());
        let inside = drawn[0]["type"]["Dialog"]["content"].as_array().unwrap();
        assert!(shown_to(&inside[0], three.clone()).is_empty());
        assert!(
            shown_to(&inside[1], three)[1]["type"]["Input"]["input"]["type"]["Text"].is_object()
        );
        let two = json!({ "desktop": true });
        let inline = shown_to(&content[1], two.clone());
        let held = inline[0]["type"]["Panel"]["content"].as_array().unwrap();
        assert!(shown_to(&held[2], two)[1]["type"]["Input"]["input"]["type"]["Text"].is_object());
        let once = page.clone();
        add_old_client_stand_ins(&mut page);
        assert_eq!(page, once);
    }
}
