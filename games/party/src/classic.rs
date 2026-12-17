//! Tawkathon classics: the bouts the browser can draw, each offered on its own
//! in a lobby's Minigames. A classic is a workflow per bout whose join pass
//! pins the lobby's room to that bout, so it plays as a single game.

use crate::bout::{self, BoutSpec, Controls};

pub const JOIN_ACTION: &str = "games.classic.join";
const PREFIX: &str = "classic-";

/// Every bout with a browser renderer, as `canvases/src/party/bouts/registry.ts` lists them.
pub const BOUTS: &[&str] = &[
    "bumper",
    "shooter",
    "target",
    "popgun",
    "ricochet",
    "retake",
    "speedball",
    "dodgeball",
    "hill",
    "memory",
    "rising",
    "buzzer",
    "minecart",
    "relay",
    "ghosts",
    "crumble",
    "hotpotato",
    "balloon",
    "sumo",
    "ledge",
    "coins",
    "tug",
    "tank",
    "race",
    "redlight",
];

pub fn workflow_key(bout: &str) -> String {
    format!("{PREFIX}{bout}")
}

/// The bout a classic's registered workflow id (`wf-classic-<bout>-<bot>`) plays.
pub fn bout_of(workflow_id: &str) -> Option<&'static str> {
    let rest = workflow_id.strip_prefix("wf-")?.strip_prefix(PREFIX)?;
    let (bout, _bot) = rest.rsplit_once('-')?;
    BOUTS.iter().copied().find(|key| *key == bout)
}

pub fn specs() -> impl Iterator<Item = &'static BoutSpec> {
    BOUTS.iter().filter_map(|key| bout::find(key))
}

pub fn icon(spec: &BoutSpec) -> &'static str {
    match spec.controls {
        Controls::FirstPerson => "crosshair",
        Controls::MoveAim => "target",
        Controls::MoveAction => "zap",
        Controls::Move => "footprints",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_classic_is_a_bout() {
        for key in BOUTS {
            assert!(
                bout::find(key).is_some(),
                "{key} is not in the bout registry"
            );
        }
        assert_eq!(specs().count(), BOUTS.len());
    }

    #[test]
    fn classics_match_the_browser_renderers() {
        let registry = include_str!("../../canvases/src/party/bouts/registry.ts");
        let body = registry
            .split("BOUT_RENDERERS")
            .nth(1)
            .and_then(|rest| rest.split("};").next())
            .expect("the renderer map");
        let mut drawn: Vec<&str> = body
            .lines()
            .filter_map(|line| line.trim().split([':', ',']).next().map(str::trim))
            .filter(|key| {
                !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            })
            .collect();
        drawn.sort();
        let mut classics = BOUTS.to_vec();
        classics.sort();
        assert_eq!(classics, drawn);
    }

    #[test]
    fn a_pinned_room_plays_its_classic_and_nothing_else() {
        use crate::room::{Phase, Room, RoomError};
        let mut room = Room::new("lobby-classic", 3);
        room.connect("alice", "Alice", "").unwrap();
        room.pin_game("crumble");
        assert_eq!(room.minigame, "crumble");
        assert!(!room.party_mode, "one bout, not a Tawkathon");
        assert_eq!(room.choose_game("alice", "sumo"), Err(RoomError::Pinned));
        assert_eq!(room.choose_mode("alice", true), Err(RoomError::Pinned));
        assert_eq!(room.start_party("alice"), Err(RoomError::Pinned));
        room.add_bot("alice").unwrap();
        room.start("alice").unwrap();
        let mut finished = false;
        for _ in 0..(60 * 120) {
            room.step();
            finished |= matches!(room.phase, Phase::Results { .. });
            if finished && room.phase == Phase::Lobby {
                break;
            }
        }
        assert!(
            finished && room.phase == Phase::Lobby,
            "the bout ran and came back"
        );
        assert_eq!(
            room.minigame, "crumble",
            "the next round is the same classic"
        );
        room.unpin();
        room.choose_game("alice", "sumo").unwrap();
    }

    #[test]
    fn reads_the_bout_from_a_workflow_id() {
        assert_eq!(bout_of("wf-classic-crumble-bot"), Some("crumble"));
        assert_eq!(bout_of("wf-classic-hotpotato-bot"), Some("hotpotato"));
        assert_eq!(bout_of("wf-classic-stencil-bot"), None);
        assert_eq!(bout_of("wf-party-bot"), None);
    }
}
