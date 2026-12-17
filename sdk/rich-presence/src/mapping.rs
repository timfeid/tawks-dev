//! Turns the activity a game sends with SET_ACTIVITY into a [`RichActivity`].
//! Assets, buttons and secrets are left out: their images and links would
//! point friends at hosts nobody vetted, and a Discord join secret means
//! nothing to Tawks.

use serde_json::Value;

use crate::schema::{ActivityJoin, ActivityParty, ActivityTimestamps, RichActivity, Scoreboard};

/// Games send seconds or milliseconds; anything below this is seconds.
const SECONDS_BELOW: f64 = 100_000_000_000.0;

fn string(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_string)
}

fn millis(value: Option<&Value>) -> Option<i64> {
    let n = value?.as_f64()?;
    if !n.is_finite() || n <= 0.0 {
        return None;
    }
    Some(if n < SECONDS_BELOW { n * 1000.0 } else { n } as i64)
}

fn count(value: &Value) -> Option<u32> {
    let n = value.as_f64()?;
    (n.is_finite() && n >= 0.0 && n <= u32::MAX as f64).then_some(n as u32)
}

/// A Discord activity. `null` or anything that is not an object clears.
pub fn from_discord(activity: &Value) -> Option<RichActivity> {
    if !activity.is_object() {
        return None;
    }
    let timestamps = activity.get("timestamps").map(|t| ActivityTimestamps {
        start: millis(t.get("start")),
        end: millis(t.get("end")),
    });
    let party = activity.get("party").and_then(|party| {
        let size = party.get("size")?.as_array()?;
        Some(ActivityParty {
            id: string(party, "id"),
            size: count(size.first()?)?,
            max: count(size.get(1)?)?,
        })
    });
    Some(RichActivity {
        details: string(activity, "details"),
        state: string(activity, "state"),
        timestamps,
        party,
        scoreboard: None,
        join: None,
    })
}

/// A first-party game's activity: Discord's fields plus `scoreboard` and
/// `join`. A malformed extension is dropped rather than losing the rest.
pub fn from_first_party(activity: &Value) -> Option<RichActivity> {
    let mut rich = from_discord(activity)?;
    rich.scoreboard = activity
        .get("scoreboard")
        .and_then(|v| serde_json::from_value::<Scoreboard>(v.clone()).ok());
    rich.join = activity
        .get("join")
        .and_then(|v| serde_json::from_value::<ActivityJoin>(v.clone()).ok());
    Some(rich)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{JoinPolicy, ScorePhase};
    use serde_json::json;

    #[test]
    fn discord_fields_map_and_seconds_become_millis() {
        let rich = from_discord(&json!({
            "details": "Competitive",
            "state": "In a match",
            "timestamps": { "start": 1_700_000_000, "end": 1_700_000_600_000u64 },
            "party": { "id": "abc", "size": [2, 5] },
            "assets": { "large_image": "https://example.com/x.png" },
            "buttons": [{ "label": "Watch", "url": "https://example.com" }],
            "secrets": { "join": "s" },
            "scoreboard": { "nope": true }
        }))
        .unwrap();
        assert_eq!(rich.details.as_deref(), Some("Competitive"));
        assert_eq!(rich.state.as_deref(), Some("In a match"));
        let t = rich.timestamps.unwrap();
        assert_eq!(t.start, Some(1_700_000_000_000));
        assert_eq!(t.end, Some(1_700_000_600_000));
        assert_eq!(
            rich.party,
            Some(ActivityParty {
                id: Some("abc".into()),
                size: 2,
                max: 5
            })
        );
        assert!(rich.scoreboard.is_none() && rich.join.is_none());
    }

    #[test]
    fn null_or_garbage_clears() {
        assert!(from_discord(&Value::Null).is_none());
        assert!(from_discord(&json!("playing")).is_none());
        let rich =
            from_discord(&json!({ "party": { "size": ["a"] }, "timestamps": { "start": -1 } }))
                .unwrap();
        assert!(rich.party.is_none());
        assert_eq!(rich.timestamps.unwrap().start, None);
    }

    #[test]
    fn first_party_extensions_parse_and_bad_ones_drop() {
        let rich = from_first_party(&json!({
            "details": "Lab club · Lab Rivals",
            "scoreboard": {
                "home": { "abbr": "ASH", "score": 2, "mine": true,
                          "jersey": { "body": "#123B74", "sleeve_stripes": [{ "pattern": "double", "color": "#C93845" }] } },
                "away": { "abbr": "LBC", "score": 1 },
                "period": "2nd", "clock": "08:14", "phase": "live"
            },
            "join": { "policy": "ask" }
        }))
        .unwrap();
        let board = rich.scoreboard.unwrap();
        assert_eq!(board.phase, ScorePhase::Live);
        assert_eq!(board.home.jersey.unwrap().sleeve_stripes.len(), 1);
        assert_eq!(rich.join.unwrap().policy, JoinPolicy::Ask);

        let rich =
            from_first_party(&json!({ "details": "x", "scoreboard": { "home": 1 } })).unwrap();
        assert_eq!(rich.details.as_deref(), Some("x"));
        assert!(rich.scoreboard.is_none());
    }
}
