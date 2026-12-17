//! Delta snapshots: a patch from one snapshot value to the next, and the
//! wire rounding both ends agree on.
//!
//! A patch is a JSON object. Against an object it carries `s` (keys set to a
//! new value), `p` (keys patched in place) and `d` (keys removed). Against an
//! array of the same length it carries `i` (`[index, patch]` pairs) and `v`
//! (`[index, value]` pairs). Against an array whose elements all carry a
//! unique unsigned `id` it carries `k`, with `u` (`[id, patch]` pairs), `n`
//! (new elements) and, when membership or order changed, `o` (the ids in
//! their new order). Anything else is replaced whole by its parent.
use serde_json::{Map, Number, Value, json};
use std::collections::HashMap;

pub const WIRE_STEP: f64 = 0.01;

pub enum Diff {
    Same,
    Patch(Value),
    Replace,
}

/// Rounds every fractional number to the wire step, in place.
pub fn quantise(value: &mut Value) {
    match value {
        Value::Number(number) if number.is_f64() => {
            let short = (number.as_f64().unwrap_or(0.0) / WIRE_STEP).round() * WIRE_STEP;
            // Dividing the rounded count gives the shortest decimal text.
            let short = (short / WIRE_STEP).round() / (1.0 / WIRE_STEP).round();
            if let Some(n) = Number::from_f64(short) {
                *number = n;
            }
        }
        Value::Array(items) => items.iter_mut().for_each(quantise),
        Value::Object(fields) => fields.values_mut().for_each(quantise),
        _ => {}
    }
}

fn ids(items: &[Value]) -> Option<Vec<u64>> {
    let ids = items
        .iter()
        .map(|item| item.as_object()?.get("id")?.as_u64())
        .collect::<Option<Vec<_>>>()?;
    if ids.windows(2).all(|pair| pair[0] < pair[1]) {
        return Some(ids);
    }
    let mut seen = ids.clone();
    seen.sort_unstable();
    seen.windows(2).all(|pair| pair[0] != pair[1]).then_some(ids)
}

fn diff_keyed(old: &[Value], new: &[Value], old_ids: &[u64], new_ids: &[u64]) -> Diff {
    let mut updates = Vec::new();
    let mut added = Vec::new();
    let same_order = old_ids == new_ids;
    if same_order {
        for ((id, previous), item) in old_ids.iter().zip(old).zip(new) {
            match diff(previous, item) {
                Diff::Same => {}
                Diff::Patch(patch) => updates.push(json!([id, patch])),
                Diff::Replace => added.push(item.clone()),
            }
        }
    } else {
        let before: HashMap<u64, &Value> = old_ids.iter().copied().zip(old).collect();
        for (id, item) in new_ids.iter().zip(new) {
            match before.get(id) {
                Some(previous) => match diff(previous, item) {
                    Diff::Same => {}
                    Diff::Patch(patch) => updates.push(json!([id, patch])),
                    Diff::Replace => added.push(item.clone()),
                },
                None => added.push(item.clone()),
            }
        }
    }
    if updates.is_empty() && added.is_empty() && same_order {
        return Diff::Same;
    }
    let mut patch = Map::new();
    patch.insert("k".into(), json!(1));
    if !updates.is_empty() {
        patch.insert("u".into(), Value::Array(updates));
    }
    if !added.is_empty() {
        patch.insert("n".into(), Value::Array(added));
    }
    if !same_order {
        patch.insert("o".into(), json!(new_ids));
    }
    Diff::Patch(Value::Object(patch))
}

pub fn diff(old: &Value, new: &Value) -> Diff {
    match (old, new) {
        (Value::Object(old), Value::Object(new)) => {
            let mut set = Map::new();
            let mut patched = Map::new();
            for (key, value) in new {
                match old.get(key) {
                    Some(previous) => match diff(previous, value) {
                        Diff::Same => {}
                        Diff::Patch(patch) => {
                            patched.insert(key.clone(), patch);
                        }
                        Diff::Replace => {
                            set.insert(key.clone(), value.clone());
                        }
                    },
                    None => {
                        set.insert(key.clone(), value.clone());
                    }
                }
            }
            let removed = old
                .keys()
                .filter(|key| !new.contains_key(*key))
                .map(|key| Value::String(key.clone()))
                .collect::<Vec<_>>();
            if set.is_empty() && patched.is_empty() && removed.is_empty() {
                return Diff::Same;
            }
            let mut patch = Map::new();
            if !set.is_empty() {
                patch.insert("s".into(), Value::Object(set));
            }
            if !patched.is_empty() {
                patch.insert("p".into(), Value::Object(patched));
            }
            if !removed.is_empty() {
                patch.insert("d".into(), Value::Array(removed));
            }
            Diff::Patch(Value::Object(patch))
        }
        (Value::Array(old), Value::Array(new)) => {
            if let (Some(old_ids), Some(new_ids)) = (ids(old), ids(new)) {
                if !(old.is_empty() && new.is_empty()) {
                    return diff_keyed(old, new, &old_ids, &new_ids);
                }
            }
            if old.len() != new.len() {
                return Diff::Replace;
            }
            let mut patched = Vec::new();
            let mut replaced = Vec::new();
            for (index, (previous, value)) in old.iter().zip(new).enumerate() {
                match diff(previous, value) {
                    Diff::Same => {}
                    Diff::Patch(patch) => patched.push(json!([index, patch])),
                    Diff::Replace => replaced.push(json!([index, value])),
                }
            }
            if patched.is_empty() && replaced.is_empty() {
                return Diff::Same;
            }
            let mut patch = Map::new();
            if !patched.is_empty() {
                patch.insert("i".into(), Value::Array(patched));
            }
            if !replaced.is_empty() {
                patch.insert("v".into(), Value::Array(replaced));
            }
            Diff::Patch(Value::Object(patch))
        }
        _ if old == new => Diff::Same,
        _ => Diff::Replace,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Mismatch;

fn pairs(patch: &Map<String, Value>, field: &str) -> Result<Vec<(u64, Value)>, Mismatch> {
    let Some(list) = patch.get(field) else {
        return Ok(Vec::new());
    };
    list.as_array()
        .ok_or(Mismatch)?
        .iter()
        .map(|pair| {
            let pair = pair.as_array().filter(|pair| pair.len() == 2).ok_or(Mismatch)?;
            Ok((pair[0].as_u64().ok_or(Mismatch)?, pair[1].clone()))
        })
        .collect()
}

fn apply_keyed(items: &mut Vec<Value>, patch: &Map<String, Value>) -> Result<(), Mismatch> {
    let current = ids(items).ok_or(Mismatch)?;
    for (id, change) in pairs(patch, "u")? {
        let index = current.iter().position(|have| *have == id).ok_or(Mismatch)?;
        apply(&mut items[index], &change)?;
    }
    let added = match patch.get("n") {
        Some(added) => added.as_array().ok_or(Mismatch)?.clone(),
        None => Vec::new(),
    };
    let Some(order) = patch.get("o") else {
        // Without a new order the only additions are replacements in place.
        for item in added {
            let id = item.get("id").and_then(Value::as_u64).ok_or(Mismatch)?;
            let index = current.iter().position(|have| *have == id).ok_or(Mismatch)?;
            items[index] = item;
        }
        return Ok(());
    };
    let mut pool: HashMap<u64, Value> = current.into_iter().zip(items.drain(..)).collect();
    for item in added {
        let id = item.get("id").and_then(Value::as_u64).ok_or(Mismatch)?;
        pool.insert(id, item);
    }
    for id in order.as_array().ok_or(Mismatch)? {
        let id = id.as_u64().ok_or(Mismatch)?;
        items.push(pool.remove(&id).ok_or(Mismatch)?);
    }
    Ok(())
}

/// Applies a patch made by `diff`. On a mismatch the base may be half
/// patched and must be thrown away.
pub fn apply(base: &mut Value, patch: &Value) -> Result<(), Mismatch> {
    let patch = patch.as_object().ok_or(Mismatch)?;
    match base {
        Value::Object(fields) => {
            if patch.keys().any(|key| !matches!(key.as_str(), "s" | "p" | "d")) {
                return Err(Mismatch);
            }
            if let Some(removed) = patch.get("d") {
                for key in removed.as_array().ok_or(Mismatch)? {
                    fields.remove(key.as_str().ok_or(Mismatch)?).ok_or(Mismatch)?;
                }
            }
            if let Some(patched) = patch.get("p") {
                for (key, change) in patched.as_object().ok_or(Mismatch)? {
                    apply(fields.get_mut(key).ok_or(Mismatch)?, change)?;
                }
            }
            if let Some(set) = patch.get("s") {
                for (key, value) in set.as_object().ok_or(Mismatch)? {
                    fields.insert(key.clone(), value.clone());
                }
            }
            Ok(())
        }
        Value::Array(items) => {
            if patch.contains_key("k") {
                return apply_keyed(items, patch);
            }
            if patch.keys().any(|key| !matches!(key.as_str(), "i" | "v")) {
                return Err(Mismatch);
            }
            for (index, change) in pairs(patch, "i")? {
                apply(items.get_mut(index as usize).ok_or(Mismatch)?, &change)?;
            }
            for (index, value) in pairs(patch, "v")? {
                *items.get_mut(index as usize).ok_or(Mismatch)? = value;
            }
            Ok(())
        }
        _ => Err(Mismatch),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn patched(old: &Value, new: &Value) -> Value {
        let mut base = old.clone();
        match diff(old, new) {
            Diff::Same => assert_eq!(old, new),
            Diff::Patch(patch) => {
                let wire: Value = serde_json::from_str(&patch.to_string()).unwrap();
                apply(&mut base, &wire).unwrap();
            }
            Diff::Replace => base = new.clone(),
        }
        base
    }

    #[test]
    fn quantise_rounds_fractions_and_leaves_integers_and_text() {
        let mut value = json!({"x":12.345678,"n":7,"neg":-0.004,"list":[0.999,1.0,"a"],"t":null});
        quantise(&mut value);
        assert_eq!(value, json!({"x":12.35,"n":7,"neg":-0.0,"list":[1.0,1.0,"a"],"t":null}));
        assert_eq!(value["x"].to_string(), "12.35");
    }

    #[test]
    fn objects_report_sets_patches_and_removals() {
        let old = json!({"a":1,"b":{"x":1.0,"z":2.0},"gone":true,"same":[1,2]});
        let new = json!({"a":2,"b":{"x":1.5,"z":2.0},"fresh":"y","same":[1,2]});
        let Diff::Patch(patch) = diff(&old, &new) else { panic!("expected a patch") };
        assert_eq!(patch, json!({"s":{"a":2,"fresh":"y"},"p":{"b":{"s":{"x":1.5}}},"d":["gone"]}));
        assert_eq!(patched(&old, &new), new);
    }

    #[test]
    fn arrays_of_one_length_patch_by_index_and_others_are_replaced() {
        let old = json!({"list":[{"x":1},{"x":2},3]});
        let new = json!({"list":[{"x":1},{"x":5},4]});
        let Diff::Patch(patch) = diff(&old, &new) else { panic!("expected a patch") };
        assert_eq!(patch, json!({"p":{"list":{"i":[[1,{"s":{"x":5}}]],"v":[[2,4]]}}}));
        assert_eq!(patched(&old, &new), new);
        let longer = json!({"list":[{"x":1},{"x":5},4,5]});
        let Diff::Patch(patch) = diff(&old, &longer) else { panic!("expected a patch") };
        assert_eq!(patch, json!({"s":{"list":[{"x":1},{"x":5},4,5]}}));
        assert_eq!(patched(&old, &longer), longer);
    }

    #[test]
    fn keyed_arrays_send_only_what_changed_when_one_element_leaves() {
        let old = json!([{"id":1,"x":1.0},{"id":2,"x":2.0},{"id":3,"x":3.0}]);
        let new = json!([{"id":1,"x":1.0},{"id":3,"x":3.5},{"id":9,"x":0.0}]);
        let Diff::Patch(patch) = diff(&old, &new) else { panic!("expected a patch") };
        assert_eq!(patch, json!({"k":1,"u":[[3,{"s":{"x":3.5}}]],"n":[{"id":9,"x":0.0}],"o":[1,3,9]}));
        assert_eq!(patched(&old, &new), new);
        assert_eq!(patched(&json!([]), &new), new);
        assert_eq!(patched(&new, &json!([])), json!([]));
        assert!(matches!(diff(&old, &old), Diff::Same));
    }

    #[test]
    fn a_keyed_element_that_changes_shape_is_replaced_in_place() {
        let old = json!([{"id":1,"x":1.0},{"id":2,"x":2.0}]);
        let new = json!([{"id":1,"x":null,"hidden":true},{"id":2,"x":2.0}]);
        assert_eq!(patched(&old, &new), new);
        assert_eq!(patched(&new, &old), old);
    }

    #[test]
    fn a_patch_against_the_wrong_base_is_refused() {
        let old = json!({"list":[{"id":1},{"id":2}],"b":{"x":1}});
        let new = json!({"list":[{"id":2}],"b":{"x":2}});
        let Diff::Patch(patch) = diff(&old, &new) else { panic!("expected a patch") };
        assert_eq!(apply(&mut json!({"list":[{"id":7}],"b":{"x":1}}), &patch), Err(Mismatch));
        assert_eq!(apply(&mut json!({"b":{"x":1}}), &patch), Err(Mismatch));
        assert_eq!(apply(&mut json!(3), &patch), Err(Mismatch));
        assert_eq!(apply(&mut old.clone(), &json!({"zz":1})), Err(Mismatch));
    }

    use crate::room::{Phase, Room, TICK_DT, TICK_HZ};

    /// A Crownfall match with one seated player a bot plays for, stepped past
    /// the countdown; `visit` sees the room after every tick.
    fn crownfall_match(seconds: u32, mut visit: impl FnMut(&Room, u8, u64)) {
        let mut room = Room::new("crownfall-wire", 11);
        room.connect("alice", "Alice", "").unwrap();
        room.choose_game("alice", crate::pet_arena::KEYS[1]).unwrap();
        room.crownfall_start_when_ready(true);
        room.start("alice").unwrap();
        while matches!(room.phase, Phase::Countdown { .. }) {
            room.step();
        }
        let seat = room.members.iter().find(|member| member.user_id == "alice").unwrap().seat;
        for tick in 0..u64::from(TICK_HZ * seconds) {
            let input = room.game.as_mut().unwrap().bot_input(seat, TICK_DT);
            room.set_input("alice", input.stick, input.yaw, input.pitch, input.jump, input.crouch);
            room.set_arena_target("alice", input.arena_target);
            if input.fire {
                room.queue_fire("alice", input.yaw, input.pitch);
            }
            room.step();
            if !matches!(room.phase, Phase::Playing) {
                break;
            }
            visit(&room, seat, tick);
        }
    }

    #[test]
    fn every_snapshot_of_a_crownfall_opening_survives_the_wire_as_a_delta() {
        let mut held: [Option<Value>; 2] = [None, None];
        let (mut patches, mut fogged, mut cleared) = (0, 0, 0);
        crownfall_match(45 + 150, |room, seat, tick| {
            assert!(room.fast_snapshots());
            if tick % room.snapshot_every_ticks() != 0 {
                return;
            }
            for (slot, viewer) in [Some(seat), None].into_iter().enumerate() {
                let mut next = room.snapshot_for(viewer).unwrap();
                quantise(&mut next);
                if let Some(base) = held[slot].as_mut() {
                    let hidden = |game: &Value, id: &Value| game["minions"].as_array()
                        .and_then(|minions| minions.iter().find(|minion| minion["id"] == *id))
                        .map(|minion| minion["hidden"] == true);
                    for minion in next["minions"].as_array().into_iter().flatten() {
                        match (hidden(base, &minion["id"]), minion["hidden"] == true) {
                            (Some(false), true) => fogged += 1,
                            (Some(true), false) => cleared += 1,
                            _ => {}
                        }
                    }
                    match diff(base, &next) {
                        Diff::Same => {}
                        Diff::Patch(patch) => {
                            let wire: Value = serde_json::from_str(&patch.to_string()).unwrap();
                            apply(base, &wire).unwrap();
                            patches += 1;
                        }
                        Diff::Replace => panic!("a game object is never replaced whole"),
                    }
                    assert_eq!(*base, next, "tick {tick}");
                    let text: Value = serde_json::from_str(&base.to_string()).unwrap();
                    assert_eq!(text, next, "the patched game must also survive as text");
                } else {
                    held[slot] = Some(next);
                }
            }
        });
        assert!(patches > 3000, "only {patches} patches");
        assert!(fogged > 0 && cleared > 0, "no pet crossed the fog either way: {fogged} {cleared}");
    }

    #[test]
    #[ignore = "prints bytes a second on the wire; run in release"]
    fn crownfall_snapshot_wire_report() {
        let (mut full20, mut full30, mut delta30) = (0usize, 0usize, 0usize);
        let (mut base, mut worst, mut seconds) = (None::<Value>, 0usize, 0.0f32);
        let (mut diff_us, mut diffs) = (0u128, 0u32);
        // The draft is 45 s; the window measured is the fighting after it.
        crownfall_match(45 + 150, |room, seat, tick| {
            if tick < u64::from(TICK_HZ) * (45 + 60) {
                return;
            }
            seconds += TICK_DT;
            let envelope = r#"{"type":"snap","tick":123456,"game":,"events":[]}"#.len();
            if tick % 3 == 0 {
                full20 += room.snapshot_for(Some(seat)).unwrap().to_string().len() + envelope;
            }
            if tick % 2 == 0 {
                let mut next = room.snapshot_for(Some(seat)).unwrap();
                full30 += next.to_string().len() + envelope;
                quantise(&mut next);
                let started = std::time::Instant::now();
                let sent = match base.as_ref().map(|base| diff(base, &next)) {
                    Some(Diff::Patch(patch)) => patch.to_string().len(),
                    Some(Diff::Same) => 2,
                    _ => next.to_string().len(),
                } + envelope;
                diff_us += started.elapsed().as_micros();
                diffs += 1;
                worst = worst.max(sent);
                delta30 += sent;
                base = Some(next);
            }
        });
        let rate = |bytes: usize| bytes as f32 / seconds / 1000.0;
        println!("Crownfall wire, one seat, 4v4, {seconds:.0} s of fighting: full JSON 20 Hz {:.1} kB/s, full JSON 30 Hz {:.1} kB/s, delta 30 Hz {:.1} kB/s (largest delta {worst} bytes, diff {:.0} us each)",
            rate(full20), rate(full30), rate(delta30), diff_us as f32 / diffs as f32);
    }
}
