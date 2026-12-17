//! A party room: seats, character picks, the host, practice bots and the
//! lobby, countdown, play and results cycle around one minigame at a time.
//! Pure state with no I/O so it can be tested tick by tick.

use std::collections::{HashMap, HashSet, VecDeque};

use rand::{Rng, SeedableRng, rngs::StdRng};
use serde::Serialize;
use serde_json::Value;

use crate::board::{Board, BoardError, BoardView, BotMove, Item, Map, Taunt, TurnStep, Upgrade};
use crate::table::{self, TABLE_GAMES, TableGame};
use crate::bout::{
    self, ArenaAction, ArenaTarget, BOUTS, Bout, BoutSpec, Contestant, DEFAULT_SKILL, Input, Press, SKILLS, Skill, Stick,
};
use crate::roster::{ROSTER, character};

pub use crate::bout::{SNAPSHOT_EVERY_TICKS, TICK_DT, TICK_HZ};

#[cfg(test)]
#[path="candy_visit_room_tests.rs"]
mod candy_visit_tests;
#[cfg(test)]
#[path="raid_room_tests.rs"]
mod raid_tests;
#[cfg(test)]
#[path="round_settings_tests.rs"]
mod round_settings_tests;
#[cfg(test)]
#[path="city_heist_room_tests.rs"]
mod city_heist_tests;
#[cfg(test)]
#[path="map_finale_room_tests.rs"]
mod map_finale_tests;
pub const MAX_SEATS: usize = 8;
pub const NATIVE_BOUTS: &[&str] = &[
    // Full-blown arcade sports & dynamic racers
    crate::soccer::KEY,
    crate::hockey::KEY,
    crate::basketball::KEY,
    crate::football::KEY,
    crate::volleyball::KEY,
    crate::tennis::KEY,
    "dodgeball",
    crate::jetski::KEY,
    crate::kart::KEY,
    // Classic lobby action & party favorites
    "ghosts",
    "tank",
    "crumble",
    "balloon",
    "hotpotato",
    "bumper",
    "race",
    "shooter",
    "coins",
    crate::powder::KEY,
    crate::flux_skip::KEY,
    crate::rime::KEY,
    crate::tug::KEY,
    "fuse",
    "lastfloor",
    "teeter",
    "glass",
    "echo",
    "lineup",
    "stencil",
    crate::mugshot::KEY,
    "blueprints",
    crate::diner::KEY,
    "bridgecrew",
    crate::gallery::KEY,
    // Skyline Scramble & Snowdrift modes
    crate::pet_arena::KEYS[0],
    crate::pet_arena::KEYS[1],
    crate::pet_arena::SHORT_KEY,
    crate::pet_arena::DUEL_KEY,
    crate::pet_arena::RUSH_2_KEY,
    crate::pet_arena::RUSH_4_KEY,
    crate::pet_arena::RUSH_5_KEY,
    crate::pet_arena::YULE_KEY,
    crate::pet_arena::SUMMIT_KEY,
    crate::pet_arena::TRAIN_KEY,
];
const COUNTDOWN_TICKS: u32 = TICK_HZ * 3;
const BOUT_INPUT_GRACE_TICKS: u64 = TICK_HZ as u64 * 35 / 100;
/// More taps than a hand can make in a few ticks are a flood, not play.
const MAX_QUEUED_PRESSES: usize = 8;
/// How long the practice before each bout lasts, unless everyone is ready sooner.
const PRACTICE_TICKS: u32 = TICK_HZ * 30;
const RESULTS_TICKS: u32 = TICK_HZ * 6;
/// Standalone minigames / practice / sandbox (not in Snowfalls board) show
/// results for 5 seconds unless a player exits sooner.
const STANDALONE_RESULTS_TICKS: u32 = TICK_HZ * 5;
const GAME_OVER_TICKS: u32 = TICK_HZ * 12;
/// The end of a Tawkathon: bonus trophies one at a time, then the podium.
const FINALE_TICKS: u32 = TICK_HZ * 24;
/// How long a practice bot thinks about each step of its board turn.
const BOT_THINK_TICKS: u32 = TICK_HZ * 3 / 4;
/// How long between one player's taunts.
const TAUNT_EVERY: u64 = TICK_HZ as u64 * 4;
/// A turn nobody takes plays itself, so one person cannot stall the party.
const TURN_LIMIT_TICKS: u32 = TICK_HZ * 45;
/// After a roll the board shows the die, then hops the token space by space;
/// the turn moves on once that has played out.
const DIE_TICKS: u32 = TICK_HZ * 13 / 5;
const HOP_TICKS: u32 = TICK_HZ * 32 / 100;
const LANDED_TICKS: u32 = TICK_HZ * 3 / 2;
pub const PARTY_ROUNDS: u32 = 10;
pub const MIN_PARTY_ROUNDS: u8 = 10;
pub const MAX_PARTY_ROUNDS: u8 = 30;
/// Rounds in the sandbox: enough that it never ends on its own.
pub const SANDBOX_ROUNDS: u32 = 999;
/// How long after landing a person has to take their vacuum out, in ticks.
const VACUUM_OFFER_TICKS: u32 = 4 * 60;

/// What the sandbox's tools do to whoever uses them.
#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum DevAction {
    CandyVan,
    Crawler,
    Finale,
    Give { item: Item },
    Coins { coins: i32 },
    Heal,
    /// Hands a prize to you, or with `seat` to anyone, so stealing one can be tried.
    Prize {
        #[serde(default)]
        seat: Option<u8>,
    },
    /// Puts a token on a space: your own, or with `seat`, anyone's, like a bot dragged there.
    Teleport {
        space: u8,
        #[serde(default)]
        seat: Option<u8>,
    },
    /// The zombie catches you, or with `seat` anyone, and knocks them out, so a knockout can be seen.
    ZombieKill {
        #[serde(default)]
        seat: Option<u8>,
    },
    Exit,
    /// A city sandbox tool, such as spawning a dummy or starting an arrest.
    City { tool: crate::city_heist::CityTool },
    /// Leaves this sandbox for the free-roam city, as officer or crew.
    CitySandbox { police: bool },
    /// Leaves this sandbox for the board sandbox.
    BoardSandbox,
    /// Plays one bout straight away, with no ballot.
    Bout { key: String },
}

#[cfg(test)]
mod body_bout_tests {
    use super::*;

    #[test]
    fn bout_contestants_freeze_validated_build() {
        let mut room = Room::new("build-room", 2);
        room.connect("alice", "Alice", "").unwrap();
        let mut costume = crate::roster::Costume::default();
        costume.body_width = Some(1.4);
        room.apply_costume("alice", costume);
        let contestant = room.contestants(true).remove(0);
        assert_eq!(contestant.body_width, 1.4);
        assert_eq!(contestant.pet, 4);
    }
    fn seated(room: &Room, user: &str) -> Value {
        let seat = room.members.iter().find(|m| m.user_id == user).unwrap().seat;
        room.snapshot().unwrap()["players"].as_array().unwrap().iter()
            .find(|player| player["seat"].as_u64() == Some(u64::from(seat))).cloned()
            .unwrap_or(Value::Null)
    }
    fn state(room: &Room, user: &str) -> &'static str {
        room.view().members.iter().find(|m| m.user_id == user).unwrap().crownfall
    }
    /// A Crownfall room in which everyone named has sat down, in order.
    fn crownfall_room(name: &str, key: &str, people: &[&str]) -> Room {
        let mut room = Room::new(name, 3);
        for person in people { room.connect(person, person, "").unwrap(); }
        room.choose_game(people[0], key).unwrap();
        room.start(people[0]).unwrap();
        for person in &people[1..] { room.crownfall_join(person, &[], None).unwrap(); }
        room
    }
    /// Everyone seated locks the champion on their card and the host starts.
    fn lock_and_begin(room: &mut Room, people: &[&str]) {
        for person in people {
            let champion = seated(room, person)["champ"].as_u64().unwrap() as f32;
            room.queue_fire(person, champion, 1.0);
        }
        room.step();
        room.crownfall_begin(people[0]).unwrap();
        for _ in 0..TICK_HZ * 10 {
            if room.snapshot().unwrap()["draft"] == false { break; }
            room.step();
        }
        assert_eq!(room.snapshot().unwrap()["draft"], false, "the match did not start");
    }
    /// One person's Rush by every way into it: an online lobby, the native
    /// practice room with its bots, and a room that has just run the lesson.
    fn solo_rushes() -> Vec<Room> {
        let online = crownfall_room("rush-online", crate::pet_arena::SHORT_KEY, &["alice"]);
        let mut practice = Room::new("rush-practice", 3);
        practice.enable_native_mode();
        practice.connect("alice", "alice", "").unwrap();
        for _ in 0..3 { practice.add_bot("alice").unwrap(); }
        practice.choose_game("alice", crate::pet_arena::SHORT_KEY).unwrap();
        practice.crownfall_start_when_ready(true);
        practice.start("alice").unwrap();
        let mut after = Room::new("rush-after-lesson", 3);
        after.connect("alice", "alice", "").unwrap();
        for _ in 0..3 { after.add_bot("alice").unwrap(); }
        after.start_crownfall_lesson("alice").unwrap();
        assert!(after.snapshot().unwrap()["lesson"].is_object());
        after.crownfall_end("alice").unwrap();
        after.start("alice").unwrap();
        let mut rooms = vec![online, practice, after];
        for room in &mut rooms {
            let champion = seated(room, "alice")["champ"].as_u64().unwrap() as f32;
            room.queue_fire("alice", champion, 1.0);
            room.step();
            let _ = room.crownfall_begin("alice");
            for _ in 0..TICK_HZ * 10 {
                if room.snapshot().unwrap()["draft"] == false { break; }
                room.step();
            }
            assert_eq!(room.snapshot().unwrap()["draft"], false);
        }
        rooms
    }
    #[test]
    fn a_solo_rush_is_never_the_lesson_and_its_towers_lose_health_only_to_hits() {
        for (name, mut room) in ["online", "practice", "after the lesson"].into_iter()
            .zip(solo_rushes()) {
            let game = room.snapshot().unwrap();
            assert_eq!(game["game"], crate::pet_arena::SHORT_KEY, "{name}");
            assert!(game["lesson"].is_null(), "{name} became the lesson");
            assert!(game["overtime_in"].as_f64().is_some(), "{name}");
            let alice = seated(&room, "alice");
            assert!(alice["level"] != u64::from(crate::pet_arena::LESSON_LEVEL), "{name}");
            let towers = |room: &Room| room.snapshot().unwrap()["towers"].as_array().unwrap()
                .iter().map(|t| (t["team"].clone(), t["tier"].clone(), t["hp"].as_f64().unwrap()))
                .collect::<Vec<_>>();
            let mut hits = 0;
            for _ in 0..TICK_HZ * 600 {
                if room.phase != Phase::Playing { break; }
                let before = towers(&room);
                let events = room.step();
                if room.phase != Phase::Playing { break; }
                for ((team, tier, was), (_, _, now)) in before.into_iter().zip(towers(&room)) {
                    if was == now { continue; }
                    let lost = events.iter().filter(|e| e["kind"] == "crownfall_tower_hit"
                        && e["team"] == team && e["tier"] == tier)
                        .map(|e| e["damage"].as_f64().unwrap()).sum::<f64>();
                    assert!((was - now - lost).abs() < 0.01, "{name}: {} lost, hits {lost}",
                        was - now);
                    hits += 1;
                }
                assert!(!events.iter().any(|e| e["crumbled"] == true), "{name}");
            }
            assert!(hits > 0, "{name}: the bots hit a tower");
        }
    }
    #[test]
    fn a_portal_duel_keeps_the_room_in_its_match_and_hands_it_back() {
        let mut room = crownfall_room("crownfall-portal", crate::pet_arena::KEYS[1], &["ada"]);
        lock_and_begin(&mut room, &["ada"]);
        let seat = room.seat_of("ada");
        let before = room.snapshot().unwrap();
        let champions = |game: &Value| game["players"].as_array().unwrap().iter()
            .map(|p| (p["seat"].clone(), p["champ"].clone(), p["team"].clone())).collect::<Vec<_>>();
        assert!(room.qa_portal_duel("ada", None));
        let duel = room.snapshot_for(seat).unwrap();
        assert_eq!(duel["crownfall_side"], "portal");
        let mut back = false;
        for _ in 0..TICK_HZ * 40 {
            let events = room.step();
            assert_eq!(room.phase, Phase::Playing);
            assert_eq!(state(&room, "ada"), "playing");
            assert!(room.game.is_some());
            if events.iter().any(|e| e["kind"] == "crownfall_portal_result") { back = true; break; }
        }
        assert!(back, "the duel never ended");
        let game = room.snapshot_for(seat).unwrap();
        assert!(game["crownfall_side"].is_null());
        assert_eq!(game["game"], crate::pet_arena::KEYS[1]);
        assert_eq!(game["draft"], false);
        assert_eq!(state(&room, "ada"), "playing");
        assert!(game["summary"].is_null() && game["ending"].is_null(), "the match is not over");
        assert!(game["time"].as_f64() > before["time"].as_f64(), "the same match ran on");
        assert_eq!(champions(&game), champions(&before), "nobody was reseated or redrafted");
        assert!(room.view().crownfall_ended_by.is_none());
    }
    #[test]
    fn starting_crownfall_opens_a_room_that_seats_only_the_host() {
        for (key, seats) in [(crate::pet_arena::KEYS[1], 8), (crate::pet_arena::SHORT_KEY, 6)] {
            let mut room = Room::new("crownfall-room", 3);
            for name in ["ada", "brook", "cy", "dee", "eli"] { room.connect(name, name, "").unwrap(); }
            room.add_bot("ada").unwrap();
            room.choose_game("ada", key).unwrap();
            assert_eq!(room.start("brook"), Err(RoomError::NotHost));
            room.start("ada").unwrap();
            assert_eq!(room.phase, Phase::Playing, "no countdown: the room is open at once");
            assert_eq!(room.members.len(), 5, "the room seats no bots of its own");
            assert!(room.members.iter().all(|m| m.in_round == (m.user_id == "ada")));
            let game = room.snapshot().unwrap();
            let players = game["players"].as_array().unwrap();
            assert_eq!(players.len(), seats);
            assert_eq!(players.iter().filter(|p| p["bot"] == false).count(), 1);
            assert_eq!(players.iter().filter(|p| p["phantom"] == true).count(), seats - 1);
            assert!(game["draft"] == true && game["draft_flow"]["open"] == true
                && game["draft_flow"]["bots_locked"] == false);
            let host = seated(&room, "ada");
            assert!(host["team"] == 0 && host["selected"] == false && host["suggested"] == true);
            assert_eq!(state(&room, "ada"), "playing");
            assert!(["brook", "cy", "dee", "eli"].iter().all(|user| state(&room, user) == "out"));
            assert_eq!(room.view().crownfall_starter.as_deref(), Some("ada"));

            // Two sit down, one watches, one does nothing at all.
            room.crownfall_join("brook", &[1, 0], None).unwrap();
            room.crownfall_join("cy", &[], None).unwrap();
            room.crownfall_watch("dee").unwrap();
            for _ in 0..TICK_HZ * 50 { room.step(); }
            assert_eq!(room.snapshot().unwrap()["draft"], true, "untimed until the host starts");
            assert_eq!(["ada", "brook", "cy", "dee", "eli"].map(|user| state(&room, user)),
                ["playing", "playing", "playing", "watching", "out"]);
            assert!(room.members.iter().all(|m| m.in_round == ["ada", "brook", "cy"]
                .contains(&m.user_id.as_str())));
            if key == crate::pet_arena::KEYS[1] {
                assert!(seated(&room, "brook")["position"] == 1 && seated(&room, "brook")["reason"] == "played");
            }
            assert!(seated(&room, "eli").is_null() && seated(&room, "dee").is_null());
            assert_eq!(room.crownfall_begin("brook"), Err(RoomError::NotHost));
            lock_and_begin(&mut room, &["ada", "brook", "cy"]);
            let players = room.snapshot().unwrap()["players"].as_array().unwrap().clone();
            assert_eq!(players.iter().filter(|p| p["bot"] == false).count(), 3);
            assert!(room.members.iter().find(|m| m.user_id == "eli").is_some_and(|m| !m.in_round));
            // Someone who is not playing is sent the whole match, both teams.
            let eli = room.seat_of("eli");
            assert!(room.snapshot_for(eli).unwrap()["players"].as_array().unwrap().iter()
                .all(|player| player["hidden"] != true));
            room.crownfall_leave("dee").unwrap();
            assert_eq!(state(&room, "dee"), "out");
            assert_eq!(room.crownfall_leave("eli"), Err(RoomError::NotInMatch));
        }
    }
    #[test]
    fn crownfall_puts_friends_on_one_side_against_bots() {
        let room = crownfall_room("crownfall-friends", crate::pet_arena::KEYS[1], &["alice", "bob", "cara"]);
        let game = room.snapshot().unwrap();
        let players = game["players"].as_array().unwrap();
        assert_eq!(players.len(), 8);
        assert!(players.iter().filter(|p| p["bot"] == false).all(|p| p["team"] == 0));
        assert_eq!(players.iter().filter(|p| p["bot"] == false).count(), 3);
        assert_eq!(players.iter().filter(|p| p["bot"] == true && p["team"] == 1).count(), 4);
    }
    #[test]
    fn a_fifth_friend_cannot_sit_while_the_host_keeps_friends_together() {
        let mut room = Room::new("crownfall-five", 3);
        for name in ["a", "b", "c", "d", "e"] { room.connect(name, name, "").unwrap(); }
        room.choose_game("a", crate::pet_arena::KEYS[1]).unwrap();
        room.crownfall_setup("a", Some(false)).unwrap();
        room.start("a").unwrap();
        for name in ["b", "c", "d"] { room.crownfall_join(name, &[], None).unwrap(); }
        let refused = room.crownfall_join("e", &[], None).unwrap_err();
        assert_eq!(refused.to_string(), "Every seat on Blue is taken. The host can switch to two teams.");
        assert!(!room.members.iter().any(|m| m.user_id == "e" && m.in_round));
        // The host opens the other side from the room; then the fifth sits on Red.
        assert_eq!(room.crownfall_setup("b", Some(true)), Err(RoomError::NotHost));
        room.crownfall_setup("a", Some(true)).unwrap();
        assert!(room.view().crownfall_split);
        room.crownfall_join("e", &[], None).unwrap();
        assert_eq!(seated(&room, "e")["team"], 1);
        // Going back to one side has nowhere to put them, and says so.
        let refused = room.crownfall_setup("a", Some(false)).unwrap_err();
        assert_eq!(refused.to_string(),
            "Blue has 0 open seats and Red has 1 person. Someone has to leave first.");
        assert!(room.view().crownfall_split && seated(&room, "e")["team"] == 1);
        room.crownfall_leave("d").unwrap();
        room.crownfall_setup("a", Some(false)).unwrap();
        assert!(!room.view().crownfall_split && seated(&room, "e")["team"] == 0);
    }
    #[test]
    fn the_crownfall_setup_card_splits_the_lobby_and_party_contests_are_not_a_choice() {
        let mut room = Room::new("crownfall-setup", 3);
        for name in ["a", "b", "c", "d"] { room.connect(name, name, "").unwrap(); }
        room.choose_game("a", crate::pet_arena::KEYS[1]).unwrap();
        assert_eq!(room.crownfall_setup("b", Some(true)), Err(RoomError::NotHost));
        assert!(!room.view().crownfall_split, "four friends share a side by default");
        room.crownfall_setup("a", Some(true)).unwrap();
        assert!(room.view().crownfall_split);
        let view = serde_json::to_value(room.view()).unwrap();
        assert!(view.get("crownfall_party_contests").is_none());
        room.start("a").unwrap();
        for name in ["b", "c", "d"] { room.crownfall_join(name, &[], None).unwrap(); }
        let people = |room: &Room, team: u64| room.snapshot().unwrap()["players"].as_array().unwrap()
            .iter().filter(|p| p["bot"] == false && p["team"] == team).count();
        assert_eq!((people(&room, 0), people(&room, 1)), (2, 2));
        assert_eq!(room.snapshot().unwrap()["portal"]["on"], true);

        // Five people split without being asked; bots play the lobby's level
        // as one of Crownfall's three difficulties.
        let mut room = Room::new("crownfall-setup-five", 3);
        for name in ["a", "b", "c", "d", "e"] { room.connect(name, name, "").unwrap(); }
        room.choose_game("a", crate::pet_arena::KEYS[1]).unwrap();
        assert!(room.view().crownfall_split);
        room.choose_skill("a", "relaxed").unwrap();
        room.start("a").unwrap();
        for name in ["b", "c", "d", "e"] { room.crownfall_join(name, &[], None).unwrap(); }
        assert_eq!((people(&room, 0), people(&room, 1)), (3, 2));
        assert_eq!(room.snapshot().unwrap()["portal"]["on"], true, "Clash always has them");
        // The host may still change the bots in the open room, and nobody else.
        assert_eq!(room.snapshot().unwrap()["draft_flow"]["bot_skill"], 0.35f32);
        assert_eq!(room.choose_skill("b", "sharp"), Err(RoomError::NotHost));
        room.choose_skill("a", "sharp").unwrap();
        assert_eq!(room.snapshot().unwrap()["draft_flow"]["bot_skill"], 0.95f32);

        let mut room = Room::new("crownfall-setup-rush", 3);
        room.connect("a", "a", "").unwrap();
        room.choose_game("a", crate::pet_arena::SHORT_KEY).unwrap();
        room.start("a").unwrap();
        assert_eq!(room.snapshot().unwrap()["portal"]["on"], false, "Rush never does");
        assert_eq!(crate::pet_arena::lobby_skill(0.15), 0.35);
        assert_eq!(crate::pet_arena::lobby_skill(0.4), 0.7);
        assert_eq!(crate::pet_arena::lobby_skill(1.0), 0.95);
    }
    #[test]
    fn crownfall_rush_fits_the_bout_vote_and_fills_its_own_bots() {
        let spec = BOUTS.iter().find(|spec| spec.key == crate::pet_arena::SHORT_KEY).unwrap();
        assert!(NATIVE_BOUTS.contains(&spec.key));
        assert!((2..=10).all(|players| spec.fits(players)));
        assert!(!spec.fits(11));
        for people in 1..=3 {
            let names = (0..people).map(|index| format!("p{index}")).collect::<Vec<_>>();
            let names = names.iter().map(String::as_str).collect::<Vec<_>>();
            let room = crownfall_room("crownfall-rush", crate::pet_arena::SHORT_KEY, &names);
            assert_eq!(room.members.len(), people, "the room seats no extra bots");
            let game = room.snapshot().unwrap();
            let players = game["players"].as_array().unwrap();
            assert_eq!(players.len(), 6);
            assert_eq!(players.iter().filter(|p| p["phantom"] == true).count(), 6 - people);
            assert!(players.iter().filter(|p| p["bot"] == false).all(|p| p["team"] == 0));
            assert_eq!(game["short"], true);
        }
    }
    #[test]
    fn crownfall_duel_is_two_people_or_one_against_a_bot() {
        let spec = BOUTS.iter().find(|spec| spec.key == crate::pet_arena::DUEL_KEY).unwrap();
        assert!(NATIVE_BOUTS.contains(&spec.key));
        assert!(spec.fits(2) && !spec.fits(3));
        let mut alone = crownfall_room("crownfall-duel-alone", crate::pet_arena::DUEL_KEY, &["alice"]);
        assert_eq!(alone.members.len(), 1, "the room seats no extra bots");
        let game = alone.snapshot().unwrap();
        assert_eq!(game["game"], crate::pet_arena::DUEL_KEY);
        let players = game["players"].as_array().unwrap();
        assert_eq!(players.len(), 2);
        assert_eq!(players.iter().filter(|p| p["phantom"] == true).count(), 1);
        assert_eq!(game["portal"]["on"], false);
        lock_and_begin(&mut alone, &["alice"]);
        assert_eq!(seated(&alone, "alice")["team"], 0);

        let mut pair = Room::new("crownfall-duel-pair", 3);
        pair.connect("alice", "Alice", "").unwrap();
        pair.connect("bob", "Bob", "").unwrap();
        pair.choose_game("alice", crate::pet_arena::DUEL_KEY).unwrap();
        pair.start("alice").unwrap();
        pair.crownfall_join("bob", &[], None).unwrap();
        lock_and_begin(&mut pair, &["alice", "bob"]);
        let game = pair.snapshot().unwrap();
        let players = game["players"].as_array().unwrap();
        assert_eq!(players.len(), 2);
        assert!(players.iter().all(|p| p["bot"] == false), "no bot when two people are here");
        assert_ne!(seated(&pair, "alice")["team"], seated(&pair, "bob")["team"]);

        let mut crowd = Room::new("crownfall-duel-crowd", 3);
        for name in ["a", "b", "c"] { crowd.connect(name, name, "").unwrap(); }
        assert!(crowd.choose_game("a", crate::pet_arena::DUEL_KEY).is_err());

        let mut stale = Room::new("crownfall-duel-stale", 3);
        stale.connect("alice", "Alice", "").unwrap();
        for _ in 0..3 { stale.add_bot("alice").unwrap(); }
        stale.choose_city("alice", 1, 3, true).unwrap();
        stale.choose_game("alice", crate::pet_arena::DUEL_KEY).unwrap();
        assert_eq!(stale.members.len(), 1);
        assert!(!stale.city_mode && !stale.party_mode);
        stale.start("alice").unwrap();
        assert_eq!(stale.snapshot().unwrap()["game"], crate::pet_arena::DUEL_KEY);
    }
    #[test]
    fn the_host_switches_the_open_room_between_clash_rush_and_duel() {
        use crate::pet_arena::{DUEL_KEY, KEYS, SHORT_KEY};
        let mut lobby = Room::new("crownfall-format-lobby", 3);
        for name in ["a", "b"] { lobby.connect(name, name, "").unwrap(); }
        lobby.choose_game("a", KEYS[1]).unwrap();
        assert_eq!(lobby.crownfall_format("b", SHORT_KEY), Err(RoomError::NotHost));
        assert_eq!(lobby.crownfall_format("a", KEYS[0]), Err(RoomError::UnknownMinigame));
        lobby.crownfall_format("a", DUEL_KEY).unwrap();
        assert_eq!(lobby.minigame, DUEL_KEY, "in the lobby it is the lobby's game");

        let mut room = crownfall_room("crownfall-format", KEYS[1], &["a", "b"]);
        room.connect("c", "c", "").unwrap();
        room.crownfall_watch("c").unwrap();
        assert_eq!(room.crownfall_format("b", SHORT_KEY), Err(RoomError::NotHost));
        assert_eq!(room.crownfall_format("a", "pet_nope"), Err(RoomError::UnknownMinigame));
        room.crownfall_format("a", SHORT_KEY).unwrap();
        let game = room.snapshot().unwrap();
        assert_eq!((game["game"].as_str(), game["players"].as_array().unwrap().len()),
            (Some(SHORT_KEY), 6));
        assert!(["a", "b"].iter().all(|user| state(&room, user) == "playing"),
            "everyone who had joined sits down again");
        assert_eq!(state(&room, "c"), "watching");
        assert_eq!(room.crownfall_format("a", DUEL_KEY), Err(RoomError::TooManyPlayers),
            "three people do not fit a Duel");
        room.crownfall_leave("c").unwrap();
        room.disconnect("c");
        room.members.retain(|m| m.user_id != "c");
        room.crownfall_format("a", DUEL_KEY).unwrap();
        let game = room.snapshot().unwrap();
        assert_eq!(game["game"], DUEL_KEY);
        assert_ne!(seated(&room, "a")["team"], seated(&room, "b")["team"], "a Duel is always split");
        room.crownfall_format("a", DUEL_KEY).unwrap();

        lock_and_begin(&mut room, &["a", "b"]);
        assert_eq!(room.crownfall_format("a", KEYS[1]), Err(RoomError::WrongPhase),
            "once the match starts the format stays");
    }
    #[test]
    fn a_late_arrival_joins_a_running_match_through_a_bot_seat() {
        for key in [crate::pet_arena::KEYS[1], crate::pet_arena::SHORT_KEY] {
            let mut room = crownfall_room("crownfall-late", key, &["alice"]);
            lock_and_begin(&mut room, &["alice"]);
            let seat = room.connect("bob", "Bob", "").unwrap();
            let fighters = room.snapshot().unwrap()["players"].as_array().unwrap().len();
            assert!(room.members.iter().any(|m| m.user_id == "bob" && !m.in_round),
                "arriving seats nobody: they are asked");
            assert!(seated(&room, "bob").is_null());
            assert_eq!(room.snapshot().unwrap()["late_join"]["open"], true);
            room.crownfall_join("bob", &[], None).unwrap();
            assert_eq!(state(&room, "bob"), "playing");
            let mut joined = None;
            for _ in 0..TICK_HZ * 22 {
                let events = room.step();
                joined = joined.or_else(|| events.iter()
                    .find(|event| event["kind"] == "crownfall_seat_joined").cloned());
                if joined.is_some() { break; }
            }
            let joined = joined.expect("the bot's seat was never handed over");
            assert!(joined["seat"] == seat && joined["late"] == true);
            let player = seated(&room, "bob");
            assert!(player["bot"] == false && player["phantom"] == false && player["selected"] == true);
            assert_eq!(player["team"], 0, "beside the friend already playing");
            assert_eq!(room.snapshot().unwrap()["players"].as_array().unwrap().len(), fighters);
        }
    }
    #[test]
    fn a_hosted_room_starts_only_its_own_game_whatever_the_lobby_sends() {
        for (key, start_party) in [(crate::pet_arena::KEYS[1], true), (crate::pet_arena::SHORT_KEY, false)] {
            let mut room = Room::new("pinned", 3);
            room.host_game(key).unwrap();
            room.connect("alice", "Alice", "").unwrap();
            room.connect("bob", "Bob", "").unwrap();
            room.prefer_game("race");
            assert!(room.view().hosted && !room.view().party_mode);
            assert_eq!(room.choose_game("alice", "race"), Err(RoomError::Hosted));
            assert_eq!(room.choose_game("alice", key), Ok(()));
            assert_eq!(room.choose_mode("alice", true), Err(RoomError::Hosted));
            assert_eq!(room.choose_city("alice", 0, 3, true), Err(RoomError::Hosted));
            assert_eq!(room.start_city("alice", false), Err(RoomError::Hosted));
            assert_eq!(room.start_city_sandbox("alice", true), Err(RoomError::Hosted));
            assert_eq!(room.start_party("bob"), Err(RoomError::NotHost));
            if start_party { room.start_party("alice").unwrap(); } else { room.start("alice").unwrap(); }
            let mut phases = vec!["lobby"];
            for _ in 0..TICK_HZ * 12 {
                room.step();
                let name = match room.phase {
                    Phase::Lobby => "lobby",
                    Phase::Countdown { .. } => "countdown",
                    Phase::Playing => "playing",
                    _ => "other",
                };
                if phases.last() != Some(&name) { phases.push(name); }
            }
            assert_eq!(phases, ["lobby", "playing"], "{key}");
            assert_eq!(room.snapshot().unwrap()["game"], key);
            assert_eq!(room.snapshot().unwrap()["draft"], true);
        }
    }
    #[test]
    fn crownfall_room_keeps_two_human_drafts_and_orders_separate() {
        let mut room = crownfall_room("crownfall-two-humans", crate::pet_arena::KEYS[1], &["alice", "bob"]);
        assert_eq!(room.phase, Phase::Playing);
        let alice = room.members.iter().find(|member| member.user_id == "alice").unwrap().seat;
        let bob = room.members.iter().find(|member| member.user_id == "bob").unwrap().seat;
        room.queue_fire("alice", 3.0, 1.0);
        room.queue_fire("bob", 5.0, 1.0);
        room.set_arena_target("alice", Some(ArenaTarget::Crown));
        room.step();
        let alice_view = room.snapshot_for(Some(alice)).unwrap();
        let bob_view = room.snapshot_for(Some(bob)).unwrap();
        assert_eq!(alice_view["game"], "pet_teamfight");
        let selected = |view: &Value, seat: u8| view["players"].as_array().unwrap().iter()
            .find(|player| player["seat"].as_u64() == Some(u64::from(seat)))
            .unwrap().clone();
        assert_eq!(selected(&alice_view, alice)["champ"], 3);
        assert_eq!(selected(&bob_view, bob)["champ"], 5);
        assert_eq!(selected(&alice_view, alice)["team"], selected(&bob_view, bob)["team"]);
        assert_eq!(selected(&alice_view, alice)["selected"], true);
        assert_eq!(selected(&bob_view, bob)["selected"], true);
        assert_eq!(alice_view["commanded_target"]["kind"], "crown");
        assert!(bob_view["commanded_target"].is_null());
    }
    #[test]
    fn room_give_props_validates_self_bot_duplicates_and_resets_per_match() {
        let mut room = Room::new("props-room", 7);
        let alice_seat = room.connect("alice", "Alice", "").unwrap();
        let bob_seat = room.connect("bob", "Bob", "").unwrap();
        room.add_bot("alice").unwrap();
        let bot_seat = room.members.iter().find(|m| m.is_bot).unwrap().seat;

        // Reject self-vote
        assert!(matches!(
            room.give_props("alice", alice_seat, "gg"),
            Err(RoomError::InvalidProps(_))
        ));
        // Reject bot target
        assert!(matches!(
            room.give_props("alice", bot_seat, "gg"),
            Err(RoomError::InvalidProps(_))
        ));
        // Reject unknown kind
        assert!(matches!(
            room.give_props("alice", bob_seat, "invalid"),
            Err(RoomError::InvalidProps(_))
        ));

        // Valid props from alice -> bob
        let res = room.give_props("alice", bob_seat, "clutch").unwrap();
        assert_eq!(res.giver_seat, alice_seat);
        assert_eq!(res.target_seat, bob_seat);
        assert_eq!(res.kind, crate::ranked::PropsKind::Clutch);
        let bob_counts = res.counts.iter().find(|c| c.seat == bob_seat).unwrap();
        assert_eq!(bob_counts.clutch, 1);
        assert_eq!(bob_counts.total, 1);
        assert_eq!(bob_counts.lifetime_total, 1);

        // Reject duplicate (alice -> bob) in same match
        assert!(matches!(
            room.give_props("alice", bob_seat, "gg"),
            Err(RoomError::InvalidProps(_))
        ));

        // Reset on new match start allows giving props again with new match_id
        let first_match_id = res.match_id.clone();
        room.start("alice").unwrap();
        let res2 = room.give_props("alice", bob_seat, "team_player").unwrap();
        assert_ne!(res2.match_id, first_match_id);
        let bob_counts2 = res2.counts.iter().find(|c| c.seat == bob_seat).unwrap();
        assert_eq!(bob_counts2.team_player, 1);
        assert_eq!(bob_counts2.clutch, 0);
        assert_eq!(bob_counts2.total, 1);
        assert_eq!(bob_counts2.lifetime_total, 2);
    }

    #[test]
    fn crownfall_orders_and_commands_reach_only_a_seated_persons_champion() {
        use crate::bout::{ArenaCommand, ArenaOrder};
        let mut room = Room::new("crownfall-orders", 3);
        let alice = room.connect("alice", "Alice", "").unwrap();
        room.connect("bob", "Bob", "").unwrap();
        room.choose_game("alice", crate::pet_arena::KEYS[1]).unwrap();
        room.arena_action("alice", ArenaAction::Command(ArenaCommand::DraftConfirm { champion: 7 }));
        room.start("alice").unwrap();
        let me = |room: &Room| room.snapshot_for(Some(alice)).unwrap()["players"]
            .as_array().unwrap().iter()
            .find(|player| player["seat"].as_u64() == Some(u64::from(alice))).unwrap().clone();
        room.step();
        assert_eq!(me(&room)["selected"], false, "commands sent before the room opened were dropped");
        room.arena_action("nobody", ArenaAction::Command(ArenaCommand::DraftConfirm { champion: 7 }));
        // Someone in the lobby who has not sat down has no champion to command.
        room.arena_action("bob", ArenaAction::Command(ArenaCommand::SwapAsk { seat: 0 }));
        room.arena_action("alice", ArenaAction::Command(ArenaCommand::DraftPreview { champion: 7 }));
        room.arena_action("alice", ArenaAction::Order { seq: 3,
            order: ArenaOrder::Move { x: -30.0, z: 5.0 } });
        let start = me(&room)["pet_x"].as_f64().unwrap();
        for _ in 0..30 { room.step(); }
        assert_eq!(me(&room)["champ"], 7);
        assert_eq!(me(&room)["selected"], false);
        assert!(room.snapshot().unwrap()["draft_flow"]["swaps"].as_array().unwrap().is_empty());
        assert_eq!(room.snapshot_for(Some(alice)).unwrap()["order_seq"], 3);
        assert!(me(&room)["pet_x"].as_f64().unwrap() > start + 1.0,
            "the champion walks with no input packets at all");
        room.arena_action("alice", ArenaAction::Order { seq: 4,
            order: ArenaOrder::Move { x: -36.0, z: 5.0 } });
        room.step();
        assert_eq!(room.snapshot_for(Some(alice)).unwrap()["order"]["kind"], "move");
        room.disconnect("alice");
        room.step();
        assert!(room.snapshot_for(Some(alice)).unwrap()["order"].is_null(),
            "a bot minding the seat does not follow the old order");
    }
    #[test]
    fn crownfall_stops_a_human_when_continuous_input_packets_stop() {
        let mut room = Room::new("crownfall-input-timeout", 3);
        let alice = room.connect("alice", "Alice", "").unwrap();
        room.choose_game("alice", crate::pet_arena::KEYS[1]).unwrap();
        room.start("alice").unwrap();
        room.queue_fire("alice", 3.0, 1.0);
        room.step();
        let x = |room: &Room| room.snapshot_for(Some(alice)).unwrap()["players"]
            .as_array().unwrap().iter()
            .find(|player| player["seat"].as_u64() == Some(u64::from(alice)))
            .unwrap()["pet_x"].as_f64().unwrap() as f32;
        room.set_input("alice", Stick { x: 1.0, z: 0.0 }, 0.0, 0.0, false, false);
        let start = x(&room);
        for _ in 0..BOUT_INPUT_GRACE_TICKS + 3 { room.step(); }
        let stopped = x(&room);
        assert!(stopped > start + 0.5);
        for _ in 0..12 { room.step(); }
        assert!((x(&room) - stopped).abs() < 0.001,
            "an old movement packet kept steering the champion");
        room.set_input("alice", Stick { x: -1.0, z: 0.0 }, 0.0, 0.0, false, false);
        room.step();
        assert!(x(&room) < stopped);
    }
    #[test]
    fn disconnected_crownfall_player_gets_bot_control_until_rejoining() {
        let mut room = crownfall_room("crownfall-reconnect", crate::pet_arena::KEYS[1], &["alice", "bob"]);
        let alice = room.seat_of("alice").unwrap();
        room.set_arena_target("alice", Some(ArenaTarget::Crown));
        room.disconnect("alice");
        assert!(room.members.iter().find(|member| member.seat == alice)
            .unwrap().arena_target.is_none());
        let bob_champ = seated(&room, "bob")["champ"].as_f64().unwrap() as f32;
        room.queue_fire("bob", bob_champ, 1.0);
        room.step();
        assert!(seated(&room, "alice")["absent"] == true && seated(&room, "alice")["selected"] == false,
            "the seat is held as she left it");
        // The host is away: Start passes to the person seated longest who is here.
        assert_eq!(room.view().crownfall_starter.as_deref(), Some("bob"));
        room.crownfall_begin("bob").unwrap();
        for _ in 0..600 {
            if room.snapshot().unwrap()["draft"] == false { break; }
            room.step();
        }
        assert_eq!(room.snapshot().unwrap()["draft"], false, "the room does not wait for her");
        assert_eq!(seated(&room, "alice")["selected"], true, "the champion on her card is confirmed");
        let position = |room: &Room| {
            let view = room.snapshot_for(Some(alice)).unwrap();
            let player = view["players"]
            .as_array().unwrap().iter()
            .find(|player| player["seat"].as_u64() == Some(u64::from(alice)))
            .unwrap();
            (player["pet_x"].as_f64().unwrap() as f32,
                player["pet_z"].as_f64().unwrap() as f32)
        };
        let idle = position(&room);
        // The gates stay shut for three seconds, then the bot walks out.
        for _ in 0..600 { room.step(); }
        let autopilot = position(&room);
        assert!((autopilot.0-idle.0).hypot(autopilot.1-idle.1) > 0.5,
            "the disconnected champion did not leave the spawn area");
        room.connect("alice", "Alice", "").unwrap();
        assert_eq!(room.view().crownfall_starter.as_deref(), Some("alice"));
        room.set_input("alice", Stick { x: 1.0, z: 0.0 }, 0.0, 0.0, false, false);
        let before = position(&room).0;
        room.step();
        assert!(position(&room).0 > before,
            "the rejoined player's input did not retake control");
    }
    #[test]
    fn a_seat_left_empty_in_the_open_room_is_freed_after_a_minute() {
        let mut room = crownfall_room("crownfall-away", crate::pet_arena::KEYS[1], &["alice", "bob"]);
        room.disconnect("bob");
        for _ in 0..TICK_HZ * 59 { room.step(); }
        assert!(seated(&room, "bob")["absent"] == true);
        assert!(seated(&room, "bob")["away_left"].as_f64().unwrap() < 2.0);
        assert!(room.members.iter().any(|m| m.user_id == "bob" && m.in_round));
        for _ in 0..TICK_HZ * 2 { room.step(); }
        assert!(seated(&room, "bob").is_null(), "the seat is a bot's again");
        assert!(room.members.iter().any(|m| m.user_id == "bob" && !m.in_round));
        assert_eq!(room.snapshot().unwrap()["players"].as_array().unwrap().iter()
            .filter(|p| p["bot"] == false).count(), 1);
        // Coming back later is a normal join.
        room.connect("bob", "Bob", "").unwrap();
        assert_eq!(state(&room, "bob"), "out");
        room.crownfall_join("bob", &[], None).unwrap();
        assert_eq!(seated(&room, "bob")["bot"], false);
    }
    #[test]
    fn crownfall_two_human_inputs_finish_with_consistent_private_results() {
        let mut room = crownfall_room("crownfall-two-clients-full-match", crate::pet_arena::KEYS[1], &["alice", "bob"]);
        let alice = room.seat_of("alice").unwrap();
        let bob = room.seat_of("bob").unwrap();
        lock_and_begin(&mut room, &["alice", "bob"]);

        let mut attacks = 0;
        let mut tower_hits = 0;
        let mut checked_views = 0;
        let mut rift_open_views = 0;
        let mut rift_captures = 0;
        for tick in 0..TICK_HZ * 2600 {
            for (user, seat) in [("alice", alice), ("bob", bob)] {
                let input = room.game.as_mut().unwrap().bot_input(seat, TICK_DT);
                room.set_input(user, input.stick, input.yaw, input.pitch,
                    input.jump, input.crouch);
                room.set_arena_target(user, input.arena_target);
                if input.fire { room.queue_fire(user, input.yaw, input.pitch); }
                if let Some(press) = input.press { room.queue_press(user, press); }
            }
            let events = room.step();
            attacks += events.iter().filter(|event| event["kind"] == "pet_arena_auto").count();
            tower_hits += events.iter().filter(|event|
                event["kind"] == "crownfall_tower_hit").count();
            if tick % (TICK_HZ * 5) == 0 && matches!(room.phase, Phase::Playing) {
                let a = room.snapshot_for(Some(alice)).unwrap();
                let b = room.snapshot_for(Some(bob)).unwrap();
                assert_eq!(a["towers"], b["towers"]);
                assert_eq!(a["crown_hp"], b["crown_hp"]);
                assert_eq!(a["rift"], b["rift"], "the Rift is public to both teams");
                if a["rift"]["open"] == true { rift_open_views += 1; }
                rift_captures = rift_captures.max(a["rift"]["captures"].as_u64().unwrap_or(0));
                for (view, seat) in [(&a, alice), (&b, bob)] {
                    if view["crownfall_side"] == "portal" {
                        assert_eq!(view["crownfall_side_game"]["party_trial"], true,
                            "only a whole-party trial takes non-roamer clients off the map");
                    } else {
                        assert_eq!(view["game"], "pet_teamfight",
                            "nothing takes a client off the map in standard play");
                        let own = view["players"].as_array().unwrap().iter()
                            .find(|player| player["seat"].as_u64() == Some(u64::from(seat)))
                            .unwrap();
                        assert_ne!(own["hidden"], true, "a client lost its own champion");
                        checked_views += 1;
                    }
                }
            }
            if matches!(room.phase, Phase::Results { .. }) { break; }
        }
        assert!(matches!(room.phase, Phase::Results { .. }),
            "two connected clients did not reach match results");
        assert!(attacks > 100 && tower_hits > 100,
            "the match ended without sustained combat and siege");
        assert!(checked_views >= 3, "private views were not checked during play");
        assert!(rift_open_views > 0 && rift_captures > 0,
            "the match never opened and captured the Crown Rift on the map");
        let played = room.last_bout.as_ref().unwrap();
        assert!(played.players.iter().any(|(user, place)| user == "alice" && *place > 0));
        assert!(played.players.iter().any(|(user, place)| user == "bob" && *place > 0));
    }
    #[test]
    fn only_the_host_ends_a_crownfall_match_and_everyone_is_back_in_the_lobby() {
        for key in [crate::pet_arena::KEYS[1], crate::pet_arena::SHORT_KEY] {
            for playing in [false, true] {
                let mut room = Room::new("crownfall-end", 3);
                for name in ["ada", "brook", "cy"] { room.connect(name, name, "").unwrap(); }
                room.choose_game("ada", key).unwrap();
                assert_eq!(room.crownfall_end("ada"), Err(RoomError::NotInMatch));
                room.start("ada").unwrap();
                room.crownfall_join("brook", &[], None).unwrap();
                room.crownfall_watch("cy").unwrap();
                if playing {
                    lock_and_begin(&mut room, &["ada", "brook"]);
                    for _ in 0..TICK_HZ * 2 { room.step(); }
                }
                let before = room.phase.clone();
                assert_eq!(room.crownfall_end("brook"), Err(RoomError::NotHost));
                assert_eq!(room.crownfall_end("cy"), Err(RoomError::NotHost));
                assert_eq!(room.phase, before, "a refused end changes nothing");
                assert!(room.members.iter().filter(|m| m.user_id != "cy").all(|m| m.in_round));
                room.crownfall_end("ada").unwrap();
                assert_eq!(room.phase, Phase::Lobby, "{key}");
                assert_eq!(room.members.len(), 3);
                assert!(room.members.iter().all(|m| !m.is_bot && !m.in_round && m.connected));
                assert!(["ada", "brook", "cy"].iter().all(|user| state(&room, user) == "out"));
                assert!(room.last_bout.is_none(), "no result is kept");
                assert_eq!(room.view().crownfall_ended_by.as_deref(), Some("ada"));
                assert_eq!(room.snapshot().unwrap()["draft"], true, "the lobby shows a fresh preview");
                room.start("ada").unwrap();
                assert_eq!(room.phase, Phase::Playing);
                assert!(room.view().crownfall_ended_by.is_none());
            }
        }
    }
    #[test]
    fn a_host_who_left_the_match_can_still_end_it() {
        let mut room = crownfall_room("crownfall-host-left", crate::pet_arena::KEYS[1], &["ada", "brook"]);
        lock_and_begin(&mut room, &["ada", "brook"]);
        room.crownfall_leave("ada").unwrap();
        for _ in 0..TICK_HZ { room.step(); }
        assert_eq!(room.phase, Phase::Playing, "the match goes on for the others");
        assert!(room.members.iter().any(|m| m.user_id == "brook" && m.in_round));
        assert_eq!(room.host_id.as_deref(), Some("ada"));
        assert_eq!(state(&room, "ada"), "out");
        room.crownfall_end("ada").unwrap();
        assert_eq!(room.phase, Phase::Lobby);
    }
    #[test]
    fn leaving_a_crownfall_match_hands_the_seat_to_a_bot_and_keeps_the_person_in_the_lobby() {
        for key in [crate::pet_arena::KEYS[1], crate::pet_arena::SHORT_KEY] {
            let mut room = Room::new("crownfall-leave", 3);
            let ada = room.connect("ada", "Ada", "").unwrap();
            let brook = room.connect("brook", "Brook", "").unwrap();
            room.choose_game("ada", key).unwrap();
            assert_eq!(room.crownfall_leave("brook"), Err(RoomError::NotInMatch));
            room.start("ada").unwrap();
            assert_eq!(room.crownfall_leave("brook"), Err(RoomError::NotInMatch), "not seated yet");
            room.crownfall_join("brook", &[], None).unwrap();

            // Before the start the seat goes back to a bot and the room stays open.
            room.crownfall_leave("brook").unwrap();
            let events = room.step();
            assert!(events.iter().any(|event| event["kind"] == "crownfall_player_left"
                && event["why"] == "left" && event["seat"] == brook));
            assert!(seated(&room, "brook").is_null() && state(&room, "brook") == "out");
            room.crownfall_leave("ada").unwrap();
            assert_eq!(room.phase, Phase::Playing, "{key}: an open room with nobody seated stays open");
            assert_eq!(room.crownfall_begin("ada").unwrap_err().to_string(), "Nobody has joined yet.");
            room.crownfall_join("ada", &[], None).unwrap();
            room.crownfall_join("brook", &[], None).unwrap();
            lock_and_begin(&mut room, &["ada", "brook"]);

            let fighters = room.snapshot().unwrap()["players"].as_array().unwrap().len();
            let held = seated(&room, "brook");
            room.crownfall_leave("brook").unwrap();
            assert_eq!(room.crownfall_leave("brook"), Err(RoomError::NotInMatch));
            let events = room.step();
            let left = events.iter().find(|event| event["kind"] == "crownfall_player_left")
                .expect("the leave is announced");
            assert_eq!(left["why"], "left");
            assert_eq!(left["seat"], brook);
            let bot_seat = left["bot_seat"].as_u64().unwrap();
            assert!(seated(&room, "brook").is_null(), "{key}: the person's seat number is free");
            let game = room.snapshot().unwrap();
            let players = game["players"].as_array().unwrap();
            assert_eq!(players.len(), fighters);
            let bot = players.iter().find(|player| player["seat"].as_u64() == Some(bot_seat)).unwrap();
            assert!(bot["bot"] == true && bot["phantom"] == true && bot["absent"] == false);
            for field in ["champ", "team", "slot", "level", "items"] {
                assert_eq!(bot[field], held[field], "{key}: {field}");
            }
            let member = room.members.iter().find(|m| m.user_id == "brook").unwrap();
            assert!(member.connected && !member.in_round && member.seat == brook);
            assert_eq!(room.phase, Phase::Playing, "{key}: the match goes on for Ada");
            assert!(room.members.iter().any(|m| m.seat == ada && m.in_round));

            // The leaver takes the same seat back by joining late.
            room.crownfall_join("brook", &[], None).unwrap();
            for _ in 0..TICK_HZ * 22 {
                if !seated(&room, "brook").is_null() { break; }
                room.step();
            }
            let back = seated(&room, "brook");
            assert!(back["bot"] == false && back["champ"] == held["champ"] && back["slot"] == held["slot"]);
            room.crownfall_leave("brook").unwrap();

            // The last person to leave a running match ends it for the room.
            room.crownfall_leave("ada").unwrap();
            assert_eq!(room.phase, Phase::Lobby);
            assert!(room.members.iter().all(|m| !m.is_bot && !m.in_round));
            assert!(room.last_bout.is_none());
        }
    }
    #[test]
    fn crownfall_match_outlasts_a_leaver_and_returns_to_a_restartable_lobby() {
        let mut room = crownfall_room("crownfall-leaver", crate::pet_arena::KEYS[1], &["alice", "bob", "cara"]);
        let alice = room.seat_of("alice").unwrap();
        let bob = room.seat_of("bob").unwrap();
        lock_and_begin(&mut room, &["alice", "bob", "cara"]);

        for tick in 0..TICK_HZ * 2600 {
            if tick == TICK_HZ * 90 { room.disconnect("cara"); }
            for (user, seat) in [("alice", alice), ("bob", bob)] {
                let input = room.game.as_mut().unwrap().bot_input(seat, TICK_DT);
                room.set_input(user, input.stick, input.yaw, input.pitch,
                    input.jump, input.crouch);
                room.set_arena_target(user, input.arena_target);
                if input.fire { room.queue_fire(user, input.yaw, input.pitch); }
                if let Some(press) = input.press { room.queue_press(user, press); }
            }
            room.step();
            if matches!(room.phase, Phase::Results { .. }) { break; }
        }
        assert!(matches!(room.phase, Phase::Results { .. }),
            "the match did not finish after a player left");
        let played = room.last_bout.as_ref().unwrap();
        assert!(played.players.iter().any(|(user, place)| user == "cara" && *place > 0),
            "the leaver's seat was not ranked");

        while matches!(room.phase, Phase::Results { .. }) { room.step(); }
        assert_eq!(room.phase, Phase::Lobby);
        room.step();
        assert!(!room.members.iter().any(|member| member.user_id == "cara"),
            "the leaver still holds a lobby seat");
        assert!(room.members.iter().filter(|member| !member.is_bot)
            .all(|member| member.connected && !member.in_round));

        room.start("alice").unwrap();
        assert_eq!(room.members.len(), 2);
        assert_eq!(room.phase, Phase::Playing);
    }
    #[test]
    fn start_crownfall_watch_runs_all_bot_match_with_full_unfogged_observer_view_and_stays_open_while_watched() {
        for key in [crate::pet_arena::KEYS[1], crate::pet_arena::SHORT_KEY] {
            let mut room = Room::new("crownfall-watch", 7);
            let ada = room.connect("ada", "Ada", "").unwrap();
            room.choose_game("ada", key).unwrap();
            room.start_crownfall_watch("ada").unwrap();

            assert_eq!(room.phase, Phase::Playing);
            assert_eq!(state(&room, "ada"), "watching");
            let member = room.members.iter().find(|m| m.user_id == "ada").unwrap();
            assert!(member.watching && !member.in_round);

            let snap = room.snapshot_for(Some(ada)).expect("unfogged observer snapshot");
            assert_eq!(snap["draft"], false, "{key}: watch starts past open/draft");
            let players = snap["players"].as_array().unwrap();
            assert!(players.iter().all(|p| p["bot"] == true), "{key}: all seats are bots");
            assert!(players.iter().all(|p| p["seat"].as_u64() != Some(u64::from(ada))),
                "{key}: watcher is not seated in pet_arena.players");
            assert!(players.iter().all(|p| p["hidden"] != true),
                "{key}: watcher receives unfogged players");

            // Room watcher gets full unfiltered events while seat == None stays intersection-fogged.
            let target = players.iter().find(|p| p["team"] == 1).unwrap();
            let hidden_event = serde_json::json!({
                "kind": "crownfall_bite",
                "seat": target["seat"],
                "x": target["x"],
                "z": target["z"],
            });
            assert_eq!(room.events_for(Some(ada), std::slice::from_ref(&hidden_event)).len(), 1,
                "{key}: room watcher receives all events unfiltered");
            assert!(room.events_for(None, std::slice::from_ref(&hidden_event)).is_empty(),
                "{key}: external seat == None keeps intersection fog");

            // close_crownfall_if_empty keeps a live match running while a watcher is watching.
            room.close_crownfall_if_empty();
            assert_eq!(room.phase, Phase::Playing);

            // Stepping advances an all-bot match past gates cleanly.
            for _ in 0..(TICK_HZ * 10) { room.step(); }
            assert_eq!(room.phase, Phase::Playing);
            room.close_crownfall_if_empty();
            assert_eq!(room.phase, Phase::Playing);

            // Once the watcher leaves, the empty all-bot match closes to the lobby.
            room.crownfall_leave("ada").unwrap();
            assert_eq!(room.phase, Phase::Lobby);
        }

        // Also test a live match started by a player who leaves while a watcher watches.
        let mut live = crownfall_room("crownfall-watch-live", crate::pet_arena::SHORT_KEY, &["alice"]);
        live.connect("watcher", "Watcher", "").unwrap();
        live.crownfall_watch("watcher").unwrap();
        lock_and_begin(&mut live, &["alice"]);
        live.crownfall_leave("alice").unwrap();
        assert_eq!(live.phase, Phase::Playing, "watcher keeps live match open after player leaves");
        assert_eq!(state(&live, "watcher"), "watching");
        live.crownfall_leave("watcher").unwrap();
        assert_eq!(live.phase, Phase::Lobby, "closes once last watcher leaves");
    }

    #[test]
    fn cross_lobby_crownfall_locks_teams_starts_last_call_and_forbids_setup_or_end() {
        let mut room = Room::new("vs-test-1", 7);
        room.connect("alice", "Alice", "").unwrap();
        room.connect("bob", "Bob", "").unwrap();
        room.set_member_team_lock("alice", Some(0), Some("lobby-a".into()));
        room.set_member_team_lock("bob", Some(1), Some("lobby-b".into()));
        room.set_cross_lobby(true, true);
        room.start_cross_lobby_crownfall(crate::pet_arena::SHORT_KEY).unwrap();

        let view = room.view();
        assert!(view.cross_lobby);
        assert!(view.ranked);
        assert!(view.crownfall_split);
        assert_eq!(room.origin_lobby_of("alice"), Some("lobby-a"));
        assert_eq!(room.origin_lobby_of("bob"), Some("lobby-b"));
        assert_eq!(room.crownfall_setup("alice", Some(false)), Err(RoomError::Hosted));
        assert_eq!(room.crownfall_end("alice"), Err(RoomError::Hosted));

        let snap = room.snapshot().unwrap();
        assert_eq!(snap["draft"], true);
        assert!(snap["draft_flow"]["last_call"].as_f64().is_some());
        let alice = seated(&room, "alice");
        let bob = seated(&room, "bob");
        assert_eq!(alice["team"], 0);
        assert_eq!(alice["team_lock"], 0);
        assert_eq!(bob["team"], 1);
        assert_eq!(bob["team_lock"], 1);
    }

    #[test]
    fn return_to_lobby_works_before_start_or_when_no_humans_are_alive() {
        let mut room = Room::new("back-to-games", 19);
        room.connect("alice", "Alice", "").unwrap();
        room.connect("bob", "Bob", "").unwrap();
        room.choose_game("alice", "shooter").unwrap();
        room.start("alice").unwrap();
        assert!(matches!(room.phase, Phase::Practice { .. }));
        assert!(!room.game_started(), "practice is before the real bout starts");
        // Allowed before the game starts!
        room.return_to_lobby("alice").unwrap();
        assert_eq!(room.phase, Phase::Lobby);

        // Start again and advance into live Playing with two humans alive.
        room.start("alice").unwrap();
        room.ready("alice").unwrap();
        room.ready("bob").unwrap();
        for _ in 0..400 {
            room.step();
            if room.phase == Phase::Playing {
                break;
            }
        }
        assert_eq!(room.phase, Phase::Playing);
        assert!(room.game_started());
        assert!(room.any_human_alive());
        assert!(room.any_other_human_alive(Some("alice")));
        assert_eq!(
            room.return_to_lobby("alice"),
            Err(RoomError::WrongPhase),
            "cannot return while another human is still alive in play"
        );

        // Once Bob is out (only Alice remains alive), Alice can return to lobby!
        for member in &mut room.members {
            if member.user_id == "bob" {
                member.in_round = false;
            }
        }
        assert!(room.any_human_alive());
        assert!(!room.any_other_human_alive(Some("alice")));
        room.return_to_lobby("alice").unwrap();
        assert_eq!(room.phase, Phase::Lobby);
    }
}
pub const COVEN_KEY: &str = crate::coven::KEY;

/// True when a snapshot player entry represents a dead, knocked-out, or jailed player.
pub fn player_entry_eliminated(entry: &serde_json::Value) -> bool {
    entry["alive"] == false
        || entry["out"] == true
        || entry["gone"] == true
        || entry["eliminated"] == true
        || entry["jailed"] == true
        || entry["arrested"] == true
        || entry["hp"].as_f64().is_some_and(|hp| hp <= 0.0)
        || matches!(
            entry["state"].as_str(),
            Some("out" | "falling" | "crashed" | "dead" | "eliminated" | "jailed" | "arrested")
        )
}
const LOBBY_DROP_TICKS: u64 = TICK_HZ as u64 * 20;
const VOTE_TICKS: u32 = TICK_HZ * 12;
/// Bots wait a moment before voting so people see the ballot fill up.
const BOT_VOTE_TICKS: u32 = TICK_HZ * 2;
const VOTE_OPTIONS: usize = 3;

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(tag = "name", rename_all = "snake_case")]
pub enum Phase {
    Lobby,
    /// Taking turns on the Tawkathon board between bouts.
    Board,
    MapFinale,
    CityHeist,
    /// Everyone in the round picks the next bout from a few random ones.
    Vote {
        seconds: f32,
        options: Vec<&'static str>,
        votes: Vec<BoutVote>,
    },
    /// A card game at the table; its state travels per seat.
    Table,
    /// A free go at the bout before it counts: nothing is scored, and it
    /// starts over if it finishes. Ends when its time is up or everyone is ready.
    Practice {
        seconds: f32,
    },
    Countdown {
        seconds: f32,
    },
    Playing,
    Results {
        seconds: f32,
        placements: Vec<Vec<u8>>,
    },
    GameOver {
        seconds: f32,
        standings: Vec<Vec<u8>>,
    },
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct BoutVote {
    pub seat: u8,
    pub key: &'static str,
}

#[derive(Clone, Debug, Serialize)]
pub struct Member {
    pub user_id: String,
    pub name: String,
    pub avatar_url: String,
    pub character: String,
    pub costume: Option<crate::roster::Costume>,
    pub seat: u8,
    pub is_bot: bool,
    pub connected: bool,
    pub wins: u32,
    #[serde(skip)]
    pub stick: Stick,
    #[serde(skip)]
    input_tick:u64,
    #[serde(skip)]
    pub yaw: f32,
    #[serde(skip)]
    pub pitch: f32,
    #[serde(skip)]
    pub jump: bool,
    #[serde(skip)]
    pub crouch: bool,
    #[serde(skip)]
    pub arena_target: Option<ArenaTarget>,
    #[serde(skip)]
    pub aim_reach: f32,
    /// A shot asked for since the last tick, taken on the next one.
    #[serde(skip)]
    pub fire: bool,
    /// Taps waiting for their tick, handed to the bout one a tick in order.
    #[serde(skip)]
    pub presses: VecDeque<Press>,
    #[serde(skip)]
    pub away_since: Option<u64>,
    /// Seated for the round in progress; people who join mid-round wait.
    pub in_round: bool,
    /// Done practising, and ready for the bout to count.
    pub ready: bool,
    /// Watching the Crownfall match the room has open, without a seat in it.
    #[serde(skip)]
    watching: bool,
    /// In a Crownfall room: `playing`, `watching` or `out`.
    pub crownfall: &'static str,
    #[serde(skip)]
    pub unlocked: Option<Vec<usize>>,
    #[serde(skip)]
    pub unlocked_skins: Option<Vec<u8>>,
    #[serde(skip)]
    pub tickets: Option<i32>,
    /// Cross-lobby team lock: `Some(0)` (Blue) or `Some(1)` (Red).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_lock: Option<u8>,
    /// Origin lobby ID for cross-lobby matches (`ReturnHome`).
    #[serde(skip)]
    pub origin_lobby_id: Option<String>,
    /// Cached Snowdrift rank label (e.g. `"Glaze II"`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rank_label: Option<String>,
}
fn human_bout_input(member: &mut Member, tick: u64) -> Input {
    let fresh = tick.saturating_sub(member.input_tick) <= BOUT_INPUT_GRACE_TICKS;
    Input {
        stick: if fresh { member.stick } else { Stick::default() },
        yaw: member.yaw,
        // A queued shot carries its own aim, even when the last continuous
        // input packet is old. Held item and portal buttons do not.
        pitch: if fresh || member.fire { member.pitch } else { 0.0 },
        fire: member.fire,
        jump: fresh && member.jump,
        crouch: fresh && member.crouch,
        press: member.presses.pop_front(),
        arena_target: member.arena_target,
        reach: member.aim_reach,
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct FeedbackAsk {
    pub number: u32,
    pub key: &'static str,
    pub name: &'static str,
    /// The stars already given with a tap, while a note can still follow.
    pub rated: Option<u8>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RoomView {
    pub city_mode:bool,
    pub city_config:crate::city_heist::CityConfig,
    pub city:Option<crate::city_heist::CityView>,
    /// Players whose Tawks app is linked for proximity voice.
    pub voice_linked:Vec<String>,
    pub match_id: String,
    pub minigame: &'static str,
    pub minigame_name: &'static str,
    /// Every bout the room can play.
    pub bouts: Vec<BoutSpec>,
    pub opening_minigame:bool,
    pub minigame_rewards:Vec<crate::board::MinigameReward>,
    pub city_rewards:Vec<crate::city_heist::CityReward>,
    pub table_games: &'static [(&'static str, &'static str)],
    /// How hard the bots play, and the names to pick between.
    pub bot_skill: f32,
    pub bot_skill_name: &'static str,
    /// The Crownfall setup card: whether the lobby is split across both sides.
    pub crownfall_split: bool,
    /// Players per side selected for Snowdrift Showdown (1..=5, default 3).
    pub crownfall_side: u8,
    /// The screen name of the host who ended the last Crownfall match for
    /// everyone, until the next one starts.
    pub crownfall_ended_by: Option<String>,
    /// Who may press Start in the Crownfall room: the host, or while the
    /// host is away the person who has been seated longest.
    pub crownfall_starter: Option<String>,
    pub skills: &'static [(&'static str, f32)],
    /// The board the next Tawkathon is played on, and the boards to pick from.
    pub map: Map,
    pub maps: Vec<(Map, &'static str)>,
    pub host_id: Option<String>,
    pub phase: Phase,
    pub members: Vec<Member>,
    pub max_seats: usize,
    /// Present while a party is running.
    pub board: Option<BoardView>,
    /// The bout this seat can still rate, if they played the last one.
    pub feedback: Option<FeedbackAsk>,
    /// Set up for a whole Tawkathon rather than a single bout.
    pub party_mode: bool,
    /// The room was hosted for `minigame` alone; the lobby offers no other mode.
    pub hosted: bool,
    /// The one bout this lobby's game plays; nothing else can be picked.
    pub pinned: Option<&'static str>,
    pub rounds: u8,
    /// In a lobby set up for a Tawkathon, the board it would be played on, to
    /// look at before starting.
    pub preview_board: Option<BoardView>,
    /// A dev stack, where the host can open the sandbox; and whether this is it.
    pub dev_tools: bool,
    pub sandbox: bool,
    /// Cartoon gore and visual effects, on by default.
    pub mature: bool,
    /// Played in pairs, and who is paired with whom once the Tawkathon starts.
    pub pairs_on: bool,
    pub pairs: Vec<TeamSeat>,
    /// The fixed layout of the minigame's arena, for the client to build.
    pub setup: Value,
    /// Sides for the bout being played, when it is played in teams.
    pub teams: Vec<TeamSeat>,
    pub recording: Option<Recording>,
    pub cross_lobby: bool,
    pub ranked: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct TeamSeat {
    pub seat: u8,
    pub team: u8,
}

/// A recording of the room asked for by a member and filmed elsewhere.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Recording {
    pub by: String,
    pub by_user_id: String,
    pub since: i64,
    /// False until the recorder has the room on screen.
    pub live: bool,
}

#[derive(Debug, PartialEq)]
pub enum RoomError {
    Full,
    NotHost,
    WrongPhase,
    Taken,
    UnknownCharacter,
    UnknownMinigame,
    NotEnoughPlayers,
    TooManyPlayers,
    Board(BoardError),
    Table(String),
    /// Feedback for a bout this person did not play, or has rated already.
    NoFeedback,
    /// The sandbox and its tools are only on a dev stack.
    NoDevTools,
    InvalidCostume(&'static str),
    InvalidRounds,
    NativeUnsupported,
    /// The room was opened for one game and plays nothing else.
    Hosted,
    /// The lobby's game is one bout; another is picked in Minigames.
    Pinned,
    /// Leaving or ending a Crownfall match that this person is not in, or
    /// that is not being played.
    NotInMatch,
    /// The Crownfall room would not seat, start or rearrange, and why.
    Seat(crate::pet_arena::SeatError),
    InvalidProps(&'static str),
}

impl std::fmt::Display for RoomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            RoomError::Full => "The room is full.",
            RoomError::NotHost => "Only the host can do that.",
            RoomError::WrongPhase => "Wait for this round to finish.",
            RoomError::Taken => "Someone already picked that character.",
            RoomError::UnknownCharacter => "Unknown character.",
            RoomError::UnknownMinigame => "There is no such bout.",
            RoomError::NotEnoughPlayers => "Add another player or a bot first.",
            RoomError::TooManyPlayers => "That game seats four; the rest would have to watch.",
            RoomError::Board(e) => return e.fmt(f),
            RoomError::Table(why) => why,
            RoomError::NoFeedback => "There is no bout of yours to rate.",
            RoomError::NoDevTools => "The sandbox is only on a dev stack.",
            RoomError::InvalidCostume(why) => why,
            RoomError::InvalidRounds => "Choose between 10 and 30 rounds.",
            RoomError::Hosted => "This room only plays the game it was opened for.",
            RoomError::NativeUnsupported => "That game or board is not available in native Tawkathon yet.",
            RoomError::Pinned => "This lobby is playing one game. Pick another in Minigames.",
            RoomError::NotInMatch => "There is no Crownfall match of yours to leave or end.",
            RoomError::Seat(why) => return why.fmt(f),
            RoomError::InvalidProps(why) => why,
        })
    }
}

#[derive(Clone, Debug)]
pub struct GivePropsResult {
    pub match_id: String,
    pub giver_user_id: String,
    pub recipient_user_id: String,
    pub giver_seat: u8,
    pub target_seat: u8,
    pub kind: crate::ranked::PropsKind,
    pub counts: Vec<crate::ranked::SeatProps>,
}

/// A Tawkathon bout that has just been played, kept until the next one ends
/// so the people in it can rate it from the results and after.
#[derive(Clone, Debug)]
pub struct PlayedBout {
    /// Counts the bouts of this party from 1.
    pub number: u32,
    pub key: &'static str,
    /// The board round, or 0 for a bout played on its own.
    pub round: u32,
    /// Who played it, and where each finished, from 1.
    pub players: Vec<(String, usize)>,
}

/// A table game that just ended, by Tawks user id. Bots are left out.
#[derive(Clone, Debug, PartialEq)]
pub struct FinishedTable {
    /// Unique to this deal, so a rematch in the same room is a new game.
    pub id: String,
    pub key: &'static str,
    pub winners: Vec<String>,
    pub others: Vec<String>,
}

/// One person's rating of a bout, with what it needs to be filed.
#[derive(Clone, Debug)]
pub struct BoutFeedback {
    pub match_id: String,
    /// Names the Tawkathon this bout belonged to, uniquely even across
    /// restarts; each one files under its own ticket.
    pub party_id: String,
    pub bout: PlayedBout,
    pub user_id: String,
    pub name: String,
    pub place: usize,
    pub rating: u8,
    pub note: String,
    /// A note sent after the rating, which tops the reward up to a note's.
    pub follow_up: bool,
}

/// The longest note kept with a rating.
pub const FEEDBACK_NOTE_MAX: usize = 500;

pub struct Room {
    native_mode: bool,
    /// Who led each lone-role bout so far this party, oldest first.
    pub leads: Vec<u8>,
    pub city_mode:bool,
    pub city_config:crate::city_heist::CityConfig,
    pub city:Option<crate::city_heist::CityGame>,
    voice_linked:Vec<String>,
    pub match_id: String,
    /// Set on a dev stack: the host can open a sandbox, a board with no bouts
    /// where bots stand still as targets and items can be given out freely.
    pub dev_tools: bool,
    pub sandbox: bool,
    /// A sandbox-only draft never becomes an account or normal-game outfit.
    sandbox_costume: Option<(String, String, Option<crate::roster::Costume>)>,
    finale_preview:bool,
    opening_minigame:bool,
    crawler_preview:bool,
    pub mature: bool,
    /// Played in pairs: the host's choice, and the pairs once the Tawkathon starts.
    pub pairs_on: bool,
    pairs: Vec<(u8, u8)>,
    /// How hard the practice bots play, for every game in this room.
    pub bot_skill: f32,
    crownfall_lesson: bool,
    /// `None` splits the lobby once it has more people than one side holds.
    crownfall_split: Option<bool>,
    /// Players per side for Snowdrift Showdown (`1..=5`, default `3`).
    crownfall_side: u8,
    crownfall_ended_by: Option<String>,
    /// The people seated in the Crownfall room, in the order they sat down.
    crownfall_joined: Vec<String>,
    /// Solo practice begins by itself once the player is locked in.
    crownfall_start_when_ready: bool,
    cross_lobby: bool,
    pub ranked: bool,
    pub map: Map,
    pub minigame: &'static str,
    pub members: Vec<Member>,
    pub host_id: Option<String>,
    /// Whoever owns the lobby; they host whenever they are in the room.
    owner_id: Option<String>,
    hosted: bool,
    /// Whether the lobby is set up for a whole Tawkathon or a single bout,
    /// which decides what it previews.
    pub party_mode: bool,
    pinned: Option<&'static str>,
    pub rounds: u8,
    /// Tawkathons started here, the last bout one finished, and who has rated it.
    parties: u32,
    party_id: String,
    bouts: u32,
    pub last_bout: Option<PlayedBout>,
    /// The stars each person gave the last bout, and who has added a note too.
    rated: std::collections::HashMap<String, u8>,
    noted: std::collections::HashSet<String>,
    pub phase: Phase,
    pub game: Option<Box<dyn Bout>>,
    pub board: Option<Board>,
    pub table: Option<Box<dyn TableGame>>,
    /// Room seat for each table seat, in table order.
    table_order: Vec<u8>,
    tables: u32,
    table_id: String,
    pub last_table: Option<FinishedTable>,
    pub tick: u64,
    phase_ticks: u32,
    bot_think: u32,
    /// Sides for the bout being played, when it is played in teams.
    teams: Vec<(u8, u8)>,
    /// When each seat last shouted something, so it cannot be spammed.
    taunted: std::collections::HashMap<u8, u64>,
    turn_idle: u32,
    /// Ticks since the current turn finished moving.
    turn_done: u32,
    /// How long the bomb in hand has been held, in ticks, for its fuse.
    fuse_ticks: u32,
    rng: StdRng,
    dirty: bool,
    recording: Option<Recording>,
    props_seq: u32,
    props_match_id: String,
    props_given: HashSet<(u8, u8)>,
    props_counts: HashMap<u8, (u32, u32, u32)>,
    props_lifetime: HashMap<String, u64>,
    /// Every board move a bot made, and whether the board refused it, so a
    /// simulated party can tell a bot stuck repeating a refused move.
    #[cfg(test)]
    pub bot_log: Vec<(u8, BotMove, Result<(), BoardError>)>,
}

impl Room {
    pub fn new(match_id: impl Into<String>, seed: u64) -> Self {
        let match_id = match_id.into();
        let props_match_id = match_id.clone();
        let mut room = Room {
            native_mode:false,
            city_mode:false,city_config:crate::city_heist::CityConfig{police:0,..Default::default()},city:None,voice_linked:Vec::new(),
            match_id,
            bot_skill: DEFAULT_SKILL,
            crownfall_lesson: false,
            crownfall_split: None,
            crownfall_side: crate::pet_arena::SHORT_TEAM as u8,
            crownfall_ended_by: None,
            crownfall_joined: Vec::new(),
            crownfall_start_when_ready: false,
            cross_lobby: false,
            ranked: false,
            map: Map::Frozen,
            minigame: BOUTS[0].key,
            members: Vec::new(),
            host_id: None,
            owner_id: None,
            hosted: false,
            party_mode: true,
            pinned: None,
            rounds: PARTY_ROUNDS as u8,
            dev_tools: false,
            sandbox: false,
            sandbox_costume: None,
            finale_preview:false,
            opening_minigame:false,
            crawler_preview:false,
            mature: true,
            pairs_on: false,
            pairs: Vec::new(),
            parties: 0,
            party_id: String::new(),
            bouts: 0,
            last_bout: None,
            rated: std::collections::HashMap::new(),
            noted: std::collections::HashSet::new(),
            phase: Phase::Lobby,
            game: None,
            board: None,
            table: None,
            table_order: Vec::new(),
            tables: 0,
            table_id: String::new(),
            last_table: None,
            tick: 0,
            phase_ticks: 0,
            bot_think: 0,
            teams: Vec::new(),
            taunted: std::collections::HashMap::new(),
            turn_idle: 0,
            turn_done: 0,
            fuse_ticks: 0,
            rng: StdRng::seed_from_u64(seed),
            dirty: true,
            recording: None,
            props_seq: 1,
            props_match_id,
            props_given: HashSet::new(),
            props_counts: HashMap::new(),
            props_lifetime: HashMap::new(),
            #[cfg(test)]
            bot_log: Vec::new(),
            leads: Vec::new(),
        };
        room.rebuild_preview();
        room
    }

    pub fn recording(&self) -> Option<&Recording> {
        self.recording.as_ref()
    }

    pub fn set_recording(&mut self, recording: Option<Recording>) {
        if self.recording != recording {
            self.recording = recording;
            self.dirty = true;
        }
    }

    /// True once since the last call when the room view changed.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::replace(&mut self.dirty, false)
    }

    pub fn view(&self) -> RoomView {
        self.view_for(None)
    }

    /// The room as one seat sees it, which is how traps stay hidden.
    pub fn view_for(&self, seat: Option<u8>) -> RoomView {
        RoomView {
            city_mode:self.city_mode,city_config:self.city_config.clone(),city:self.city.as_ref().map(|city|city.view_for(seat)),voice_linked:self.voice_linked.clone(),
            match_id: self.match_id.clone(),
            minigame: self.minigame,
            minigame_name: if self.city_mode&&matches!(self.phase,Phase::Lobby|Phase::CityHeist){"City Heist"}else{self.board.as_ref().and_then(Board::finale_title).or_else(||bout::find(self.minigame)
                .map(|spec| spec.name)
                .or_else(|| TABLE_GAMES.iter().find(|(k, _)| *k == self.minigame).map(|(_, n)| *n)))
                .unwrap_or("Bout")},
            bouts: BOUTS
                .iter()
                .filter(|spec| {
                    if self.native_mode {
                        NATIVE_BOUTS.contains(&spec.key)
                    } else {
                        crate::classic::BOUTS.contains(&spec.key)
                    }
                })
                .cloned()
                .collect(),
            opening_minigame:self.opening_minigame,
            minigame_rewards:if self.city_mode{Vec::new()}else{match &self.phase {Phase::Results{placements,..}=>self.board.as_ref().map(|b|b.minigame_rewards(placements,self.opening_minigame)).unwrap_or_default(),_=>Vec::new()}},
            city_rewards:if self.city_mode{match &self.phase {Phase::Results{placements,..}=>self.city.as_ref().filter(|c|c.round<c.config.jobs).map(|c|c.preview_intermission_rewards(placements)).unwrap_or_default(),_=>Vec::new()}}else{Vec::new()},
            table_games: if self.native_mode { &[] } else { TABLE_GAMES },
            bot_skill: self.bot_skill,
            crownfall_split: self.crownfall_splits(),
            crownfall_side: self.crownfall_side,
            crownfall_ended_by: self.crownfall_ended_by.clone(),
            crownfall_starter: self.crownfall_starter(),
            bot_skill_name: bout::skill_name(self.bot_skill),
            skills: SKILLS,
            map: self.map,
            maps: Map::ALL.iter().map(|map| (*map, map.label())).collect(),
            host_id: self.host_id.clone(),
            phase: self.phase.clone(),
            members: self.members.iter().map(|member| Member {
                crownfall: self.crownfall_state(member), ..member.clone() }).collect(),
            max_seats: self.seat_cap(),
            board: self.board.as_ref().map(|board| board.view_for(seat)),
            feedback: self.feedback_for(seat),
            party_mode: self.party_mode,
            pinned: self.pinned,
            hosted: self.hosted,
            rounds: self.rounds,
            preview_board: self.preview_board(),
            dev_tools: self.dev_tools || (self.native_mode && seat.is_some_and(|seat| {
                self.members.iter().any(|member| member.seat == seat
                    && self.host_id.as_deref() == Some(member.user_id.as_str()))
            })),
            sandbox: self.sandbox,
            mature: self.mature,
            pairs_on: self.pairs_on,
            pairs: self.pairs.iter().flat_map(|&(a, b)| [TeamSeat { seat: a, team: self.pair_index(a) }, TeamSeat { seat: b, team: self.pair_index(a) }]).collect(),
            setup: self.game.as_ref().map(|g| g.setup()).unwrap_or(Value::Null),
            teams: self.teams.iter().map(|(seat, team)| TeamSeat { seat: *seat, team: *team }).collect(),
            recording: self.recording.clone(),
            cross_lobby: self.cross_lobby,
            ranked: self.ranked,
        }
    }

    fn feedback_for(&self, seat: Option<u8>) -> Option<FeedbackAsk> {
        let user = &self.members.iter().find(|m| Some(m.seat) == seat)?.user_id;
        let bout = self.last_bout.as_ref()?;
        if self.noted.contains(user) || !bout.players.iter().any(|(player, _)| player == user) {
            return None;
        }
        Some(FeedbackAsk {
            number: bout.number,
            key: bout.key,
            name: bout::find(bout.key).map(|spec| spec.name).unwrap_or("Bout"),
            rated: self.rated.get(user).copied(),
        })
    }

    pub fn snapshot(&self) -> Option<Value> {
        self.game.as_ref().map(|g| g.snapshot())
    }

    /// The bout as one seat may see it, when it hides something from them.
    pub fn private_snapshot(&self, seat: Option<u8>) -> Option<Value> {
        self.game.as_ref().and_then(|g| g.snapshot_for(seat))
    }

    pub fn private_snapshot_with_base(&self, seat: Option<u8>, base: &Value) -> Option<Value> {
        self.game.as_ref().and_then(|g| g.snapshot_for_with_base(seat, base))
    }

    pub fn snapshot_for(&self, seat: Option<u8>) -> Option<Value> {
        self.private_snapshot(seat).or_else(|| self.snapshot())
    }

    pub fn snapshot_for_with_base(&self, seat: Option<u8>, base: &Value) -> Value {
        self.private_snapshot_with_base(seat, base).unwrap_or_else(|| base.clone())
    }

    /// Crownfall is sent at 30 Hz and, to clients that ask, as deltas.
    pub fn fast_snapshots(&self) -> bool {
        self.game.as_ref().is_some_and(|game| crate::pet_arena::is_crownfall(game.key()))
    }

    pub fn snapshot_every_ticks(&self) -> u64 {
        if self.fast_snapshots() { 2 } else { SNAPSHOT_EVERY_TICKS }
    }

    pub fn events_for(&self, seat: Option<u8>, events: &[Value]) -> Vec<Value> {
        self.game.as_ref().map_or_else(|| events.to_vec(), |game| game.events_for(seat, events))
    }

    fn seat_cap(&self) -> usize {
        table::spec(self.minigame)
            .map(|s| s.max_players)
            .unwrap_or_else(|| bout::find(self.minigame).map_or(MAX_SEATS, |s| s.max_players))
    }

    fn table_spec(&self) -> Option<&'static table::TableSpec> {
        table::spec(self.minigame)
    }

    fn free_seat(&self) -> Option<u8> {
        (0..self.seat_cap() as u8).find(|s| !self.members.iter().any(|m| m.seat == *s))
    }

    fn free_character(&mut self) -> &'static str {
        let open: Vec<&'static str> = ROSTER
            .iter()
            .map(|c| c.id)
            .filter(|id| !self.members.iter().any(|m| m.character == *id))
            .collect();
        if open.is_empty() {
            ROSTER[self.rng.random_range(0..ROSTER.len())].id
        } else {
            open[self.rng.random_range(0..open.len())]
        }
    }

    fn is_host(&self, user_id: &str) -> bool {
        self.host_id.as_deref() == Some(user_id)
    }

    /// A host who drops keeps the crown for as long as the lobby would keep
    /// their seat, so a reconnect does not hand it to someone else.
    fn host_holds(&self) -> bool {
        let tick = self.tick;
        self.host_id.as_ref().is_some_and(|h| {
            self.members.iter().any(|m| {
                &m.user_id == h
                    && (m.connected
                        || m.away_since.is_some_and(|t| tick.saturating_sub(t) < LOBBY_DROP_TICKS))
            })
        })
    }

    /// Marks the lobby's owner, who takes the host from whoever opened the
    /// room first.
    pub fn set_owner(&mut self, user_id: &str) {
        self.owner_id = Some(user_id.to_string());
        self.pick_host();
    }

    fn pick_host(&mut self) {
        let owner = self
            .owner_id
            .as_ref()
            .filter(|o| self.members.iter().any(|m| &m.user_id == *o && m.connected && !m.is_bot))
            .cloned();
        if let Some(owner) = owner {
            if self.host_id.as_ref() != Some(&owner) {
                self.host_id = Some(owner);
                self.dirty = true;
            }
            return;
        }
        if !self.host_holds() {
            let next = self
                .members
                .iter()
                .find(|m| !m.is_bot && m.connected)
                .map(|m| m.user_id.clone());
            if next != self.host_id {
                self.host_id = next;
                self.dirty = true;
            }
        }
    }

    /// A person opened the room. Returns their seat. A full lobby gives up a
    /// practice bot's seat to a person.
    pub fn connect(
        &mut self,
        user_id: &str,
        name: &str,
        avatar_url: &str,
    ) -> Result<u8, RoomError> {
        self.dirty = true;
        if let Some(member) = self.members.iter_mut().find(|m| m.user_id == user_id) {
            member.connected = true;
            member.away_since = None;
            member.name = name.to_string();
            member.avatar_url = avatar_url.to_string();
            let seat = member.seat;
            self.pick_host();
            return Ok(seat);
        }
        if self.free_seat().is_none() && self.phase == Phase::Lobby {
            if let Some(bot) = self.members.iter().rposition(|m| m.is_bot) {
                self.members.remove(bot);
            }
        }
        let seat = self.free_seat().ok_or(RoomError::Full)?;
        let character = self.free_character().to_string();
        self.members.push(Member {
            user_id: user_id.to_string(),
            name: name.to_string(),
            avatar_url: avatar_url.to_string(),
            character,
            costume: None,
            seat,
            is_bot: false,
            connected: true,
            wins: 0,
            stick: Stick::default(),
            input_tick:0,
            yaw: 0.0,
            pitch: 0.0,
            jump: false,
            crouch: false,
            arena_target: None,
            aim_reach: 0.0,
            fire: false,
            presses: VecDeque::new(),
            ready: false,
            watching: false,
            crownfall: "out",
            unlocked: None,
            unlocked_skins: None,
            tickets: None,
            team_lock: None,
            origin_lobby_id: None,
            rank_label: None,
            away_since: None,
            in_round: false,
        });
        self.members.sort_by_key(|m| m.seat);
        self.pick_host();
        self.rebuild_preview();
        Ok(seat)
    }

    pub fn disconnect(&mut self, user_id: &str) {
        let tick = self.tick;
        if !self.board_paused(){if let Some(seat) = self.seat_of(user_id) {if let Some(board)=self.board.as_mut() {board.abort_position(seat);board.end_raid(seat,"disconnect");}}}
        if let Some(member) = self.members.iter_mut().find(|m| m.user_id == user_id) {
            member.connected = false;
            member.stick = Stick::default();
            member.fire = false;
            member.jump = false;
            member.crouch = false;
            member.pitch = 0.0;
            member.arena_target = None;
            member.presses.clear();
            member.away_since = Some(tick);
            self.dirty = true;
        }
        self.pick_host();
        let eligible:Vec<_>=self.members.iter().filter(|member|member.connected).map(|member|member.seat).collect();
        let bots:Vec<_>=self.members.iter().filter(|member|member.connected&&member.is_bot).map(|member|member.seat).collect();
        if !self.board_paused(){if let Some(board)=self.board.as_mut(){board.crawler_control_presence(&eligible,&bots);}}
    }

    pub fn set_input(
        &mut self,
        user_id: &str,
        stick: Stick,
        yaw: f32,
        pitch: f32,
        jump: bool,
        crouch: bool,
    ) {
        if self.board_paused(){return;}

        if let Some(member) = self.members.iter_mut().find(|m| m.user_id == user_id) {
            member.stick = stick.clamped();
            member.input_tick=self.tick;
            // A shot still waiting for its tick keeps the aim it was fired
            // with; bouts that read `yaw` as a choice depend on it.
            if !member.fire {
                if yaw.is_finite() {
                    member.yaw = yaw;
                }
                if pitch.is_finite() {
                    member.pitch = pitch.clamp(-1.4, 1.4);
                }
            }
            member.jump = jump;
            member.crouch = crouch;
        }
    }

    /// Stable arena target order. The bout validates team, visibility and life state.
    pub fn set_arena_target(&mut self, user_id: &str, target: Option<ArenaTarget>) {
        if self.board_paused() { return; }
        if let Some(member) = self.members.iter_mut().find(|m| m.user_id == user_id) {
            member.arena_target = target;
        }
    }

    /// An order, cast or command for an arena bout, handed to the bout for
    /// the member's seat. The bout validates it.
    pub fn arena_action(&mut self, user_id: &str, action: ArenaAction) {
        if self.board_paused() || !matches!(self.phase, Phase::Practice { .. } | Phase::Playing) {
            return;
        }
        let Some(seat) = self.members.iter()
            .find(|m| m.user_id == user_id && m.in_round && m.connected && !m.is_bot)
            .map(|m| m.seat) else { return };
        if let Some(game) = self.game.as_mut() {
            game.arena_action(seat, action);
        }
    }

    pub fn set_aim_reach(&mut self, user_id: &str, reach: f32) {
        if let Some(member) = self.members.iter_mut().find(|m| m.user_id == user_id) {
            member.aim_reach = if reach.is_finite() { reach.clamp(0.0, 100.0) } else { 0.0 };
        }
    }

    /// A shot, taken on the next tick with the aim it was fired with.
    pub fn queue_fire(&mut self, user_id: &str, yaw: f32, pitch: f32) {
        if self.board_paused(){return;}

        if let Some(member) = self.members.iter_mut().find(|m| m.user_id == user_id) {
            if yaw.is_finite() {
                member.yaw = yaw;
            }
            if pitch.is_finite() {
                member.pitch = pitch.clamp(-1.4, 1.4);
            }
            member.fire = true;
        }
    }

    /// A tap for a bout that counts presses, taken on its own tick so a quick
    /// run of them is never merged between ticks.
    pub fn queue_press(&mut self, user_id: &str, press: Press) {
        if self.board_paused(){return;}

        let live = matches!(self.phase, Phase::Practice { .. } | Phase::Playing);
        if let Some(member) = self.members.iter_mut().find(|m| m.user_id == user_id) {
            if live && member.presses.len() < MAX_QUEUED_PRESSES {
                member.presses.push_back(press);
            }
        }
    }

    /// The host sets how hard the practice bots play.
    pub fn choose_skill(&mut self, user_id: &str, level: &str) -> Result<(), RoomError> {
        if !self.is_host(user_id) {
            return Err(RoomError::NotHost);
        }
        let found = SKILLS
            .iter()
            .find(|(name, _)| *name == level)
            .ok_or(RoomError::UnknownMinigame)?;
        self.bot_skill = found.1;
        self.rebuild_preview();
        // The Crownfall room's Bots row holds until the match starts.
        let skill = crate::pet_arena::lobby_skill(self.bot_skill);
        if let Ok(arena) = self.crownfall_seating() { arena.set_bot_skill(skill); }
        self.dirty = true;
        Ok(())
    }

    /// The host picks the board the next Tawkathon is played on.
    pub fn choose_map(&mut self, user_id: &str, map: Map) -> Result<(), RoomError> {
        if !self.is_host(user_id) {
            return Err(RoomError::NotHost);
        }
        if self.phase != Phase::Lobby {
            return Err(RoomError::WrongPhase);
        }
        self.map = map;
        self.dirty = true;
        Ok(())
    }

    /// The host sets the lobby up for a whole Tawkathon or a single bout.
    /// The host's choice of playing in pairs.
    pub fn choose_pairs(&mut self, user_id: &str, on: bool) -> Result<(), RoomError> {
        if !self.is_host(user_id) {
            return Err(RoomError::NotHost);
        }
        if self.phase != Phase::Lobby {
            return Err(RoomError::WrongPhase);
        }
        self.pairs_on = on;
        self.dirty = true;
        Ok(())
    }

    /// Which pair a seat is in, from 0, by the order they were dealt.
    fn pair_index(&self, seat: u8) -> u8 {
        self.pairs.iter().position(|&(a, b)| a == seat || b == seat).unwrap_or(0) as u8
    }

    /// Deals the seats into pairs at random. An odd one out plays alone.
    fn deal_pairs(&mut self, seats: &[u8]) {
        let mut dealt = seats.to_vec();
        for i in (1..dealt.len()).rev() {
            let j = self.rng.random_range(0..=i);
            dealt.swap(i, j);
        }
        self.pairs = dealt.chunks(2).filter(|pair| pair.len() == 2).map(|pair| (pair[0], pair[1])).collect();
    }

    /// A bout's places, shared by partners: each pair takes the better of its
    /// two, and the order is otherwise kept.
    fn share_places(&self, placements: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
        if self.pairs.is_empty() {
            return placements;
        }
        let mut shared: Vec<Vec<u8>> = Vec::new();
        let mut placed: Vec<u8> = Vec::new();
        for tier in placements {
            let mut group = Vec::new();
            for seat in tier {
                if placed.contains(&seat) {
                    continue;
                }
                group.push(seat);
                placed.push(seat);
                if let Some(&(a, b)) = self.pairs.iter().find(|&&(a, b)| a == seat || b == seat) {
                    let partner = if a == seat { b } else { a };
                    if !placed.contains(&partner) {
                        group.push(partner);
                        placed.push(partner);
                    }
                }
            }
            if !group.is_empty() {
                shared.push(group);
            }
        }
        shared
    }

    #[cfg(test)]
    pub fn share_places_for_test(&self, placements: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
        self.share_places(placements)
    }

    /// The host's choice of cartoon gore and visual effects.
    pub fn choose_mature(&mut self, user_id: &str, on: bool) -> Result<(), RoomError> {
        if !self.is_host(user_id) {
            return Err(RoomError::NotHost);
        }
        // In the lobby, or any time in the sandbox, to try it out.
        if self.phase != Phase::Lobby && !self.sandbox {
            return Err(RoomError::WrongPhase);
        }
        self.mature = on;
        if let Some(board) = self.board.as_mut() {
            board.mature = on;
        }
        self.dirty = true;
        Ok(())
    }

    /// Makes this a room for one bout only: no Tawkathon, no vote, no city,
    /// no other game. Whatever starts it starts that bout.
    pub fn host_game(&mut self, key: &str) -> Result<(), RoomError> {
        let found = bout::find(key).ok_or(RoomError::UnknownMinigame)?.key;
        self.minigame = found;
        self.party_mode = false;
        self.city_mode = false;
        self.hosted = true;
        self.pinned = None;
        self.game = None;
        self.rebuild_preview();
        self.dirty = true;
        Ok(())
    }

    pub fn hosted(&self) -> bool {
        self.hosted
    }

    pub fn choose_mode(&mut self, user_id: &str, party: bool) -> Result<(), RoomError> {
        if self.hosted { return Err(RoomError::Hosted); }
        self.refuse_when_pinned()?;
        if !self.is_host(user_id) {
            return Err(RoomError::NotHost);
        }
        if self.phase != Phase::Lobby {
            return Err(RoomError::WrongPhase);
        }
        self.city_mode=false;self.city=None;self.board=None;
        self.party_mode = party;
        // A Tawkathon is bouts; a card game left picked gives way to the first.
        if party && self.table_spec().is_some() {
            self.minigame = BOUTS[0].key;
            self.rebuild_preview();
        }
        self.dirty = true;
        Ok(())
    }

    pub fn choose_rounds(&mut self,user_id:&str,rounds:u8)->Result<(),RoomError> {
        if !self.is_host(user_id) {return Err(RoomError::NotHost);}
        if self.phase!=Phase::Lobby {return Err(RoomError::WrongPhase);}
        if !(MIN_PARTY_ROUNDS..=MAX_PARTY_ROUNDS).contains(&rounds) {return Err(RoomError::InvalidRounds);}
        self.rounds=rounds;
        self.dirty=true;
        Ok(())
    }

    /// The board a Tawkathon started now would be played on, with everyone at
    /// the start. A fixed seed keeps it from shuffling as people come and go.
    fn preview_board(&self) -> Option<BoardView> {
        if self.phase != Phase::Lobby || (!self.party_mode&&!self.city_mode) {
            return None;
        }
        let seats: Vec<u8> = self.members.iter().map(|m| m.seat).collect();
        Some(Board::for_room(self.map, &seats, u32::from(self.rounds), 0).view_for(None))
    }

    /// A lobby entry made for one game sets the room to it before anyone sits
    /// down, as long as nothing is being played.
    /// Keeps the room on one bout or card game, played on its own, until something unpins it.
    pub fn pin_game(&mut self, key: &str) {
        let Some(key) = bout::find(key).map(|spec| spec.key)
            .or_else(|| table::spec(key).map(|spec| spec.key))
            .filter(|_| !self.hosted) else {
            return;
        };
        self.pinned = Some(key);
        self.settle_pin();
    }

    pub fn unpin(&mut self) {
        if self.pinned.take().is_some() {
            self.dirty = true;
        }
    }

    pub fn pinned_to(&self) -> Option<&'static str> {
        self.pinned
    }

    /// Between rounds, a pinned room goes back to its bout.
    fn settle_pin(&mut self) {
        let Some(key) = self.pinned else {
            return;
        };
        let settled = self.minigame == key && !self.party_mode && !self.city_mode && self.board.is_none();
        if self.phase != Phase::Lobby || self.sandbox || settled {
            return;
        }
        self.city_mode = false;
        self.city = None;
        self.board = None;
        self.party_mode = false;
        self.pairs_on = false;
        self.minigame = key;
        self.game = None;
        self.rebuild_preview();
        self.dirty = true;
    }

    fn refuse_when_pinned(&self) -> Result<(), RoomError> {
        match self.pinned {
            Some(_) => Err(RoomError::Pinned),
            None => Ok(()),
        }
    }

    pub fn prefer_game(&mut self, key: &str) {
        if self.hosted || self.phase != Phase::Lobby || self.minigame == key {
            return;
        }
        let found = TABLE_GAMES
            .iter()
            .map(|(k, _)| *k)
            .chain(BOUTS.iter().map(|spec| spec.key))
            .find(|k| *k == key);
        let Some(found) = found else {
            return;
        };
        if bout::find(found).is_some_and(|s| self.members.len() > s.max_players) {
            return;
        }
        self.minigame = found;
        self.game = None;
        self.rebuild_preview();
        self.dirty = true;
    }

    /// The host picks which bout the lobby plays on its own.
    pub fn choose_game(&mut self, user_id: &str, key: &str) -> Result<(), RoomError> {
        if self.hosted { return if key == self.minigame { Ok(()) } else { Err(RoomError::Hosted) }; }
        self.refuse_when_pinned()?;
        if self.native_mode && !NATIVE_BOUTS.contains(&key) { return Err(RoomError::NativeUnsupported); }
        if !self.is_host(user_id) {
            return Err(RoomError::NotHost);
        }
        if self.phase != Phase::Lobby {
            return Err(RoomError::WrongPhase);
        }
        if let Some(found) = TABLE_GAMES.iter().find(|(k, _)| *k == key) {
            self.minigame = found.0;
            self.game = None;
            // A card game is played on its own, never as a Tawkathon.
            self.party_mode = false;
            self.dirty = true;
            return Ok(());
        }
        let found = bout::find(key).ok_or(RoomError::UnknownMinigame)?;
        if crate::pet_arena::is_crownfall(found.key) {
            self.members.retain(|m| !m.is_bot);
        }
        if self.members.len() > found.max_players {
            return Err(RoomError::TooManyPlayers);
        }
        if crate::pet_arena::is_crownfall(found.key) {
            self.city_mode = false;
            self.city = None;
            self.board = None;
            self.party_mode = false;
        }
        self.minigame = found.key;
        self.rebuild_preview();
        self.dirty = true;
        Ok(())
    }

    pub fn pick(&mut self, user_id: &str, character_id: &str) -> Result<(), RoomError> {
        if self.phase != Phase::Lobby {
            return Err(RoomError::WrongPhase);
        }
        if character(character_id).is_none() {
            return Err(RoomError::UnknownCharacter);
        }
        if self
            .members
            .iter()
            .any(|m| m.character == character_id && m.user_id != user_id)
        {
            return Err(RoomError::Taken);
        }
        let member = self
            .members
            .iter_mut()
            .find(|m| m.user_id == user_id)
            .ok_or(RoomError::WrongPhase)?;
        member.character = character_id.to_string();
        if let Some(costume)=member.costume.as_mut(){costume.color=character_id.to_string();}
        self.dirty = true;
        Ok(())
    }

    /// Only server-validated account state or a validated dev sandbox preview
    /// reaches this method; ordinary socket messages cannot apply outfits.
    pub fn apply_costume(&mut self, user_id: &str, mut costume: crate::roster::Costume) {
        let can_attach = self.cross_lobby
            && self.members.iter().any(|m| m.user_id == user_id && !m.in_round);
        if self.phase != Phase::Lobby && !can_attach { return; }
        if self.phase == Phase::Lobby {
            let _ = self.pick(user_id, &costume.color);
        }
        if let Some(member)=self.members.iter_mut().find(|m|m.user_id==user_id) {
            costume.color=member.character.clone();
            member.costume=Some(costume);
            self.dirty=true;
        }
    }

    /// Server-validated Snowdrift champion unlock list for a signed-in seat.
    pub fn set_unlocked_champions(&mut self, user_id: &str, unlocked: Option<Vec<usize>>) {
        if let Some(member) = self.members.iter_mut().find(|m| m.user_id == user_id) {
            member.unlocked = unlocked;
            self.dirty = true;
            self.sync_arena_unlocks();
        }
    }

    /// Server-validated Snowdrift champion skin unlock bitmask for a signed-in seat.
    pub fn set_unlocked_skins(&mut self, user_id: &str, unlocked: Option<Vec<u8>>) {
        if let Some(member) = self.members.iter_mut().find(|m| m.user_id == user_id) {
            member.unlocked_skins = unlocked;
            self.dirty = true;
            self.sync_arena_unlocks();
        }
    }

    /// Server-validated account ticket balance for in-room champ/skin buying.
    pub fn set_tickets(&mut self, user_id: &str, tickets: Option<i32>) {
        if let Some(member) = self.members.iter_mut().find(|m| m.user_id == user_id) {
            member.tickets = tickets;
            self.dirty = true;
            self.sync_arena_unlocks();
        }
    }

    /// Auto-equips a newly purchased skin if the player is currently previewing/locking that champion.
    pub fn equip_purchased_skin(&mut self, user_id: &str, champion: usize, skin: u8) {
        let Some(seat) = self.seat_of(user_id) else { return };
        if self.arena().and_then(|a| a.seat_champion(seat)) == Some(champion) {
            self.arena_action(
                user_id,
                crate::bout::ArenaAction::Command(crate::bout::ArenaCommand::DraftSkin { skin }),
            );
        }
    }

    fn sync_arena_unlocks(&mut self) {
        let unlocks: Vec<(u8, Option<Vec<usize>>, Option<Vec<u8>>, Option<i32>)> = self
            .members
            .iter()
            .filter(|m| !m.is_bot)
            .map(|m| (m.seat, m.unlocked.clone(), m.unlocked_skins.clone(), m.tickets))
            .collect();
        if let Some(arena) = self.arena() {
            for (seat, unlocked, unlocked_skins, tickets) in unlocks {
                arena.set_seat_unlocked(seat, unlocked);
                arena.set_unlocked_skins(usize::from(seat), unlocked_skins);
                arena.set_seat_tickets(seat, tickets);
            }
        }
    }

    pub fn add_bot(&mut self, user_id: &str) -> Result<(), RoomError> {
        if !self.is_host(user_id) {
            return Err(RoomError::NotHost);
        }
        if self.phase != Phase::Lobby {
            return Err(RoomError::WrongPhase);
        }
        let seat = self.free_seat().ok_or(RoomError::Full)?;
        let character = self.free_character();
        let name = crate::roster::character(character)
            .map(|c| c.name)
            .unwrap_or("Bot");
        self.members.push(Member {
            user_id: format!("bot-{seat}-{}", self.tick),
            name: name.to_string(),
            avatar_url: String::new(),
            character: character.to_string(),
            costume: None,
            seat,
            is_bot: true,
            connected: true,
            wins: 0,
            stick: Stick::default(),
            input_tick:0,
            yaw: 0.0,
            pitch: 0.0,
            jump: false,
            crouch: false,
            arena_target: None,
            aim_reach: 0.0,
            fire: false,
            presses: VecDeque::new(),
            ready: false,
            watching: false,
            crownfall: "out",
            unlocked: None,
            unlocked_skins: None,
            tickets: None,
            team_lock: None,
            origin_lobby_id: None,
            rank_label: None,
            away_since: None,
            in_round: false,
        });
        self.members.sort_by_key(|m| m.seat);
        self.rebuild_preview();
        self.dirty = true;
        Ok(())
    }

    pub fn remove_bot(&mut self, user_id: &str, seat: u8) -> Result<(), RoomError> {
        if !self.is_host(user_id) {
            return Err(RoomError::NotHost);
        }
        if self.phase != Phase::Lobby {
            return Err(RoomError::WrongPhase);
        }
        self.members.retain(|m| !(m.is_bot && m.seat == seat));
        self.rebuild_preview();
        self.dirty = true;
        Ok(())
    }

    pub fn start(&mut self, user_id: &str) -> Result<(), RoomError> {
        self.settle_pin();
        if self.city_mode{return self.start_city(user_id,false);}
        if !self.is_host(user_id) {
            return Err(RoomError::NotHost);
        }
        if self.phase != Phase::Lobby {
            return Err(RoomError::WrongPhase);
        }
        if self.table_spec().is_some() {
            return self.start_table();
        }
        if self.crownfall() && !self.crownfall_lesson {
            return self.open_crownfall_room(user_id);
        }
        if self.members.len() < 2 && !crate::pet_arena::one_lane(&self.minigame) {
            return Err(RoomError::NotEnoughPlayers);
        }
        for member in self.members.iter_mut() {
            member.in_round = true;
        }
        self.crownfall_ended_by = None;
        self.rebuild_game();
        self.start_practice();
        Ok(())
    }

    /// A free go at the bout before it counts.
    fn start_practice(&mut self) {
        if self.crownfall() {
            self.phase_ticks = COUNTDOWN_TICKS;
            self.phase = Phase::Countdown {
                seconds: COUNTDOWN_TICKS as f32 / TICK_HZ as f32,
            };
            self.dirty = true;
            return;
        }
        for member in self.members.iter_mut() {
            member.ready = false;
        }
        self.phase_ticks = PRACTICE_TICKS;
        self.phase = Phase::Practice {
            seconds: PRACTICE_TICKS as f32 / TICK_HZ as f32,
        };
        self.dirty = true;
    }

    /// Done practising: once everyone in the round is, the bout counts in.
    /// On a standalone (non-board, non-Crownfall) results screen, pressing
    /// ready exits straight back to the lobby instead of waiting out the timer.
    pub fn ready(&mut self, user_id: &str) -> Result<(), RoomError> {
        if matches!(self.phase, Phase::Results { .. })
            && self.board.is_none()
            && !self.city_mode
            && !self.crownfall()
        {
            if !self.members.iter().any(|m| m.user_id == user_id) {
                return Err(RoomError::WrongPhase);
            }
            for member in self.members.iter_mut() {
                member.in_round = false;
                member.watching = false;
            }
            self.crownfall_joined.clear();
            self.phase = Phase::Lobby;
            self.phase_ticks = 0;
            self.rebuild_preview();
            self.dirty = true;
            return Ok(());
        }
        if !matches!(self.phase, Phase::Practice { .. }) {
            return Err(RoomError::WrongPhase);
        }
        let member = self.members.iter_mut().find(|m| m.user_id == user_id).ok_or(RoomError::WrongPhase)?;
        member.ready = true;
        self.dirty = true;
        Ok(())
    }

    /// Everyone's input for a tick of the bout: bots think, people send theirs.
    fn inputs(&mut self) -> Vec<(u8, Input)> {
        let crownfall = self.crownfall();
        let Some(game) = self.game.as_mut() else {
            return Vec::new();
        };
        let mut inputs: Vec<(u8, Input)> = Vec::new();
        for member in self.members.iter_mut().filter(|m| m.in_round) {
            let input = if member.is_bot {
                game.bot_input(member.seat, TICK_DT)
            } else if member.connected {
                human_bout_input(member, self.tick)
            } else if crownfall {
                // A dropped player keeps their seat while a bot takes over.
                game.absent_input(member.seat, TICK_DT)
            } else {
                Input::default()
            };
            member.fire = false;
            inputs.push((member.seat, input));
        }
        inputs
    }

    /// Deals the chosen table game to everyone seated. Bots fill seats and
    /// play as well as the game lets them.
    fn start_table(&mut self) -> Result<(), RoomError> {
        let spec = self.table_spec().ok_or(RoomError::UnknownMinigame)?;
        let mut order: Vec<u8> = self.members.iter().map(|m| m.seat).collect();
        order.sort_unstable();
        if order.len() < spec.min_players {
            return Err(RoomError::NotEnoughPlayers);
        }
        order.truncate(spec.max_players);
        for member in self.members.iter_mut() {
            member.in_round = order.contains(&member.seat);
        }
        self.table = Some((spec.create)(order.len(), self.rng.random()));
        self.table_order = order;
        self.tables += 1;
        self.table_id = format!("{}:{}:{}", self.match_id, self.tables, self.rng.random::<u64>());
        self.reset_props_for_new_match();
        self.phase = Phase::Table;
        self.bot_think = BOT_THINK_TICKS;
        self.dirty = true;
        Ok(())
    }

    pub fn table_seat_of(&self, user_id: &str) -> Option<u8> {
        let seat = self.seat_of(user_id)?;
        self.table_order.iter().position(|s| *s == seat).map(|i| i as u8)
    }

    pub fn table_act(&mut self, user_id: &str, action: Value) -> Result<(), RoomError> {
        if self.phase != Phase::Table {
            return Err(RoomError::WrongPhase);
        }
        let seat = self.table_seat_of(user_id).ok_or(RoomError::WrongPhase)?;
        let game = self.table.as_mut().ok_or(RoomError::WrongPhase)?;
        match action.get("dev") {
            Some(_) if !self.dev_tools => return Err(RoomError::NoDevTools),
            Some(setup) => game.rig(seat, setup.clone()).map_err(RoomError::Table)?,
            None => game.act(seat, action).map_err(RoomError::Table)?,
        }
        self.dirty = true;
        Ok(())
    }

    /// The table as one seat sees it, with who sits where. `None` is a spectator.
    pub fn table_view(&self, seat: Option<u8>) -> Option<(&'static str, Value)> {
        let game = self.table.as_ref()?;
        let mut view = game.view_for(seat);
        let seats: Vec<Value> = self
            .table_order
            .iter()
            .map(|room_seat| {
                let member = self.members.iter().find(|m| m.seat == *room_seat);
                serde_json::json!({
                    "user_id": member.map(|m| m.user_id.clone()),
                    "name": member.map(|m| m.name.clone()).unwrap_or_else(|| "Gone".into()),
                    "avatar_url": member.map(|m| m.avatar_url.clone()),
                    "character": member.map(|m| m.character.clone()),
                    "connected": member.is_some_and(|m| m.connected),
                })
            })
            .collect();
        view["seats"] = Value::Array(seats);
        view["me"] = seat.map(Value::from).unwrap_or(Value::Null);
        Some((game.key(), view))
    }

    fn table_seat_unattended(&self, seat: u8) -> bool {
        self.table_order
            .get(seat as usize)
            .and_then(|room_seat| self.members.iter().find(|m| m.seat == *room_seat))
            .is_none_or(|m| m.is_bot || !m.connected)
    }

    fn step_table(&mut self) {
        let Some(game) = self.table.as_mut() else {
            self.phase = Phase::Lobby;
            return;
        };
        let before = game.log_len();
        game.tick(TICK_DT);
        let pending = game.pending_actors();
        let stalled_by_bots = !pending.is_empty() && pending.iter().all(|s| self.table_seat_unattended(*s));
        let game = self.table.as_mut().expect("checked above");
        if stalled_by_bots {
            self.bot_think = self.bot_think.saturating_sub(1);
            if self.bot_think == 0 {
                game.bot_act();
                self.bot_think = BOT_THINK_TICKS;
            }
        } else {
            self.bot_think = BOT_THINK_TICKS;
        }
        if game.log_len() != before {
            self.dirty = true;
        }
        let Some(winning_seats) = game.winners() else { return };
        let key = game.key();
        let winners: Vec<u8> = winning_seats.iter().map(|s| self.table_order[*s as usize]).collect();
        let losers: Vec<u8> = self.table_order.iter().copied().filter(|s| !winners.contains(s)).collect();
        let people = |seats: &[u8]| -> Vec<String> {
            seats
                .iter()
                .filter_map(|seat| self.members.iter().find(|m| m.seat == *seat && !m.is_bot))
                .map(|m| m.user_id.clone())
                .collect()
        };
        self.last_table = Some(FinishedTable {
            id: self.table_id.clone(),
            key,
            winners: people(&winners),
            others: people(&losers),
        });
        for member in self.members.iter_mut() {
            if winners.contains(&member.seat) {
                member.wins += 1;
            }
        }
        self.phase_ticks = GAME_OVER_TICKS;
        self.phase = Phase::GameOver {
            seconds: GAME_OVER_TICKS as f32 / TICK_HZ as f32,
            standings: vec![winners, losers],
        };
        self.dirty = true;
    }

    /// Start a Tawkathon: rounds of board turns with a bout after each one.
    pub fn start_party(&mut self, user_id: &str) -> Result<(), RoomError> {
        if self.hosted { return self.start(user_id); }
        self.refuse_when_pinned()?;
        if !self.is_host(user_id) {
            return Err(RoomError::NotHost);
        }
        if self.phase != Phase::Lobby {
            return Err(RoomError::WrongPhase);
        }
        if self.members.len() < 2 {
            return Err(RoomError::NotEnoughPlayers);
        }
        self.finale_preview=false;
        self.crawler_preview=false;
        for member in self.members.iter_mut() {
            member.in_round = true;
        }
        let seats: Vec<u8> = self.members.iter().map(|m| m.seat).collect();
        let mut board = Board::for_room(self.map, &seats, u32::from(self.rounds), self.rng.random());
        board.timed_items = true;
        board.timed_walk = true;
        board.mature = self.mature;
        board.prepare_opening();
        self.pairs.clear();
        if self.pairs_on && seats.len() >= 4 {
            self.deal_pairs(&seats);
            board.set_partners(&self.pairs);
        }
        self.board = Some(board);
        self.parties += 1;
        let started = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis());
        self.party_id = format!("{}-{}-{started}", self.match_id, self.parties);
        self.bouts = 0;
        self.last_bout = None;
        self.rated.clear();
        self.noted.clear();
        self.reset_props_for_new_match();
        self.opening_minigame=true;
        self.open_vote();
        self.bot_think = BOT_THINK_TICKS;
        self.dirty = true;
        Ok(())
    }

    pub fn party_id(&self) -> &str {
        &self.party_id
    }

    /// Rates the last bout played, once per person who played it.
    /// A rating is one tap; a note can come with it or once after it.
    pub fn prepare_feedback(&self, user_id: &str, rating: u8, note: &str) -> Result<BoutFeedback, RoomError> {
        let note: String = note.trim().chars().take(FEEDBACK_NOTE_MAX).collect();
        let bout = self.last_bout.clone().ok_or(RoomError::NoFeedback)?;
        let place = bout
            .players
            .iter()
            .find(|(player, _)| player == user_id)
            .map(|(_, place)| *place)
            .ok_or(RoomError::NoFeedback)?;
        let (rating, follow_up) = match self.rated.get(user_id) {
            None if (1..=5).contains(&rating) => (rating, false),
            Some(&given) if !note.is_empty() && !self.noted.contains(user_id) => (given, true),
            _ => return Err(RoomError::NoFeedback),
        };
        let name = self
            .members
            .iter()
            .find(|m| m.user_id == user_id)
            .map(|m| m.name.clone())
            .unwrap_or_default();
        Ok(BoutFeedback {
            match_id: self.match_id.clone(),
            party_id: self.party_id.clone(),
            bout,
            user_id: user_id.to_string(),
            name,
            place,
            rating,
            note,
            follow_up,
        })
    }

    /// Called only after the API confirms durable storage. Old in-flight
    /// receipts must never mark a newer bout or a restarted party as rated.
    pub fn commit_feedback(&mut self,feedback:&BoutFeedback){
        if self.party_id!=feedback.party_id||self.last_bout.as_ref().is_none_or(|bout|bout.number!=feedback.bout.number){return;}
        self.rated.insert(feedback.user_id.clone(),feedback.rating);
        if !feedback.note.is_empty(){self.noted.insert(feedback.user_id.clone());}
        self.dirty=true;
    }
    /// Synchronous internal callers/tests; socket submissions use prepare then
    /// commit only after their asynchronous persistence result returns.
    pub fn feedback(&mut self,user_id:&str,rating:u8,note:&str)->Result<BoutFeedback,RoomError>{
        let feedback=self.prepare_feedback(user_id,rating,note)?;self.commit_feedback(&feedback);Ok(feedback)
    }

    /// The round a bout that just finished is rated under. Bouts played on
    /// their own share one ticket until the lobby next starts a Tawkathon.
    fn bout_round(&mut self) -> Option<u32> {
        if let Some(board) = self.board.as_ref() {
            return Some(board.round);
        }
        if self.city_mode {
            return None;
        }
        let prefix = format!("{}:bouts:", self.match_id);
        if !self.party_id.starts_with(&prefix) {
            self.parties += 1;
            self.party_id = format!("{prefix}{}:{}", self.parties, self.rng.random::<u64>());
            self.bouts = 0;
        }
        Some(0)
    }

    /// Whether this person has rated the last bout, so the prompt can go away.
    pub fn has_rated(&self, user_id: &str) -> bool {
        self.rated.contains_key(user_id)
    }

    pub fn seat_of(&self, user_id: &str) -> Option<u8> {
        self.members
            .iter()
            .find(|m| m.user_id == user_id)
            .map(|m| m.seat)
    }

    pub fn board_paused(&self)->bool{self.phase==Phase::Board&&self.board.as_ref().is_some_and(Board::candy_paused)}
    pub fn join_candy_visit(&mut self,user_id:&str)->Result<(),RoomError>{if self.phase!=Phase::Board{return Err(RoomError::WrongPhase);}let seat=self.members.iter().find(|m|m.user_id==user_id&&m.connected).map(|m|m.seat).ok_or(RoomError::WrongPhase)?;self.board.as_mut().ok_or(RoomError::WrongPhase)?.join_candy_visit(seat).map_err(RoomError::Board)?;self.dirty=true;Ok(())}
    pub fn candy_visit_input(&mut self,user_id:&str,x:f32,z:f32)->Result<(),RoomError>{if !self.board_paused(){return Ok(());}let seat=self.members.iter().find(|m|m.user_id==user_id&&m.connected).map(|m|m.seat).ok_or(RoomError::WrongPhase)?;let board=self.board.as_mut().ok_or(RoomError::WrongPhase)?;match board.candy_visit_input(seat,x,z){Ok(())=>{self.dirty=true;Ok(())},Err(BoardError::WrongStep)=>Ok(()),Err(error)=>Err(RoomError::Board(error))}}

    fn board_turn(&mut self, user_id: &str) -> Result<(&mut Board, u8), RoomError> {
        if self.phase != Phase::Board || self.board_paused() {
            return Err(RoomError::WrongPhase);
        }
        let seat = self.seat_of(user_id).ok_or(RoomError::WrongPhase)?;
        self.turn_idle = 0;
        let board = self.board.as_mut().ok_or(RoomError::WrongPhase)?;
        Ok((board, seat))
    }

    pub fn use_item(
        &mut self,
        user_id: &str,
        item: Item,
        target: Option<u8>,
        number: Option<u8>,
    ) -> Result<(), RoomError> {
        if self.board_paused(){return Ok(());}

        // An off-turn actor must not reset the current player's idle clock.
        if matches!(item,Item::SlashRush|Item::DriveBy) {
            if self.phase!=Phase::Board {return Err(RoomError::WrongPhase);}
            let seat=self.seat_of(user_id).ok_or(RoomError::WrongPhase)?;
            self.board.as_mut().ok_or(RoomError::WrongPhase)?.start_raid_item(seat,item).map_err(RoomError::Board)?;
            self.dirty=true;
            return Ok(());
        }
        let (board, seat) = self.board_turn(user_id)?;
        board
            .use_item_with(seat, item, target, number)
            .map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    pub fn position_input(&mut self, user_id: &str, x: f32, z: f32) -> Result<(), RoomError> {
        if self.board_paused(){return Ok(());}

        if self.phase!=Phase::Board {return Ok(());}
        let Some(seat)=self.seat_of(user_id) else {return Ok(());};
        let Some(board)=self.board.as_mut() else {return Ok(());};
        if board.turn_seat()!=seat || !matches!(board.step(),TurnStep::Position{..}) {return Ok(());}
        board.position_input(seat,x,z).map_err(RoomError::Board)?;
        self.turn_idle=0;
        self.dirty=true;
        Ok(())
    }

    pub fn activate_item(&mut self, user_id: &str) -> Result<(), RoomError> {
        let (board,seat)=self.board_turn(user_id)?;
        board.activate_item(seat).map_err(RoomError::Board)?;
        self.fuse_ticks=0;
        self.dirty=true;
        Ok(())
    }

    pub fn cancel_item(&mut self, user_id: &str) -> Result<(), RoomError> {
        let (board,seat)=self.board_turn(user_id)?;
        board.cancel_item(seat).map_err(RoomError::Board)?;
        self.dirty=true;
        Ok(())
    }

    pub fn drive_input(&mut self,user_id:&str,throttle:f32,steer:f32,horn:bool)->Result<(),RoomError>{
        if self.board_paused(){return Ok(());}

        if self.phase!=Phase::Board{return Ok(());}let Some(seat)=self.seat_of(user_id)else{return Ok(());};let Some(board)=self.board.as_mut()else{return Ok(());};if !board.has_driver_for(seat){return Ok(());}board.drive_input(seat,throttle,steer,horn).map_err(RoomError::Board)?;self.dirty=true;Ok(())
    }

    pub fn buy_candy(&mut self,user_id:&str)->Result<(),RoomError>{if self.phase!=Phase::Board{return Err(RoomError::WrongPhase);}let seat=self.members.iter().find(|m|m.user_id==user_id&&m.connected).map(|m|m.seat).ok_or(RoomError::WrongPhase)?;self.board.as_mut().ok_or(RoomError::WrongPhase)?.buy_candy(seat).map_err(RoomError::Board)?;self.dirty=true;Ok(())}

    pub fn crawler_input(&mut self,user_id:&str,x:f32,z:f32)->Result<(),RoomError> {
        if self.board_paused(){return Ok(());}

        if self.phase!=Phase::Board {return Ok(());}
        let Some(seat)=self.seat_of(user_id) else{return Ok(());};
        let Some(board)=self.board.as_mut() else{return Ok(());};
        if board.crawler_view().controller!=Some(seat){return Ok(());}
        match board.crawler_input(seat,x,z){Ok(())=>{},Err(BoardError::WrongStep)=>return Ok(()),Err(error)=>return Err(RoomError::Board(error))}
        self.dirty=true;Ok(())
    }

    pub fn raid_fire(&mut self,user_id:&str,on:bool,yaw:f32)->Result<(),RoomError> {
        if self.board_paused(){return Ok(());}

        if self.phase!=Phase::Board{return Ok(());}
        let Some(seat)=self.seat_of(user_id)else{return Ok(());};
        let Some(board)=self.board.as_mut()else{return Ok(());};
        if !board.has_raid_for(seat){return Ok(());}
        match board.raid_fire(seat,on,yaw){Ok(())=>{},Err(BoardError::WrongStep)=>return Ok(()),Err(error)=>return Err(RoomError::Board(error))}
        Ok(())
    }

    pub fn raid_input(&mut self,user_id:&str,x:f32,z:f32,yaw:f32)->Result<(),RoomError> {
        if self.board_paused(){return Ok(());}

        if self.phase!=Phase::Board {return Ok(());}
        let Some(seat)=self.seat_of(user_id) else {return Ok(());};
        let Some(board)=self.board.as_mut() else {return Ok(());};
        if !board.has_raid_for(seat) {return Ok(());}
        board.raid_input(seat,x,z,yaw).map_err(RoomError::Board)?;
        self.dirty=true;
        Ok(())
    }

    pub fn raid_slash(&mut self,user_id:&str)->Result<(),RoomError> {
        if self.board_paused(){return Ok(());}

        if self.phase!=Phase::Board {return Ok(());}
        let Some(seat)=self.seat_of(user_id) else {return Ok(());};
        let eligible:Vec<_>=self.members.iter().filter(|member|member.connected).map(|member|member.seat).collect();
        let Some(board)=self.board.as_mut() else {return Ok(());};
        if !board.has_raid_for(seat) {return Ok(());}
        match board.raid_slash(seat,&eligible) {Ok(())=>{},Err(BoardError::WrongStep)=>return Ok(()),Err(error)=>return Err(RoomError::Board(error))}
        self.dirty=true;
        Ok(())
    }

    pub fn pass_items(&mut self, user_id: &str) -> Result<(), RoomError> {
        let (board, seat) = self.board_turn(user_id)?;
        board.pass_items(seat).map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    pub fn roll(&mut self, user_id: &str) -> Result<(), RoomError> {
        if self.phase!=Phase::Board {return Err(RoomError::WrongPhase);}
        let seat=self.seat_of(user_id).ok_or(RoomError::WrongPhase)?;
        let board=self.board.as_mut().ok_or(RoomError::WrongPhase)?;
        board.roll(seat).map_err(RoomError::Board)?;
        self.turn_idle=0;
        self.dirty = true;
        Ok(())
    }

    /// Fire the cannon you are standing in.
    pub fn fire(&mut self, user_id: &str, power: u8, stop: Option<f32>) -> Result<(), RoomError> {
        let (board, seat) = self.board_turn(user_id)?;
        match stop {
            Some(stop) => board.fire_timed(seat, power, stop),
            None => board.fire(seat, power),
        }
        .map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    /// Pull in the coins and a crate lying near you, once a turn.
    pub fn suck(&mut self, user_id: &str) -> Result<(), RoomError> {
        let (board, seat) = self.board_turn(user_id)?;
        board.suck(seat).map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    /// Point the vacuum, turn it on or off, and suck or blow.
    pub fn aim_vacuum(&mut self, user_id: &str, yaw: f32, on: bool, blow: bool) -> Result<(), RoomError> {
        if self.board_paused(){return Ok(());}

        let seat=self.seat_of(user_id).ok_or(RoomError::WrongPhase)?;
        if self.phase!=Phase::Board{return Ok(());}
        let board=self.board.as_mut().ok_or(RoomError::WrongPhase)?;
        if !matches!(board.step(),TurnStep::Vacuum{..}){return Ok(());}
        board.aim_vacuum_with(seat,yaw,on,blow).map_err(RoomError::Board)?;
        self.turn_idle=0;
        Ok(())
    }

    pub fn aim_walk_vacuum(&mut self, user_id: &str, yaw: f32, pitch: f32, on: bool) -> Result<(), RoomError> {
        self.aim_walk_vacuum_with(user_id,yaw,pitch,on,false)
    }

    pub fn aim_walk_vacuum_with(&mut self, user_id: &str, yaw: f32, pitch: f32, on: bool, blow: bool) -> Result<(), RoomError> {
        if self.board_paused(){return Ok(());}

        let seat=self.seat_of(user_id).ok_or(RoomError::WrongPhase)?;
        if self.phase != Phase::Board { return Ok(()); }
        let board=self.board.as_mut().ok_or(RoomError::WrongPhase)?;
        // Aim packets can already be in flight when a walk lands or reaches
        // a junction. Ignore those without resetting the next decision's clock.
        if !matches!(board.step(),TurnStep::Walking) { return Ok(()); }
        board.aim_walk_vacuum_with(seat,yaw,pitch,on,blow).map_err(RoomError::Board)?;
        self.turn_idle=0;
        Ok(())
    }

    /// Cosmetic facing is tied to the authenticated member, with no target
    /// seat or effect on the turn's idle timer.
    pub fn face(&mut self, user_id: &str, yaw: f32) -> Result<(), RoomError> {
        if self.board_paused(){return Ok(());}

        let seat = self.seat_of(user_id).ok_or(RoomError::WrongPhase)?;
        // Cosmetic/held input may arrive after a sandbox exit or a phase change.
        if self.phase != Phase::Board { return Ok(()); }
        self.board.as_mut().ok_or(RoomError::WrongPhase)?.face(seat, yaw).map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    /// Hold on against the vacuum draining you. Bracing is not your turn, so
    /// it leaves the turn's idle timer alone.
    pub fn brace(&mut self, user_id: &str, on: bool) -> Result<(), RoomError> {
        if self.board_paused(){return Ok(());}

        if self.phase != Phase::Board {
            return if on {Err(RoomError::WrongPhase)}else{Ok(())};
        }
        let seat = self.seat_of(user_id).ok_or(RoomError::WrongPhase)?;
        let board = self.board.as_mut().ok_or(RoomError::WrongPhase)?;
        match board.brace(seat,on) {Err(BoardError::WrongStep) if !on=>Ok(()),result=>result.map_err(RoomError::Board)}
    }

    /// Put the vacuum away.
    pub fn stow_vacuum(&mut self, user_id: &str) -> Result<(), RoomError> {
        let (board, seat) = self.board_turn(user_id)?;
        board.stow_vacuum(seat).map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    /// Throw the snowball you are holding.
    pub fn throw_snowball(&mut self, user_id: &str) -> Result<(), RoomError> {
        let (board, seat) = self.board_turn(user_id)?;
        board.throw_snowball(seat).map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    /// Throw the crate you are holding, to make a barricade.
    pub fn throw_crate(&mut self, user_id: &str) -> Result<(), RoomError> {
        let (board, seat) = self.board_turn(user_id)?;
        board.throw_crate(seat).map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    /// Stop the skill check of the item in hand.
    pub fn check(&mut self, user_id: &str, stop: f32) -> Result<(), RoomError> {
        let (board, seat) = self.board_turn(user_id)?;
        board.check(seat, stop).map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    /// Swing the bat in hand.
    pub fn swing(&mut self, user_id: &str, yaw: f32, stop: f32) -> Result<(), RoomError> {
        let (board, seat) = self.board_turn(user_id)?;
        board.swing(seat, yaw, stop).map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    /// Throw whatever is in hand.
    pub fn lob(&mut self, user_id: &str, yaw: f32, pitch: f32, power: f32) -> Result<(), RoomError> {
        let (board, seat) = self.board_turn(user_id)?;
        board.lob(seat, yaw, pitch, power).map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    /// Buy one of the shop's items or vacuum upgrades, or walk on when neither is given.
    pub fn shop(&mut self, user_id: &str, item: Option<Item>, upgrade: Option<Upgrade>) -> Result<(), RoomError> {
        let (board, seat) = self.board_turn(user_id)?;
        board.shop_with(seat, item, upgrade).map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    /// Stake coins on yourself while the ballot is open.
    pub fn bet(&mut self, user_id: &str, coins: i32) -> Result<(), RoomError> {
        if self.city_mode{return Err(RoomError::WrongPhase);}
        if !matches!(self.phase, Phase::Vote { .. }) {
            return Err(RoomError::WrongPhase);
        }
        let seat = self.seat_of(user_id).ok_or(RoomError::WrongPhase)?;
        let board = self.board.as_mut().ok_or(RoomError::WrongPhase)?;
        board.bet(seat, coins).map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    /// A shout from the sidelines. Anyone in the party can, whoever's turn
    /// it is, as long as they have not just shouted.
    pub fn taunt(&mut self, user_id: &str, taunt: Taunt) -> Result<(), RoomError> {
        if self.board_paused(){return Ok(());}

        let seat = self.seat_of(user_id).ok_or(RoomError::WrongPhase)?;
        if let Some(last) = self.taunted.get(&seat) {
            if self.tick.saturating_sub(*last) < TAUNT_EVERY {
                return Ok(());
            }
        }
        let Some(board) = self.board.as_mut() else {
            return Ok(());
        };
        board.taunt(seat, taunt);
        self.taunted.insert(seat, self.tick);
        self.dirty = true;
        Ok(())
    }

    pub fn choose_branch(&mut self, user_id: &str, node: u8) -> Result<(), RoomError> {
        let (board, seat) = self.board_turn(user_id)?;
        board.choose_branch(seat, node).map_err(RoomError::Board)?;
        self.dirty = true;
        Ok(())
    }

    pub fn end_turn(&mut self, user_id: &str) -> Result<(), RoomError> {
        let (board, seat) = self.board_turn(user_id)?;
        if board.turn_seat() != seat {
            return Err(RoomError::Board(BoardError::NotYourTurn));
        }
        if *board.step() != TurnStep::Done {
            return Err(RoomError::Board(BoardError::WrongStep));
        }
        self.finish_board_turn();
        Ok(())
    }

    /// Hand the turn on, and put the round's bout to a vote once everyone has gone.
    fn finish_board_turn(&mut self) {
        let round_over = self
            .board
            .as_mut()
            .map(|board| board.end_turn())
            .unwrap_or(false);
        self.bot_think = BOT_THINK_TICKS;
        self.turn_idle = 0;
        self.turn_done = 0;
        self.dirty = true;
        if round_over && self.sandbox {
            // No bouts in the sandbox: straight on to the next round.
            if let Some(board) = self.board.as_mut() {
                board.finish_round(&[]);
            }
        } else if round_over {
            if self.board.as_ref().is_some_and(|board|board.round>=board.rounds) {self.open_map_finale(false);}else{self.open_vote();}
        }
    }

    /// The sandbox: the host and a few bots on the chosen board, for as many
    /// rounds as they like, with no bouts.
    pub fn start_sandbox(&mut self, user_id: &str) -> Result<(), RoomError> {
        if self.hosted { return Err(RoomError::Hosted); }
        self.refuse_when_pinned()?;
        self.check_start_sandbox(user_id)?;
        self.finale_preview=false;
        self.opening_minigame=false;
        self.crawler_preview=false;
        while self.members.len() < 4 && self.add_bot(user_id).is_ok() {}
        for member in self.members.iter_mut() {
            member.in_round = true;
        }
        let seats: Vec<u8> = self.members.iter().map(|m| m.seat).collect();
        let mut board = Board::for_room(self.map, &seats, SANDBOX_ROUNDS, self.rng.random());
        board.timed_items = true;
        board.timed_walk = true;
        board.mature = self.mature;
        board.scatter_starts();
        board.endless_vacuum = true;
        board.use_manual_events();
        if let Some(seat) = self.seat_of(user_id) {
            board.dev_first(seat);
        }
        self.board = Some(board);
        self.sandbox = true;
        self.phase = Phase::Board;
        self.turn_idle = 0;
        self.turn_done = 0;
        self.dirty = true;
        Ok(())
    }

    pub fn check_start_sandbox(&self, user_id: &str) -> Result<(), RoomError> {
        if self.hosted { return Err(RoomError::Hosted); }
        if !self.dev_tools && !self.native_mode {
            return Err(RoomError::NoDevTools);
        }
        if !self.is_host(user_id) {
            return Err(RoomError::NotHost);
        }
        if self.phase != Phase::Lobby {
            return Err(RoomError::WrongPhase);
        }
        Ok(())
    }

    pub fn start_sandbox_with_preview(&mut self, user_id: &str, costume: crate::roster::Costume, wardrobe: Option<&crate::roster::Wardrobe>) -> Result<(), RoomError> {
        self.check_start_sandbox(user_id)?;
        crate::roster::validate_sandbox_costume(&costume, wardrobe).map_err(RoomError::InvalidCostume)?;
        let mut costume = costume;
        costume.jersey = wardrobe.and_then(|w| w.jersey.clone()).filter(|_| costume.shirt.as_deref() == Some(crate::roster::PUCKLAB_JERSEY));
        let member = self.members.iter().find(|member| member.user_id == user_id).ok_or(RoomError::WrongPhase)?;
        let original = (user_id.to_string(), member.character.clone(), member.costume.clone());
        self.apply_costume(user_id, costume);
        self.start_sandbox(user_id)?;
        self.sandbox_costume = Some(original);
        Ok(())
    }

    /// Free-roam Cops & Robbers for the host: no night clock, no winner,
    /// and the city tools in `dev`. Gated like the board sandbox.
    pub fn start_city_sandbox(&mut self, user_id: &str, police: bool) -> Result<(), RoomError> {
        if self.hosted { return Err(RoomError::Hosted); }
        self.check_start_sandbox(user_id)?;
        self.choose_city(user_id, 0, 3, police)?;
        while self.members.len() < 4 && self.add_bot(user_id).is_ok() {}
        self.start_city(user_id, false)?;
        if let Some(city) = self.city.as_mut() {
            city.begin_sandbox();
        }
        self.sandbox = true;
        self.dirty = true;
        Ok(())
    }

    /// Back to the lobby from any sandbox, keeping the seats and the sandbox
    /// costume, so another sandbox can start at once.
    fn leave_sandbox_for_lobby(&mut self) {
        self.city = None;
        self.city_mode = false;
        self.board = None;
        self.game = None;
        self.table = None;
        self.finale_preview = false;
        self.crawler_preview = false;
        self.opening_minigame = false;
        self.phase = Phase::Lobby;
        self.members.retain(|m| !m.is_bot || m.seat < 4);
        self.dirty = true;
    }

    /// A seat for a sandbox dummy, with a bot member so it has a name.
    fn sandbox_bot_seat(&mut self) -> Option<u8> {
        let seat = self.free_seat()?;
        let character = self.free_character();
        let name = crate::roster::character(character).map(|c| c.name).unwrap_or("Bot");
        self.members.push(Member {
            user_id: format!("bot-{seat}-{}", self.tick),
            name: name.to_string(),
            avatar_url: String::new(),
            character: character.to_string(),
            costume: None,
            seat,
            is_bot: true,
            connected: true,
            wins: 0,
            stick: Stick::default(),
            input_tick: 0,
            yaw: 0.0,
            pitch: 0.0,
            jump: false,
            crouch: false,
            arena_target: None,
            aim_reach: 0.0,
            fire: false,
            presses: VecDeque::new(),
            ready: false,
            watching: false,
            crownfall: "out",
            unlocked: None,
            unlocked_skins: None,
            tickets: None,
            team_lock: None,
            origin_lobby_id: None,
            rank_label: None,
            away_since: None,
            in_round: true,
        });
        self.members.sort_by_key(|m| m.seat);
        Some(seat)
    }

    fn city_sandbox_tool(&mut self, seat: u8, tool: crate::city_heist::CityTool) -> Result<(), RoomError> {
        use crate::city_heist::CityTool;
        if self.phase != Phase::CityHeist {
            return Err(RoomError::WrongPhase);
        }
        let done = match tool {
            CityTool::Spawn { police, behavior } => {
                let new = self.sandbox_bot_seat().ok_or(RoomError::Full)?;
                let city = self.city.as_mut().ok_or(RoomError::WrongPhase)?;
                city.sandbox_spawn(new, seat, police, behavior)
            }
            CityTool::Despawn => {
                let city = self.city.as_mut().ok_or(RoomError::WrongPhase)?;
                let Some(last) = city.sandbox_spawned().last().copied() else {
                    return Ok(());
                };
                city.sandbox_despawn(last);
                self.members.retain(|m| !(m.is_bot && m.seat == last));
                true
            }
            CityTool::Traffic { level } => {
                if let Some(life) = self.city.as_mut().and_then(|c| c.life.as_mut()) {
                    life.set_traffic_level(level);
                }
                self.board.as_mut().ok_or(RoomError::WrongPhase)?.set_traffic_level(level);
                true
            }
            tool => {
                let (Some(city), Some(board)) = (self.city.as_mut(), self.board.as_mut()) else {
                    return Err(RoomError::WrongPhase);
                };
                match tool {
                    CityTool::Role { police } => city.sandbox_role(seat, police),
                    CityTool::Behave { behavior } => {
                        city.sandbox_behave(behavior);
                        true
                    }
                    CityTool::Alarm { on } => {
                        city.set_alarm(on);
                        true
                    }
                    CityTool::Teleport { place } => city.sandbox_teleport(seat, place, board),
                    CityTool::ResetCar => city.sandbox_reset_car(seat, board),
                    CityTool::Arrest => city.sandbox_arrest(seat),
                    CityTool::Station { station } => city.sandbox_station(seat, station, board),
                    CityTool::Give { item } => city.sandbox_give(seat, item),
                    CityTool::Flat => city.sandbox_flat(seat),
                    CityTool::Skill { level } => {
                        city.set_bot_skill(level.value());
                        true
                    }
                    CityTool::Spawn { .. } | CityTool::Despawn | CityTool::Traffic { .. } => false,
                }
            }
        };
        if done {
            self.dirty = true;
        }
        Ok(())
    }

    /// The sandbox's tools, for whoever is in it.
    pub fn dev(&mut self, user_id: &str, action: DevAction) -> Result<(), RoomError> {
        if self.board_paused()&&action!=DevAction::Exit{return Err(RoomError::WrongPhase);}

        if !self.sandbox {
            return Err(RoomError::NoDevTools);
        }
        let sandbox_access = self.dev_tools || (self.native_mode && self.is_host(user_id));
        match &action {
            DevAction::City { tool } => {
                if !sandbox_access { return Err(RoomError::NoDevTools); }
                let seat = self.seat_of(user_id).ok_or(RoomError::WrongPhase)?;
                return self.city_sandbox_tool(seat, *tool);
            }
            DevAction::CitySandbox { police } => {
                if !sandbox_access { return Err(RoomError::NoDevTools); }
                if !self.is_host(user_id) { return Err(RoomError::NotHost); }
                let police = *police;
                self.leave_sandbox_for_lobby();
                return self.start_city_sandbox(user_id, police);
            }
            DevAction::BoardSandbox => {
                if !sandbox_access { return Err(RoomError::NoDevTools); }
                if !self.is_host(user_id) { return Err(RoomError::NotHost); }
                self.leave_sandbox_for_lobby();
                return self.start_sandbox(user_id);
            }
            DevAction::Bout { key } => {
                if !sandbox_access { return Err(RoomError::NoDevTools); }
                if !self.is_host(user_id) { return Err(RoomError::NotHost); }
                let key = BOUTS.iter().find(|spec| spec.key == key.as_str()).map(|spec| spec.key).ok_or(RoomError::NativeUnsupported)?;
                self.leave_sandbox_for_lobby();
                self.choose_game(user_id, key)?;
                while self.members.len() < 4 && self.add_bot(user_id).is_ok() {}
                self.start(user_id)?;
                self.sandbox = true;
                return Ok(());
            }
            _ => {}
        }
        if action == DevAction::CandyVan {
            if !sandbox_access { return Err(RoomError::NoDevTools); }
            if !self.is_host(user_id) { return Err(RoomError::NotHost); }
            if self.phase != Phase::Board { return Err(RoomError::WrongPhase); }
            self.board.as_mut().ok_or(RoomError::WrongPhase)?.summon_candy_van().map_err(RoomError::Board)?;
            self.dirty = true;
            return Ok(());
        }
        if action==DevAction::Crawler {
            if !sandbox_access{return Err(RoomError::NoDevTools);}
            if !self.is_host(user_id){return Err(RoomError::NotHost);}
            if self.phase!=Phase::Board{return Err(RoomError::WrongPhase);}
            let seat=self.seat_of(user_id).ok_or(RoomError::WrongPhase)?;
            let board=self.board.as_mut().ok_or(RoomError::WrongPhase)?;
            if self.crawler_preview&&board.crawler_view().controller==Some(seat){board.end_crawler_preview(seat);self.crawler_preview=false;}
            else {board.dev_crawler_controller(seat);self.crawler_preview=true;}
            self.dirty=true;return Ok(());
        }
        if action==DevAction::Finale {
            if !sandbox_access {return Err(RoomError::NoDevTools);}
            if !self.is_host(user_id) {return Err(RoomError::NotHost);}
            if self.phase!=Phase::Board {return Err(RoomError::WrongPhase);}
            self.open_map_finale(true);
            return Ok(());
        }
        if action == DevAction::Exit {
            if !self.is_host(user_id) {
                return Err(RoomError::NotHost);
            }
            self.sandbox = false;
            self.opening_minigame=false;
            self.finale_preview=false;
            self.crawler_preview=false;
            self.board = None;
            self.phase = Phase::Lobby;
            if let Some((user_id, character, costume)) = self.sandbox_costume.take() {
                if let Some(member) = self.members.iter_mut().find(|member| member.user_id == user_id) {
                    member.character = character;
                    member.costume = costume;
                }
            }
            self.dirty = true;
            return Ok(());
        }
        let seat = self.seat_of(user_id).ok_or(RoomError::WrongPhase)?;
        let board = self.board.as_mut().ok_or(RoomError::WrongPhase)?;
        match action {
            DevAction::Give { item } => board.dev_give(seat, item),
            DevAction::Coins { coins } => board.dev_coins(seat, coins),
            DevAction::Heal => board.dev_heal(seat),
            DevAction::ZombieKill { seat: who } => board.dev_zombie_kill(who.unwrap_or(seat)),
            DevAction::Prize { seat: who } => board.dev_prize(who.unwrap_or(seat)),
            // Your own jump lands you there as a walk would; a token dragged about only moves.
            DevAction::Teleport { space, seat: who } => board.dev_place(who.unwrap_or(seat), space, who.is_none()),
            DevAction::Exit => {}
            DevAction::Finale => {}
            DevAction::Crawler => {}
            DevAction::CandyVan => {}
            DevAction::City { .. } | DevAction::CitySandbox { .. } | DevAction::BoardSandbox | DevAction::Bout { .. } => {}
        }
        self.dirty = true;
        Ok(())
    }

    /// Practice bots take their board turns a step at a time, and so does a
    /// seat whose player has wandered off or run out of time.
    fn step_board_bots(&mut self) {
        if self.phase != Phase::Board {
            return;
        }
        let Some(board) = self.board.as_ref() else {
            return;
        };
        let seat = board.turn_seat();
        if matches!(board.step(),TurnStep::Raiding) {self.fuse_ticks=0;return;}
        if matches!(board.step(),TurnStep::Driving) {let automatic=self.members.iter().any(|m|m.seat==seat&&(m.is_bot||!m.connected));if automatic {if let Some(board)=self.board.as_mut(){board.bot_drive_tick();}}return;}
        if matches!(board.step(),TurnStep::Position {..}) {
            self.fuse_ticks=0;
            let automatic=self.members.iter().any(|member|member.seat==seat && (member.is_bot || !member.connected)) || self.turn_idle >= TURN_LIMIT_TICKS;
            if automatic {if let Some(board)=self.board.as_mut() {board.bot_position_tick();}}
            return;
        }
        if matches!(board.step(),TurnStep::Walking) {
            let bot=self.members.iter().any(|m|m.seat==seat && (m.is_bot || !m.connected));
            if bot && self.tick%3==0 {
                if let Some(board)=self.board.as_mut() {board.bot_walk_aim(self.bot_skill);}
            }
            return;
        }
        if *board.step() == TurnStep::Done {
            // Nothing left to decide, so the turn hands itself on.
            // A person who has not had their vacuum out gets a moment to
            // take it out once they have landed.
            let person = self.members.iter().any(|m| m.seat == seat && !m.is_bot && m.connected);
            let offer = if person && !board.view().sucked { VACUUM_OFFER_TICKS } else { 0 };
            let wait = if board.timed_walk { LANDED_TICKS + offer } else { DIE_TICKS + HOP_TICKS * board.last_roll().unwrap_or(0) as u32 + LANDED_TICKS + offer };
            self.turn_done += 1;
            if self.turn_done >= wait {
                self.finish_board_turn();
            }
            return;
        }
        // A bomb held too long goes off in the hand, in the sandbox too.
        if matches!(board.step(), TurnStep::Lob { .. } | TurnStep::Swing { .. } | TurnStep::Check { .. }) {
            self.fuse_ticks += 1;
            if self.fuse_ticks as f32 * TICK_DT >= crate::board::BOMB_FUSE {
                self.fuse_ticks = 0;
                if let Some(board) = self.board.as_mut() {
                    board.fuse_out(seat);
                }
                self.dirty = true;
                return;
            }
        } else {
            self.fuse_ticks = 0;
        }
        let is_bot = self.members.iter().any(|m| m.seat == seat && m.is_bot);
        if self.sandbox&&self.crawler_preview&&is_bot&&board.crawler_view().controller.is_some(){return;}
        if self.sandbox {
            // Bots stand where they are, as targets, and a person takes as
            // long as they like.
            if is_bot {
                self.finish_board_turn();
            }
            return;
        }
        let away = self
            .members
            .iter()
            .any(|m| m.seat == seat && !m.is_bot && !m.connected);
        if !(is_bot || away) {
            self.turn_idle += 1;
            if self.turn_idle < TURN_LIMIT_TICKS {
                return;
            }
        }
        if self.bot_think > 0 {
            self.bot_think -= 1;
            return;
        }
        self.bot_think = BOT_THINK_TICKS;
        let Some(board) = self.board.as_mut() else {
            return;
        };
        let action = board.bot_move();
        #[cfg(test)]
        let logged = action.clone();
        let result = match action {
            BotMove::Walk => Ok(()),
            BotMove::Item {
                item,
                target,
                number,
            } => board.use_item_with(seat, item, target, number),
            BotMove::Pass => board.pass_items(seat),
            BotMove::Roll => board.roll(seat).map(|_| ()),
            BotMove::Branch { node } => board.choose_branch(seat, node),
            BotMove::Shop { item, upgrade } => board.shop_with(seat, item, upgrade),
            BotMove::Fire { power } => board.fire(seat, power),
            BotMove::Lob { yaw, pitch, power } => board.lob(seat, yaw, pitch, power),
            BotMove::Swing { yaw, stop } => board.swing(seat, yaw, stop),
            BotMove::Check { stop } => board.check(seat, stop),
            BotMove::Suck => board.suck(seat),
            BotMove::Vacuum { yaw, on, blow } => board.aim_vacuum_with(seat, yaw, on, blow),
            BotMove::StowVacuum => board.stow_vacuum(seat),
            BotMove::ThrowCrate => board.throw_crate(seat),
            BotMove::ThrowSnowball => board.throw_snowball(seat),
            BotMove::EndTurn => {
                #[cfg(test)]
                self.bot_log.push((seat, logged, Ok(())));
                self.finish_board_turn();
                return;
            }
        };
        #[cfg(test)]
        self.bot_log.push((seat, logged, result));
        #[cfg(not(test))]
        let _ = result;
        self.dirty = true;
    }

    fn contestants(&self, all: bool) -> Vec<Contestant> {
        self.members
            .iter()
            .filter(|m| all || m.in_round)
            .enumerate()
            .map(|(index, m)| Contestant {
                seat: m.seat,
                is_bot: m.is_bot,
                skill: if !m.is_bot { 1.0 } else if self.crownfall() {
                    crate::pet_arena::lobby_skill(self.bot_skill)
                } else { self.bot_skill },
                // The board picks the sides for a team bout; without one, fall
                // back to alternating, which is what the bouts used to do.
                team: self
                    .teams
                    .iter()
                    .find(|(seat, _)| *seat == m.seat)
                    .map(|(_, team)| *team)
                    .unwrap_or((index % 2) as u8),
                // In pairs, partners are allies even in a free-for-all.
                ally: self.pairs.iter().position(|&(a, b)| a == m.seat || b == m.seat).map(|index| index as u8),
                body_width: m.costume.as_ref().and_then(|costume| costume.body_width)
                    .filter(|width| width.is_finite() && (0.7..=1.4).contains(width))
                    .unwrap_or(1.0),
                pet: (m.seat + 4) % 8,
            })
            .collect()
    }

    /// Sides for the bout about to start, when it is played in teams.
    fn pick_teams(&mut self) {
        self.teams.clear();
        let Some(spec) = BOUTS.iter().find(|spec| spec.key == self.minigame) else {
            return;
        };
        if spec.format != bout::Format::Teams {
            return;
        }
        let seats: Vec<u8> = self.members.iter().filter(|m| m.in_round).map(|m| m.seat).collect();
        if seats.len() < 2 {
            return;
        }
        if let Some(board) = self.board.as_mut() {
            self.teams = board.team_split(&seats);
        } else if self.crownfall() {
            // Friends against bots: people share a side until it is full,
            // and anyone can trade seats with a bot during the draft.
            let side = crate::pet_arena::side_size(&self.minigame);
            let mut sizes = [0usize; 2];
            let mut people: Vec<&Member> = self.members.iter().filter(|m| m.in_round).collect();
            people.sort_by_key(|m| (m.is_bot, m.seat));
            // Split the lobby: people are dealt to the two sides at random,
            // evenly; bots fill what is left.
            let split = self.crownfall_splits();
            let mut deal = people.iter().filter(|m| !m.is_bot).map(|m| m.seat).collect::<Vec<_>>();
            if split { rand::seq::SliceRandom::shuffle(&mut deal[..], &mut self.rng); }
            for member in people {
                let dealt = deal.iter().position(|seat| *seat == member.seat);
                let want = match dealt {
                    Some(place) if split => place % 2,
                    _ => usize::from(member.is_bot),
                };
                let team = if sizes[want] < side { want } else { 1 - want };
                sizes[team] += 1;
                self.teams.push((member.seat, team as u8));
            }
        } else {
            let mut shuffled = seats;
            rand::seq::SliceRandom::shuffle(&mut shuffled[..], &mut self.rng);
            for (index, seat) in shuffled.into_iter().enumerate() {
                self.teams.push((seat, (index % 2) as u8));
            }
        }
    }
    fn crownfall_splits(&self) -> bool {
        let side = crate::pet_arena::side_size(&self.minigame);
        let people = self.members.iter().filter(|m| !m.is_bot).count();
        self.crownfall_split.unwrap_or(people > side)
    }
    /// The playable lesson: a Rush for one person against Easy bots, with
    /// the steps in the snapshot's `lesson`.
    pub fn start_crownfall_lesson(&mut self, user_id: &str) -> Result<(), RoomError> {
        self.choose_game(user_id, crate::pet_arena::SHORT_KEY)?;
        self.crownfall_lesson = true;
        let started = self.start(user_id);
        if started.is_err() { self.crownfall_lesson = false; }
        started
    }
    pub fn set_cross_lobby(&mut self, cross_lobby: bool, ranked: bool) {
        self.cross_lobby = cross_lobby;
        self.ranked = ranked;
        if cross_lobby {
            self.crownfall_split = Some(true);
        }
        if let Some(arena) = self.arena() {
            arena.set_cross_lobby(cross_lobby);
            arena.set_ranked(ranked);
        }
        self.dirty = true;
    }

    pub fn set_member_team_lock(&mut self, user_id: &str, team: Option<u8>, origin_lobby: Option<String>) {
        if let Some(member) = self.members.iter_mut().find(|m| m.user_id == user_id) {
            member.team_lock = team.map(|t| t.min(1));
            member.origin_lobby_id = origin_lobby;
            self.dirty = true;
        }
    }

    pub fn set_member_rank(&mut self, user_id: &str, label: Option<String>) {
        if let Some(member) = self.members.iter_mut().find(|m| m.user_id == user_id) {
            if member.rank_label != label {
                member.rank_label = label;
                self.dirty = true;
            }
        }
    }

    pub fn set_member_lifetime_props(&mut self, user_id: &str, lifetime_total: u64) {
        self.props_lifetime.insert(user_id.to_string(), lifetime_total);
    }

    fn reset_props_for_new_match(&mut self) {
        self.props_seq = self.props_seq.saturating_add(1);
        self.props_match_id = if self.props_seq <= 1 {
            self.match_id.clone()
        } else {
            format!("{}:{}", self.match_id, self.props_seq)
        };
        self.props_given.clear();
        self.props_counts.clear();
    }

    pub fn seat_props_counts(&self) -> Vec<crate::ranked::SeatProps> {
        let mut humans: Vec<&Member> = self.members.iter().filter(|m| !m.is_bot).collect();
        humans.sort_by_key(|m| m.seat);
        humans
            .into_iter()
            .map(|m| {
                let (gg, clutch, team_player) =
                    self.props_counts.get(&m.seat).copied().unwrap_or((0, 0, 0));
                let lifetime_total = self.props_lifetime.get(&m.user_id).copied().unwrap_or(0);
                crate::ranked::SeatProps {
                    seat: m.seat,
                    gg,
                    clutch,
                    team_player,
                    total: gg + clutch + team_player,
                    lifetime_total,
                }
            })
            .collect()
    }

    /// Commends `target_seat` once per `(giver_seat, target_seat)` per match.
    pub fn give_props(
        &mut self,
        giver_user_id: &str,
        target_seat: u8,
        kind: &str,
    ) -> Result<GivePropsResult, RoomError> {
        let parsed_kind = crate::ranked::PropsKind::parse(kind)
            .ok_or(RoomError::InvalidProps("Unknown commendation kind."))?;
        let giver = self
            .members
            .iter()
            .find(|m| m.user_id == giver_user_id && !m.is_bot)
            .ok_or(RoomError::NotInMatch)?;
        let giver_seat = giver.seat;
        let giver_uid = giver.user_id.clone();

        let target = self
            .members
            .iter()
            .find(|m| m.seat == target_seat)
            .ok_or(RoomError::InvalidProps("No player at that seat."))?;
        if target.is_bot {
            return Err(RoomError::InvalidProps("Cannot give props to a bot."));
        }
        if target.seat == giver_seat || target.user_id == giver_uid {
            return Err(RoomError::InvalidProps("Cannot give props to yourself."));
        }
        let recipient_uid = target.user_id.clone();

        if !self.props_given.insert((giver_seat, target_seat)) {
            return Err(RoomError::InvalidProps(
                "You already gave props to that player this match.",
            ));
        }

        let entry = self.props_counts.entry(target_seat).or_insert((0, 0, 0));
        match parsed_kind {
            crate::ranked::PropsKind::Gg => entry.0 += 1,
            crate::ranked::PropsKind::Clutch => entry.1 += 1,
            crate::ranked::PropsKind::TeamPlayer => entry.2 += 1,
        }
        *self.props_lifetime.entry(recipient_uid.clone()).or_insert(0) += 1;

        Ok(GivePropsResult {
            match_id: self.props_match_id.clone(),
            giver_user_id: giver_uid,
            recipient_user_id: recipient_uid,
            giver_seat,
            target_seat,
            kind: parsed_kind,
            counts: self.seat_props_counts(),
        })
    }

    /// Returns `(bout_number, format_key, winner_team, [(user_id, team)])` when a ranked
    /// Crownfall match finishes.
    pub fn ranked_bout_outcome(&self) -> Option<(u32, &'static str, u8, Vec<(String, u8)>)> {
        if !self.ranked || !self.crownfall() {
            return None;
        }
        let Phase::Results { placements, .. } = &self.phase else {
            return None;
        };
        let bout = self.last_bout.as_ref()?;
        if bout.number != self.bouts || !crate::pet_arena::is_crownfall(bout.key) {
            return None;
        }
        let mut seat_teams: std::collections::HashMap<u8, u8> = std::collections::HashMap::new();
        if let Some(snap) = self.snapshot() {
            if let Some(players) = snap.get("players").and_then(|v| v.as_array()) {
                for p in players {
                    if let (Some(seat), Some(team)) = (
                        p.get("seat").and_then(|v| v.as_u64()).map(|s| s as u8),
                        p.get("team").and_then(|v| v.as_u64()).map(|t| t as u8),
                    ) {
                        seat_teams.insert(seat, team);
                    }
                }
            }
        }
        let team_of_member = |m: &Member| -> Option<u8> {
            m.team_lock.or_else(|| seat_teams.get(&m.seat).copied())
        };
        let first_group = placements.first()?;
        let mut winning_teams: Vec<u8> = first_group
            .iter()
            .filter_map(|seat| {
                seat_teams.get(seat).copied().or_else(|| {
                    self.members
                        .iter()
                        .find(|m| m.seat == *seat)
                        .and_then(|m| m.team_lock)
                })
            })
            .collect();
        winning_teams.sort_unstable();
        winning_teams.dedup();
        if winning_teams.len() != 1 {
            return None;
        }
        let winner_team = winning_teams[0];
        let participants: Vec<(String, u8)> = bout
            .players
            .iter()
            .filter_map(|(user_id, _)| {
                let m = self
                    .members
                    .iter()
                    .find(|m| &m.user_id == user_id && !m.is_bot)?;
                let team = team_of_member(m)?;
                Some((user_id.clone(), team))
            })
            .collect();
        if participants.is_empty() {
            return None;
        }
        Some((bout.number, bout.key, winner_team, participants))
    }

    pub fn is_cross_lobby(&self) -> bool {
        self.cross_lobby
    }

    pub fn origin_lobby_of(&self, user_id: &str) -> Option<&str> {
        self.members
            .iter()
            .find(|m| m.user_id == user_id)
            .and_then(|m| m.origin_lobby_id.as_deref())
    }

    /// Starts a cross-lobby Snowdrift match in `format` (`split = true`, `cross_lobby = true`),
    /// auto-seating all connected human members onto their locked team (`0` or `1`), and
    /// immediately entering `LastCall`.
    pub fn start_cross_lobby_crownfall(&mut self, format: &str) -> Result<(), RoomError> {
        if !crate::pet_arena::is_crownfall(format) {
            return Err(RoomError::UnknownMinigame);
        }
        let found = bout::find(format).ok_or(RoomError::UnknownMinigame)?;
        self.minigame = found.key;
        self.party_mode = false;
        self.city_mode = false;
        self.board = None;
        self.table = None;
        self.hosted = true;
        self.cross_lobby = true;
        self.crownfall_split = Some(true);
        self.crownfall_lesson = false;
        self.fresh_crownfall_room();
        let ranked = self.ranked;
        if let Some(arena) = self.arena() {
            arena.set_cross_lobby(true);
            arena.set_ranked(ranked);
        }
        let users: Vec<String> = self
            .members
            .iter()
            .filter(|m| !m.is_bot && m.connected)
            .map(|m| m.user_id.clone())
            .collect();
        for user_id in users {
            let _ = self.crownfall_join(&user_id, &[], None);
        }
        if let Some(arena) = self.arena() {
            arena.start_last_call();
        }
        self.dirty = true;
        Ok(())
    }

    /// The host's Crownfall setup card.
    pub fn crownfall_setup(&mut self, user_id: &str, split: Option<bool>) -> Result<(), RoomError> {
        self.crownfall_setup_sized(user_id, split, None)
    }
    /// The host's Crownfall setup card with optional Showdown team size (`1..=5`).
    pub fn crownfall_setup_sized(
        &mut self,
        user_id: &str,
        split: Option<bool>,
        side: Option<u8>,
    ) -> Result<(), RoomError> {
        if self.cross_lobby { return Err(RoomError::Hosted); }
        if !self.is_host(user_id) { return Err(RoomError::NotHost); }
        let new_side = side.map(|s| s.clamp(1, 5));
        if self.phase != Phase::Lobby {
            if let Some(target_side) = new_side {
                if self.minigame != crate::pet_arena::SHORT_KEY {
                    return Err(RoomError::WrongPhase);
                }
                let open = self.crownfall_seating().ok().and_then(|arena| arena.room_stage())
                    == Some(crate::pet_arena::RoomStage::Open);
                if !open { return Err(RoomError::WrongPhase); }
                if self.members.iter().filter(|m| !m.is_bot).count() > usize::from(target_side) * 2 {
                    return Err(RoomError::TooManyPlayers);
                }
                if target_side != self.crownfall_side {
                    let playing = self.crownfall_joined.iter()
                        .filter(|user| self.members.iter().any(|m| &m.user_id == *user && m.in_round))
                        .cloned().collect::<Vec<_>>();
                    let watching = self.members.iter().filter(|m| m.watching).map(|m| m.user_id.clone())
                        .collect::<Vec<_>>();
                    self.crownfall_side = target_side;
                    if let Some(split) = split { self.crownfall_split = Some(split); }
                    self.fresh_crownfall_room();
                    for user in &playing {
                        if self.crownfall_join(user, &[], None).is_err() {
                            if let Some(member) = self.members.iter_mut().find(|m| &m.user_id == user) {
                                member.watching = true;
                            }
                        }
                    }
                    for member in &mut self.members {
                        if watching.contains(&member.user_id) { member.watching = true; }
                    }
                    self.dirty = true;
                    return Ok(());
                }
            }
            // In the open room the host may still change who plays whom.
            let Some(split) = split else {
                if new_side.is_some() { return Ok(()); }
                return Err(RoomError::WrongPhase);
            };
            self.crownfall_seating().map_err(|_| RoomError::WrongPhase)?
                .set_split(split).map_err(RoomError::Seat)?;
            self.crownfall_split = Some(split);
            self.dirty = true;
            return Ok(());
        }
        if let Some(target_side) = new_side { self.crownfall_side = target_side; }
        if split.is_some() { self.crownfall_split = split; }
        self.dirty = true;
        Ok(())
    }
    /// The host's Clash, Rush or Duel. In the lobby it is the bout the lobby
    /// plays; in the open room the room starts again in the new format, with
    /// everyone who had joined sitting down again and watchers still watching.
    pub fn crownfall_format(&mut self, user_id: &str, key: &str) -> Result<(), RoomError> {
        if self.cross_lobby { return Err(RoomError::Hosted); }
        if !crate::pet_arena::is_crownfall(key) { return Err(RoomError::UnknownMinigame); }
        if self.phase == Phase::Lobby { return self.choose_game(user_id, key); }
        if self.hosted { return if key == self.minigame { Ok(()) } else { Err(RoomError::Hosted) }; }
        self.refuse_when_pinned()?;
        if self.native_mode && !NATIVE_BOUTS.contains(&key) { return Err(RoomError::NativeUnsupported); }
        if !self.is_host(user_id) { return Err(RoomError::NotHost); }
        let open = self.crownfall_seating().ok().and_then(|arena| arena.room_stage())
            == Some(crate::pet_arena::RoomStage::Open);
        if !open { return Err(RoomError::WrongPhase); }
        if key == self.minigame { return Ok(()); }
        let found = bout::find(key).ok_or(RoomError::UnknownMinigame)?;
        if self.members.iter().filter(|m| !m.is_bot).count() > found.max_players {
            return Err(RoomError::TooManyPlayers);
        }
        let playing = self.crownfall_joined.iter()
            .filter(|user| self.members.iter().any(|m| &m.user_id == *user && m.in_round))
            .cloned().collect::<Vec<_>>();
        let watching = self.members.iter().filter(|m| m.watching).map(|m| m.user_id.clone())
            .collect::<Vec<_>>();
        self.minigame = found.key;
        self.fresh_crownfall_room();
        for user in &playing {
            if self.crownfall_join(user, &[], None).is_err() {
                if let Some(member) = self.members.iter_mut().find(|m| &m.user_id == user) {
                    member.watching = true;
                }
            }
        }
        for member in &mut self.members {
            if watching.contains(&member.user_id) { member.watching = true; }
        }
        Ok(())
    }
    fn crownfall(&self) -> bool {
        crate::pet_arena::is_crownfall(&self.minigame)
    }
    /// A Crownfall room or match of its own, not a bout of a Tawkathon.
    fn crownfall_open(&self) -> bool {
        self.crownfall() && self.board.is_none()
            && matches!(self.phase, Phase::Countdown { .. } | Phase::Playing | Phase::Results { .. })
    }
    fn arena(&mut self) -> Option<&mut crate::pet_arena::PetArena> {
        self.game.as_mut()?.as_any_mut()?.downcast_mut()
    }
    pub fn in_crownfall_draft(&mut self) -> bool {
        self.crownfall_open()
            && self.phase == Phase::Playing
            && self.arena().is_some_and(|arena| arena.is_drafting())
    }
    /// The Crownfall room while people can still sit down or get up.
    fn crownfall_seating(&mut self) -> Result<&mut crate::pet_arena::PetArena, RoomError> {
        if !self.crownfall_open() || self.phase != Phase::Playing {
            return Err(RoomError::NotInMatch);
        }
        self.arena().filter(|arena| arena.room_stage().is_some()).ok_or(RoomError::NotInMatch)
    }
    fn crownfall_state(&self, member: &Member) -> &'static str {
        if member.is_bot || !self.crownfall_open() { "out" }
        else if member.in_round { "playing" }
        else if member.watching { "watching" }
        else { "out" }
    }
    fn crownfall_starter(&self) -> Option<String> {
        if !self.crownfall_open() { return None; }
        let here = |user: &String| self.members.iter()
            .any(|m| &m.user_id == user && m.connected && !m.is_bot);
        self.host_id.clone().filter(here)
            .or_else(|| self.crownfall_joined.iter().find(|user| here(user)
                && self.members.iter().any(|m| &m.user_id == *user && m.in_round)).cloned())
            .or_else(|| self.members.iter().find(|m| m.connected && !m.is_bot)
                .map(|m| m.user_id.clone()))
    }
    /// Solo practice: the match begins once the player has locked in, with
    /// no Start to press.
    pub fn crownfall_start_when_ready(&mut self, on: bool) {
        self.crownfall_start_when_ready = on;
        if let Some(arena) = self.arena() { arena.start_when_ready(on); }
    }
    /// Starting Crownfall opens its match room: every seat a bot of the
    /// arena's own, only the host seated, nothing timed until Start.
    fn open_crownfall_room(&mut self, user_id: &str) -> Result<(), RoomError> {
        self.fresh_crownfall_room();
        self.crownfall_join(user_id, &[], None)
    }
    fn fresh_crownfall_room(&mut self) {
        self.members.retain(|m| !m.is_bot);
        for member in &mut self.members {
            member.in_round = false;
            member.watching = false;
            member.presses.clear();
        }
        self.crownfall_ended_by = None;
        self.crownfall_joined.clear();
        self.teams.clear();
        self.reset_props_for_new_match();
        let mut arena = crate::pet_arena::PetArena::new_format_room_sized(
            self.minigame,
            self.crownfall_splits(),
            crate::pet_arena::lobby_skill(self.bot_skill),
            self.rng.random(),
            usize::from(self.crownfall_side),
        );
        arena.start_when_ready(self.crownfall_start_when_ready);
        arena.set_ranked(self.ranked);
        let game: Box<dyn Bout> = Box::new(arena);
        self.game = Some(game);
        self.phase_ticks = 0;
        self.phase = Phase::Playing;
        self.dirty = true;
    }
    /// Sits a member down in the Crownfall room: in the seat the room
    /// suggests from the positions they like, most played first, or in the
    /// bot seat they name (team * 4 + slot). In a running match they wait
    /// for the bot to be somewhere safe.
    pub fn crownfall_join(&mut self, user_id: &str, prefer: &[u8], seat: Option<u8>)
        -> Result<(), RoomError> {
        let (who, team_lock) = self.contestants(true).into_iter().zip(&self.members)
            .find(|(_, m)| m.user_id == user_id && !m.is_bot && m.connected)
            .map(|(contestant, m)| (Contestant { is_bot: false, ..contestant }, m.team_lock))
            .ok_or(RoomError::NotInMatch)?;
        self.crownfall_seating()?.join_seat_locked(&who, prefer, seat, team_lock).map_err(RoomError::Seat)?;
        self.sync_arena_unlocks();
        if let Some(member) = self.members.iter_mut().find(|m| m.user_id == user_id) {
            member.in_round = true;
            member.watching = false;
            member.input_tick = 0;
            member.stick = Stick::default();
            member.fire = false;
            member.presses.clear();
        }
        if !self.crownfall_joined.iter().any(|user| user == user_id) {
            self.crownfall_joined.push(user_id.to_string());
        }
        self.dirty = true;
        Ok(())
    }
    /// Watch the match the room has open without a seat in it.
    pub fn crownfall_watch(&mut self, user_id: &str) -> Result<(), RoomError> {
        self.crownfall_seating()?;
        if self.members.iter().any(|m| m.user_id == user_id && m.in_round) {
            self.crownfall_leave(user_id)?;
            if self.phase != Phase::Playing { return Ok(()); }
        }
        let member = self.members.iter_mut().find(|m| m.user_id == user_id && !m.is_bot)
            .ok_or(RoomError::NotInMatch)?;
        member.watching = true;
        self.dirty = true;
        Ok(())
    }
    /// Opens a fresh Crownfall room for `self.minigame`, marks `user_id` as
    /// watching, and advances past open/draft into an all-bot match ready to watch.
    pub fn start_crownfall_watch(&mut self, user_id: &str) -> Result<(), RoomError> {
        self.settle_pin();
        if !self.is_host(user_id) { return Err(RoomError::NotHost); }
        if self.phase != Phase::Lobby { return Err(RoomError::WrongPhase); }
        if !self.crownfall() { return Err(RoomError::UnknownMinigame); }
        self.crownfall_lesson = false;
        self.fresh_crownfall_room();
        let member = self.members.iter_mut()
            .find(|m| m.user_id == user_id && !m.is_bot)
            .ok_or(RoomError::NotInMatch)?;
        member.watching = true;
        self.crownfall_seating()?.begin_or_watch(true).map_err(RoomError::Seat)?;
        for _ in 0..(TICK_HZ * 5) {
            if self.arena().and_then(|arena| arena.room_stage())
                == Some(crate::pet_arena::RoomStage::Match) {
                break;
            }
            self.step();
        }
        self.dirty = true;
        Ok(())
    }
    /// The host's Start, or with the host away the longest-seated person's:
    /// Last call for anyone not locked in, or the three seconds before the gates.
    pub fn crownfall_begin(&mut self, user_id: &str) -> Result<(), RoomError> {
        if self.crownfall_starter().as_deref() != Some(user_id) { return Err(RoomError::NotHost); }
        let has_watchers = self.members.iter().any(|m| !m.is_bot && m.connected && m.watching);
        self.crownfall_seating()?.begin_or_watch(has_watchers).map_err(RoomError::Seat)?;
        self.dirty = true;
        Ok(())
    }
    /// A person stops playing for good, or stops watching: a bot keeps
    /// their champion as it stands and the seat is anyone's to take by
    /// joining. They stay in the lobby.
    pub fn crownfall_leave(&mut self, user_id: &str) -> Result<(), RoomError> {
        if !self.crownfall_open() || matches!(self.phase, Phase::Results { .. }) {
            return Err(RoomError::NotInMatch);
        }
        let member = self.members.iter_mut()
            .find(|m| m.user_id == user_id && !m.is_bot && (m.in_round || m.watching))
            .ok_or(RoomError::NotInMatch)?;
        let playing = std::mem::take(&mut member.in_round);
        member.watching = false;
        member.stick = Stick::default();
        member.fire = false;
        member.arena_target = None;
        member.presses.clear();
        let seat = member.seat;
        self.crownfall_joined.retain(|user| user != user_id);
        self.dirty = true;
        if playing {
            if let Some(arena) = self.arena() { arena.leave_seat(seat); }
        }
        self.close_crownfall_if_empty();
        Ok(())
    }
    /// A match nobody is playing or watching any more ends for the room. The open room
    /// stays: people can still sit down.
    fn close_crownfall_if_empty(&mut self) {
        if self.members.iter().any(|m| !m.is_bot && (m.in_round || (m.connected && m.watching))) {
            return;
        }
        let stage = self.arena().map(|arena| arena.room_stage());
        if !matches!(stage, Some(Some(crate::pet_arena::RoomStage::Open | crate::pet_arena::RoomStage::Call))) {
            self.close_crownfall();
        }
    }
    /// The host ends the Crownfall room or match for everyone, with no
    /// result: every member is back in the lobby.
    pub fn crownfall_end(&mut self, user_id: &str) -> Result<(), RoomError> {
        if self.cross_lobby { return Err(RoomError::Hosted); }
        if !self.is_host(user_id) { return Err(RoomError::NotHost); }
        if !self.crownfall_open() { return Err(RoomError::NotInMatch); }
        self.crownfall_ended_by = self.members.iter().find(|m| m.user_id == user_id)
            .map(|m| m.name.clone());
        self.close_crownfall();
        Ok(())
    }
    fn close_crownfall(&mut self) {
        self.game = None;
        self.teams.clear();
        self.members.retain(|m| !m.is_bot);
        for member in &mut self.members {
            member.in_round = false;
            member.watching = false;
            member.presses.clear();
        }
        self.crownfall_joined.clear();
        self.phase = Phase::Lobby;
        self.rebuild_preview();
        self.dirty = true;
    }

    /// True once gameplay has actually started (not lobby, practice warm-up,
    /// countdown, vote, or post-game results).
    pub fn game_started(&self) -> bool {
        match &self.phase {
            Phase::Lobby
            | Phase::Practice { .. }
            | Phase::Countdown { .. }
            | Phase::Vote { .. }
            | Phase::Results { .. }
            | Phase::GameOver { .. } => false,
            Phase::Playing | Phase::CityHeist => {
                if let Some(snap) = self.snapshot() {
                    if snap["draft"] == true
                        || snap["summary"].is_object()
                        || snap["ended"] == true
                        || snap["winner"].is_string()
                        || snap["started"] == false
                    {
                        return false;
                    }
                }
                true
            }
            Phase::Board | Phase::MapFinale | Phase::Table => true,
        }
    }

    /// True if at least one connected human player other than `excluding` is still alive in the active game.
    pub fn any_other_human_alive(&self, excluding: Option<&str>) -> bool {
        let humans: Vec<u8> = self
            .members
            .iter()
            .filter(|m| {
                !m.is_bot
                    && m.connected
                    && excluding != Some(m.user_id.as_str())
                    && (m.in_round || matches!(self.phase, Phase::CityHeist))
            })
            .map(|m| m.seat)
            .collect();
        if humans.is_empty() {
            return false;
        }
        let Some(snap) = self.snapshot() else {
            return true;
        };
        let list = ["players", "actors", "fighters", "racers", "crew", "runners"]
            .iter()
            .find_map(|key| snap[*key].as_array());
        let Some(list) = list else {
            return true;
        };
        humans.iter().any(|&seat| {
            let Some(entry) = list.iter().find(|p| p["seat"].as_u64() == Some(u64::from(seat)))
            else {
                return false;
            };
            !player_entry_eliminated(entry)
        })
    }

    /// True if at least one connected human player is still alive in the active game.
    pub fn any_human_alive(&self) -> bool {
        self.any_other_human_alive(None)
    }

    /// Return the room to the lobby / game picker when the game hasn't started yet
    /// or when no other human players are still alive.
    pub fn return_to_lobby(&mut self, user_id: &str) -> Result<(), RoomError> {
        if self.cross_lobby {
            return Err(RoomError::Hosted);
        }
        if !self.members.iter().any(|m| m.user_id == user_id) {
            return Err(RoomError::NotInMatch);
        }
        if self.phase == Phase::Lobby {
            return Ok(());
        }
        if self.game_started() && self.any_other_human_alive(Some(user_id)) {
            return Err(RoomError::WrongPhase);
        }
        self.city = None;
        self.city_mode = false;
        self.board = None;
        self.game = None;
        self.table = None;
        self.table_order.clear();
        self.teams.clear();
        self.crownfall_joined.clear();
        self.finale_preview = false;
        self.crawler_preview = false;
        self.opening_minigame = false;
        for member in &mut self.members {
            member.in_round = false;
            member.ready = false;
            member.watching = false;
            member.presses.clear();
        }
        self.phase = Phase::Lobby;
        self.rebuild_preview();
        self.dirty = true;
        Ok(())
    }
    /// In the lobby the arena shows everyone on their starting spots.
    fn rebuild_preview(&mut self) {
        if self.table_spec().is_some() {
            self.game = None;
            return;
        }
        if self.phase == Phase::Lobby {
            let contestants = self.contestants(true);
            self.game = bout::create(self.minigame, &contestants, self.rng.random());
            if let Some(game) = self.game.as_mut() { game.rotate_lead(&self.leads); }
            self.sync_arena_unlocks();
        }
    }

    fn rebuild_game(&mut self) {
        self.reset_props_for_new_match();
        self.pick_teams();
        let contestants = self.contestants(false);
        self.game = bout::create(self.minigame, &contestants, self.rng.random());
        if self.crownfall() {
            let lesson = std::mem::take(&mut self.crownfall_lesson);
            let options = serde_json::json!({"lesson":lesson,
                "bot_skill":crate::pet_arena::lobby_skill(self.bot_skill)});
            if let Some(game) = self.game.as_mut() { game.configure(&options); }
        } else if self.party_mode {
            // Multi-round Tawkathon board parties run brisk ~75 s bouts while standalone keeps 3-4 m.
            let options = serde_json::json!({"seconds": 75.0});
            if let Some(game) = self.game.as_mut() { game.configure(&options); }
        }
        if let Some(game) = self.game.as_mut() { game.rotate_lead(&self.leads); }
        self.sync_arena_unlocks();
        for member in &mut self.members {
            member.presses.clear();
        }
    }

    /// Opens the ballot at once, for scripted reviews.
    #[cfg(any(test, feature = "qa"))]
    pub fn qa_open_vote(&mut self) {
        self.open_vote();
    }

    /// Puts `user_id` in a portal duel against the first enemy, for scripted
    /// reviews.
    /// `game` names one of the portal minigames by its place in the list.
    #[cfg(any(test, feature = "qa"))]
    pub fn qa_portal_duel(&mut self, user_id: &str, game: Option<usize>) -> bool {
        let Some(seat) = self.seat_of(user_id) else { return false };
        self.arena().is_some_and(|arena| {
            if let Some(game) = game.filter(|game| *game < crate::pet_arena::PORTAL_GAMES.len()) {
                arena.qa_portal_games(std::slice::from_ref(&crate::pet_arena::PORTAL_GAMES[game]));
            }
            arena.qa_portal_duel(seat)
        })
    }

    /// The ballot holds a few random bouts that fit the round, leaving out the
    /// one just played when there are enough others. Guarantees team games can
    /// trigger alongside free-for-alls, and keeps long MOBA arenas off party/city ballots.
    fn open_vote(&mut self) {
        let players = self.members.iter().filter(|m| m.in_round).count();
        let mut pool: Vec<&'static str> = BOUTS
            .iter()
            .filter(|spec| {
                spec.fits(players)
                    && !crate::pet_arena::is_crownfall(spec.key)
                    && if self.native_mode {
                        NATIVE_BOUTS.contains(&spec.key)
                    } else {
                        crate::classic::BOUTS.contains(&spec.key)
                    }
            })
            .map(|spec| spec.key)
            .collect();
        if pool.len() > VOTE_OPTIONS {
            pool.retain(|key| *key != self.minigame);
        }
        let mut options = Vec::new();
        // Ensure at least one team minigame is offered on every intermission/round ballot
        // whenever a fitting team game exists, so team games can always trigger!
        let team_indices: Vec<usize> = pool
            .iter()
            .enumerate()
            .filter(|(_, key)| {
                BOUTS
                    .iter()
                    .find(|s| s.key == **key)
                    .is_some_and(|s| s.format == bout::Format::Teams)
            })
            .map(|(i, _)| i)
            .collect();
        if !team_indices.is_empty() && VOTE_OPTIONS > 0 {
            let pick = team_indices[self.rng.random_range(0..team_indices.len())];
            options.push(pool.swap_remove(pick));
        }
        while options.len() < VOTE_OPTIONS && !pool.is_empty() {
            options.push(pool.swap_remove(self.rng.random_range(0..pool.len())));
        }
        if options.is_empty() {
            options.push(self.minigame);
        }
        rand::seq::SliceRandom::shuffle(&mut options[..], &mut self.rng);
        self.phase_ticks = VOTE_TICKS;
        self.phase = Phase::Vote {
            seconds: VOTE_TICKS as f32 / TICK_HZ as f32,
            options,
            votes: Vec::new(),
        };
        self.dirty = true;
    }

    fn open_map_finale(&mut self,preview:bool) {
        let seats:Vec<_>=self.members.iter().filter(|member|member.in_round).map(|member|member.seat).collect();
        let eligible:Vec<_>=self.members.iter().filter(|member|member.in_round&&member.connected).map(|member|member.seat).collect();
        if let Some(board)=self.board.as_mut() {board.start_map_finale(&seats,&eligible);}
        for member in &mut self.members {member.stick=Stick::default();member.fire=false;member.input_tick=0;}
        self.finale_preview=preview;self.game=None;self.last_bout=None;self.phase=Phase::MapFinale;self.dirty=true;
    }

    fn step_map_finale(&mut self) {
        let eligible:Vec<_>=self.members.iter().filter(|member|member.connected&&member.in_round).map(|member|member.seat).collect();
        let mut inputs:Vec<_>=self.members.iter().filter(|member|!member.is_bot&&member.connected&&member.in_round).map(|member|(member.seat,if self.tick.saturating_sub(member.input_tick)<=TICK_HZ as u64*35/100 {member.stick}else{Stick::default()})).collect();
        let bots:Vec<_>=self.members.iter().filter(|member|member.is_bot&&member.connected&&member.in_round).map(|member|member.seat).collect();
        let Some(board)=self.board.as_mut() else{return;};
        board.traffic_tick(TICK_DT);board.pedestrians_tick(TICK_DT);
        for seat in bots {inputs.push((seat,board.finale_bot_input(seat)));}
        let result=board.finale_tick(TICK_DT,&inputs,&eligible);
        if self.tick%3==0 {self.dirty=true;}
        if let Some(placements)=result {
            if !self.finale_preview {
                if let Some(winners)=placements.first() {for member in &mut self.members {if winners.contains(&member.seat) {member.wins+=1;}}}
            }
            self.phase_ticks=RESULTS_TICKS;
            self.phase=Phase::Results{seconds:RESULTS_TICKS as f32/TICK_HZ as f32,placements};
            self.dirty=true;
        }
    }

    pub fn vote(&mut self, user_id: &str, key: &str) -> Result<(), RoomError> {
        let seat = self
            .members
            .iter()
            .find(|m| m.user_id == user_id && m.in_round)
            .map(|m| m.seat)
            .ok_or(RoomError::WrongPhase)?;
        self.cast_vote(seat, key)
    }

    fn cast_vote(&mut self, seat: u8, key: &str) -> Result<(), RoomError> {
        let Phase::Vote { options, votes, .. } = &mut self.phase else {
            return Err(RoomError::WrongPhase);
        };
        let key = *options
            .iter()
            .find(|option| **option == key)
            .ok_or(RoomError::UnknownMinigame)?;
        votes.retain(|vote| vote.seat != seat);
        votes.push(BoutVote { seat, key });
        self.dirty = true;
        Ok(())
    }

    fn step_vote(&mut self) {
        self.phase_ticks = self.phase_ticks.saturating_sub(1);
        if self.phase_ticks == VOTE_TICKS - BOT_VOTE_TICKS {
            self.cast_bot_votes();
        }
        let Phase::Vote { options, votes, .. } = self.phase.clone() else {
            return;
        };
        let everyone_in = self
            .members
            .iter()
            .filter(|m| m.in_round && (m.is_bot || m.connected))
            .all(|m| votes.iter().any(|v| v.seat == m.seat));
        if self.phase_ticks == 0 || everyone_in {
            self.minigame = self.tally(&options, &votes);
            self.rebuild_game();
            self.start_practice();
        } else if self.phase_ticks % TICK_HZ == 0 {
            self.phase = Phase::Vote {
                seconds: self.phase_ticks as f32 / TICK_HZ as f32,
                options,
                votes,
            };
            self.dirty = true;
        }
    }

    fn cast_bot_votes(&mut self) {
        let Phase::Vote { options, votes, .. } = &self.phase else {
            return;
        };
        let options = options.clone();
        let bots: Vec<u8> = self
            .members
            .iter()
            .filter(|m| m.in_round && m.is_bot && !votes.iter().any(|v| v.seat == m.seat))
            .map(|m| m.seat)
            .collect();
        for seat in bots {
            let key = options[self.rng.random_range(0..options.len())];
            let _ = self.cast_vote(seat, key);
        }
    }

    /// Most votes wins; a tie, or no votes at all, is settled at random.
    fn tally(&mut self, options: &[&'static str], votes: &[BoutVote]) -> &'static str {
        let count = |key: &str| votes.iter().filter(|v| v.key == key).count();
        let best = options.iter().map(|k| count(k)).max().unwrap_or(0);
        let leaders: Vec<&'static str> = options.iter().copied().filter(|k| count(k) == best).collect();
        leaders[self.rng.random_range(0..leaders.len())]
    }

    /// Advance one tick. Returns the minigame events from this tick.
    pub fn step(&mut self) -> Vec<Value> {
        self.settle_pin();
        self.tick += 1;
        let mut events = Vec::new();
        self.pick_host();

        if self.phase == Phase::Lobby {
            let cutoff = self.tick.saturating_sub(LOBBY_DROP_TICKS);
            let before = self.members.len();
            self.members
                .retain(|m| m.is_bot || m.away_since.is_none_or(|t| t > cutoff));
            if self.members.len() != before {
                self.pick_host();
                // Bots stay only while a person is around to play with them.
                if !self.members.iter().any(|m| !m.is_bot) {
                    self.members.clear();
                }
                self.rebuild_preview();
                self.dirty = true;
            }
        }

        if self.board_paused(){
            let eligible:Vec<_>=self.members.iter().filter(|m|m.connected).map(|m|m.seat).collect();
            if let Some(board)=self.board.as_mut(){let old=board.candy_van_view().map(|v|v.phase);let changed=board.candy_visit_tick(TICK_DT,&eligible);if self.tick%3==0||!board.candy_paused()||old!=board.candy_van_view().map(|v|v.phase){self.dirty=true;}let _=changed;}
            return events;
        }
        match self.phase.clone() {
            Phase::Lobby => {}
            Phase::MapFinale => self.step_map_finale(),
            Phase::CityHeist => self.step_city(),
            Phase::Board => {
                // The vacuum runs every tick; the room is sent a few times a
                // second while it does, so the pull shows.
                if let Some(board) = self.board.as_mut() {
                    board.begin_crawler_tick();
                    if board.pedestrians_tick(TICK_DT) && self.tick%3==0 {self.dirty=true;}
                    let eligible:Vec<_>=self.members.iter().filter(|member|member.connected).map(|member|member.seat).collect();
                    let bots:Vec<_>=self.members.iter().filter(|member|member.connected && member.is_bot).map(|member|member.seat).collect();
                    board.crawler_control_presence(&eligible,&bots);
                    if board.traffic_tick(TICK_DT) || (board.traffic_view().is_some() && self.tick%6==0) {self.dirty=true;}
                    if board.drive_tick(TICK_DT,&eligible) || (!board.driving_view().is_empty() && self.tick%3==0){self.dirty=true;}
                    let raiding=board.has_raids();
                    let raided=board.raids_tick(TICK_DT,&eligible);
                    if self.tick%3==0 {board.bot_raids_tick(&bots,&eligible);}
                    if raided || (raiding && self.tick%3==0) {self.dirty=true;}
                    let positioning=matches!(board.step(),TurnStep::Position {..});
                    let positioned=board.position_tick(TICK_DT);
                    if positioned || (positioning && self.tick%3==0) {self.dirty=true;}
                    let walking=matches!(board.step(),TurnStep::Walking);
                    let walked=board.walk_tick(TICK_DT);
                    if walked || (walking && self.tick%3==0) {self.dirty=true;}
                    if board.crawler_tick(TICK_DT) || self.tick%6==0 {self.dirty=true;}
                    let changed = board.vacuum_tick(TICK_DT);
                    if changed || (matches!(board.step(), TurnStep::Vacuum { .. }) && self.tick % 6 == 0) {
                        self.dirty = true;
                    }
                    // A practice bot being drained braces, the better it plays the sooner.
                    if self.tick % 10 == 0 && matches!(board.step(), TurnStep::Vacuum { .. }) {
                        let drained = board.view().vacuum.map(|v| v.siphoning).unwrap_or_default();
                        for member in self.members.iter().filter(|m| m.is_bot && drained.contains(&m.seat)) {
                            if self.rng.random_bool(f64::from(self.bot_skill.clamp(0.1, 0.9))) {
                                let _ = board.brace(member.seat, true);
                            }
                        }
                    }
                }
                self.step_board_bots();
            }
            Phase::Vote { .. } => self.step_vote(),
            Phase::Table => self.step_table(),
            Phase::GameOver { .. } => {
                self.phase_ticks = self.phase_ticks.saturating_sub(1);
                if self.phase_ticks == 0 {
                    self.board = None;self.city=None;
                    self.table = None;
                    self.table_order.clear();
                    for member in self.members.iter_mut() {
                        member.in_round = false;
                    }
                    self.phase = Phase::Lobby;
                    self.rebuild_preview();
                    self.dirty = true;
                } else if self.phase_ticks % TICK_HZ == 0 {
                    if let Phase::GameOver { standings, .. } = self.phase.clone() {
                        self.phase = Phase::GameOver {
                            seconds: self.phase_ticks as f32 / TICK_HZ as f32,
                            standings,
                        };
                        self.dirty = true;
                    }
                }
            }
            Phase::Practice { .. } => {
                self.phase_ticks = self.phase_ticks.saturating_sub(1);
                let inputs = self.inputs();
                let mut over = false;
                if let Some(game) = self.game.as_mut() {
                    game.step(&inputs, TICK_DT, &mut events);
                    over = game.placements().is_some();
                }
                // Finished in practice: it starts over, still not counting.
                if over {
                    self.rebuild_game();
                    self.dirty = true;
                }
                let everyone_ready = self
                    .members
                    .iter()
                    .filter(|m| m.in_round && !m.is_bot && m.connected && !self.city.as_ref().is_some_and(|city|city.automated(m.seat)))
                    .all(|m| m.ready);
                if self.phase_ticks == 0 || everyone_ready {
                    // A fresh start for the bout that counts.
                    self.rebuild_game();
                    self.phase_ticks = COUNTDOWN_TICKS;
                    self.phase = Phase::Countdown {
                        seconds: COUNTDOWN_TICKS as f32 / TICK_HZ as f32,
                    };
                    self.dirty = true;
                } else if self.phase_ticks % TICK_HZ == 0 {
                    self.phase = Phase::Practice {
                        seconds: self.phase_ticks as f32 / TICK_HZ as f32,
                    };
                    self.dirty = true;
                }
            }
            Phase::Countdown { .. } => {
                self.phase_ticks = self.phase_ticks.saturating_sub(1);
                if self.phase_ticks == 0 {
                    self.leads.extend(self.game.as_ref().and_then(|g| g.lead()));
                    self.phase = Phase::Playing;
                    self.dirty = true;
                } else if self.phase_ticks % TICK_HZ == 0 {
                    self.phase = Phase::Countdown {
                        seconds: self.phase_ticks as f32 / TICK_HZ as f32,
                    };
                    self.dirty = true;
                }
            }
            Phase::Playing => {
                let crownfall = self.crownfall();
                if let Some(game) = self.game.as_mut() {
                    let mut inputs: Vec<(u8, Input)> = Vec::new();
                    for member in self.members.iter_mut().filter(|m| m.in_round) {
                        let input = if member.is_bot || self.city.as_ref().is_some_and(|city|city.automated(member.seat)) {
                            game.bot_input(member.seat, TICK_DT)
                        } else if member.connected {
                            human_bout_input(member, self.tick)
                        } else if crownfall {
                            game.absent_input(member.seat, TICK_DT)
                        } else {
                            Input::default()
                        };
                        member.fire = false;
                        inputs.push((member.seat, input));
                    }
                    game.step(&inputs, TICK_DT, &mut events);
                    if crownfall {
                        // A seat held for someone away in the open room went back to a bot.
                        for event in events.iter().filter(|event| event["kind"] == "crownfall_player_left"
                            && event["why"] == "away") {
                            for member in self.members.iter_mut()
                                .filter(|m| event["seat"].as_u64() == Some(u64::from(m.seat))) {
                                member.in_round = false;
                                self.crownfall_joined.retain(|user| *user != member.user_id);
                                self.dirty = true;
                            }
                        }
                    }
                    let placements = game.placements();
                    if let Some(placements) = placements.map(|placements| self.share_places(placements)) {
                        if let Some(winners) = placements.first() {
                            for member in self.members.iter_mut() {
                                if winners.contains(&member.seat) {
                                    member.wins += 1;
                                }
                            }
                        }
                        if let Some(round) = self.bout_round() {
                            self.bouts += 1;
                            let place = |seat: u8| placements.iter().position(|tier| tier.contains(&seat)).map_or(0, |i| i + 1);
                            self.last_bout = Some(PlayedBout {
                                number: self.bouts,
                                key: self.minigame,
                                round,
                                players: self
                                    .members
                                    .iter()
                                    .filter(|m| m.in_round && !m.is_bot)
                                    .map(|m| (m.user_id.clone(), place(m.seat)))
                                    .collect(),
                            });
                            self.rated.clear();
        self.noted.clear();
                        }
                        let ticks = if self.board.is_none() && !self.crownfall() {
                            STANDALONE_RESULTS_TICKS
                        } else {
                            RESULTS_TICKS
                        };
                        self.phase_ticks = ticks;
                        self.phase = Phase::Results {
                            seconds: ticks as f32 / TICK_HZ as f32,
                            placements,
                        };
                        self.dirty = true;
                    }
                }
            }
            Phase::Results { placements, .. } => {
                self.phase_ticks = self.phase_ticks.saturating_sub(1);
                if self.phase_ticks == 0 {
                    if self.city_mode && self.city.is_some() {
                        let city=self.city.as_mut().unwrap();
                        if city.round>=city.config.jobs {
                            let standings=city.standings();self.phase_ticks=GAME_OVER_TICKS;
                            self.phase=Phase::GameOver{seconds:GAME_OVER_TICKS as f32/TICK_HZ as f32,standings};
                        }else{city.next_job(&placements);if let Some(board)=self.board.as_mut(){board.round=city.round as u32;}self.game=None;self.phase=Phase::CityHeist;}
                        self.dirty=true;return events;
                    }
                    if self.finale_preview {
                        self.finale_preview=false;
                        if let Some(board)=self.board.as_mut() {board.end_finale_preview();}
                        self.phase=Phase::Board;self.dirty=true;
                        return events;
                    }
                    if self.opening_minigame {
                        self.opening_minigame=false;
                        if let Some(board)=self.board.as_mut(){board.finish_opening(&placements);}
                        self.phase=Phase::Board;self.bot_think=BOT_THINK_TICKS;self.dirty=true;
                        return events;
                    }
                    // In a party the minigame pays coins and the board carries on.
                    if let Some(board) = self.board.as_mut() {
                        if board.finish_round(&placements) {
                            self.phase = Phase::Board;
                            self.bot_think = BOT_THINK_TICKS;
                        } else {
                            let standings = board.placements();
                            // Partners finish together, at the better one's place.
                            let standings = self.share_places(standings);
                            self.phase_ticks = FINALE_TICKS;
                            self.phase = Phase::GameOver {
                                seconds: FINALE_TICKS as f32 / TICK_HZ as f32,
                                standings,
                            };
                        }
                        self.dirty = true;
                        return events;
                    }
                    for member in self.members.iter_mut() {
                        member.in_round = false;
                        member.watching = false;
                    }
                    self.crownfall_joined.clear();
                    self.phase = Phase::Lobby;
                    self.rebuild_preview();
                    self.dirty = true;
                } else if self.phase_ticks % TICK_HZ == 0 {
                    self.phase = Phase::Results {
                        seconds: self.phase_ticks as f32 / TICK_HZ as f32,
                        placements,
                    };
                    self.dirty = true;
                }
            }
        }
        events
    }

    #[cfg(test)]
    pub(crate) fn finish_candy_offer_for_test(&mut self){let mut ticks=0;while self.board_paused()&&ticks<TICK_HZ*21{self.step();ticks+=1;}assert!(!self.board_paused(),"test setup must finish opt-in interruption");}

    #[cfg(test)]
    pub(crate) fn finish_opening_for_test(&mut self) {
        if !self.opening_minigame{return;}
        self.phase=Phase::Results{seconds:0.,placements:self.members.iter().map(|m|vec![m.seat]).collect()};
        self.phase_ticks=1;self.step();self.finish_candy_offer_for_test();
    }

    #[cfg(test)]
    pub fn max_seats_for_test(&self) -> usize {
        self.seat_cap()
    }

    #[cfg(test)]
    pub fn table_order_for_test(&self) -> &[u8] {
        &self.table_order
    }

    pub fn has_people(&self) -> bool {
        self.members.iter().any(|m| !m.is_bot && m.connected)
    }
}

impl Room {
    /// Offline native practice starts directly at the host's board turn.
    /// Normal online parties still earn order/coins in the opening minigame.
    pub fn start_native_board_practice(&mut self, user:&str) -> Result<(),RoomError> {
        if self.hosted { return Err(RoomError::Hosted); }
        if !self.is_host(user) { return Err(RoomError::NotHost); }
        if self.phase != Phase::Lobby { return Err(RoomError::WrongPhase); }
        self.enable_native_mode();
        self.start_party(user)?;
        let mut seats:Vec<_>=self.members.iter().map(|m| m.seat).collect();
        let host=self.seat_of(user);
        seats.sort_by_key(|seat|(Some(*seat)!=host,*seat));
        let placements:Vec<_>=seats.into_iter().map(|seat|vec![seat]).collect();
        if let Some(board)=self.board.as_mut() { board.finish_opening(&placements); }
        self.opening_minigame=false;self.game=None;self.phase=Phase::Board;
        self.bot_think=BOT_THINK_TICKS;self.dirty=true;Ok(())
    }

    /// Once a native player joins, every future ballot stays within the
    /// shared, actually rendered game set. Browser-only rooms keep all games.
    pub fn enable_native_mode(&mut self) {
        self.native_mode = true;
        if self.phase == Phase::Lobby {
            if !NATIVE_BOUTS.contains(&self.minigame) { self.minigame="bumper"; }
            self.rebuild_preview();
        }
        self.dirty=true;
    }
    pub fn native_compatible(&self) -> bool {
        self.phase==Phase::Lobby
            || !matches!(self.phase,Phase::Practice{..}|Phase::Countdown{..}|Phase::Playing)
            || NATIVE_BOUTS.contains(&self.minigame)
    }
    pub fn choose_city(&mut self,user:&str,police:u8,jobs:u8,host_police:bool)->Result<(),RoomError>{
        if self.hosted { return Err(RoomError::Hosted); }
        self.refuse_when_pinned()?;
        if !self.is_host(user){return Err(RoomError::NotHost);}if self.phase!=Phase::Lobby{return Err(RoomError::WrongPhase);}
        if police>2||![1,3,5,7].contains(&jobs){return Err(RoomError::InvalidRounds);}
        self.city_mode=true;self.party_mode=false;self.pairs_on=false;self.city=None;self.board=None;self.map=Map::Frozen;self.minigame=BOUTS[0].key;
        self.city_config=crate::city_heist::CityConfig{police,jobs,host_police,..self.city_config.clone()};self.rebuild_preview();self.dirty=true;Ok(())
    }
    /// The host switches one optional city rule; choosing the city again keeps them.
    pub fn city_rule(&mut self,user:&str,rule:crate::city_heist::Rule,on:bool)->Result<(),RoomError>{
        if !self.is_host(user){return Err(RoomError::NotHost);}if self.phase!=Phase::Lobby{return Err(RoomError::WrongPhase);}
        self.city_config.set_rule(rule,on);self.dirty=true;Ok(())
    }
    /// The server tells the room whose apps hold a voice companion socket.
    pub fn set_voice_linked(&mut self, mut users: Vec<String>) {
        users.sort();
        users.dedup();
        if users != self.voice_linked {
            self.voice_linked = users;
            self.dirty = true;
        }
    }
    /// A seated player's app reports whether they are talking.
    pub fn voice_speaking(&mut self, user: &str, speaking: bool) {
        if self.phase != Phase::CityHeist {
            return;
        }
        let Some(seat) = self.seat_of(user) else { return };
        if let Some(city) = self.city.as_mut() {
            city.set_speaking(seat, speaking);
        }
    }
    /// This user's proximity mix by seat, or None when voice should be left
    /// alone: not in a night, the rule off, or the user not playing. Only
    /// people seated in this room can appear, and bots have no voice.
    pub fn voice_mix_for(&self, user: &str) -> Option<Vec<(String, crate::city_heist::voice::VoiceGain)>> {
        if self.phase != Phase::CityHeist {
            return None;
        }
        let me = self.members.iter().find(|m| m.user_id == user && !m.is_bot && m.in_round)?;
        let mix = self.city.as_ref()?.voice_mix(me.seat)?;
        Some(
            mix.into_iter()
                .filter_map(|gain| {
                    let member = self.members.iter().find(|m| m.seat == gain.seat && !m.is_bot)?;
                    Some((member.user_id.clone(), gain))
                })
                .collect(),
        )
    }
    pub fn city_deal(&mut self,user:&str)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Ok(());}let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){if city.deal(seat){self.dirty=true;}}Ok(())
    }
    pub fn city_watch(&mut self,user:&str,target:u8)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Ok(());}let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){if city.watch(seat,target){self.dirty=true;}}Ok(())
    }
    pub fn start_city(&mut self,user:&str,watch:bool)->Result<(),RoomError>{
        if self.hosted { return Err(RoomError::Hosted); }
        self.refuse_when_pinned()?;
        if !self.is_host(user){return Err(RoomError::NotHost);}if self.phase!=Phase::Lobby||!self.city_mode{return Err(RoomError::WrongPhase);}
        if watch&&self.members.iter().filter(|m|!m.is_bot).count()>1{return Err(RoomError::WrongPhase);}
        if self.members.len()==1{for _ in 0..3{self.add_bot(user)?;}}
        let players=self.members.len();
        let police=match self.city_config.police{0=>crate::city_heist::formats::police_for(players),n=>n};
        if !crate::city_heist::formats::allowed(police,players){return Err(RoomError::NotEnoughPlayers);}
        let mut config=self.city_config.clone();config.police=police;
        config.rude_words=self.mature;if config.quick{config.jobs=1;}
        config.skill.get_or_insert(self.bot_skill);
        let map_seed:u64=config.map_seed.unwrap_or_else(||self.rng.random());
        config.map_size=if config.classic_map{
            crate::city_map::MapSize::Classic
        }else if config.large_map||players>=5||config.getaway{
            crate::city_map::MapSize::Large
        }else{
            crate::city_map::MapSize::Standard
        };
        config.map_seed=Some(map_seed);
        let host=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        let mut seats:Vec<_>=self.members.iter().map(|m|(m.seat,m.is_bot)).collect();
        seats.sort_by_key(|(seat,_)|if *seat==host{if self.city_config.host_police{0}else{2}}else{1});
        for member in &mut self.members{member.in_round=true;member.stick=Stick::default();member.fire=false;member.input_tick=0;}
        self.parties+=1;self.party_id=format!("{}:city:{}:{}",self.match_id,self.parties,self.rng.random::<u64>());self.bouts=0;self.last_bout=None;
        let all:Vec<_>=seats.iter().map(|s|s.0).collect();let mut board=Board::for_room(Map::Frozen,&all,999,self.rng.random());board.use_manual_events();
        self.board=Some(board);self.game=None;self.table=None;self.sandbox=false;
        self.city=Some(crate::city_heist::CityGame::seeded(&seats,config,watch,self.rng.random()));self.phase=Phase::CityHeist;self.dirty=true;Ok(())
    }
    pub fn city_action(&mut self,user:&str,held:bool,suction:bool)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Ok(());}let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){city.control(seat,held,suction);}Ok(())
    }
    pub fn city_trace(&mut self,user:&str,x:f32,y:f32)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Ok(());}let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){city.trace(seat,x,y);}Ok(())
    }
    pub fn city_struggle(&mut self,user:&str)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Ok(());}let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){if city.struggle(seat){self.dirty=true;}}Ok(())
    }
    pub fn city_item(&mut self,user:&str,act:crate::city_heist::ItemAct,yaw:f32)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Ok(());}let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){if city.use_item(seat,act,yaw){self.dirty=true;}}Ok(())
    }
    pub fn city_dodge(&mut self,user:&str,yaw:f32)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Ok(());}let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){if city.dodge(seat,yaw){self.dirty=true;}}Ok(())
    }
    pub fn city_takedown(&mut self,user:&str,yaw:f32)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Ok(());}let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){if city.takedown(seat,yaw){self.dirty=true;}}Ok(())
    }
    pub fn city_callout(&mut self,user:&str,yaw:f32)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Ok(());}let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){if city.callout(seat,yaw){self.dirty=true;}}Ok(())
    }
    pub fn city_clarity(&mut self,user:&str,held:bool)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Ok(());}let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){if city.clarity(seat,held){self.dirty=true;}}Ok(())
    }
    pub fn city_check(&mut self,user:&str,input:crate::city_heist::CheckInput)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Ok(());}let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){if city.check_input(seat,input){self.dirty=true;}}Ok(())
    }
    pub fn city_slip(&mut self,user:&str,input:crate::city_slip::SlipInput)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Ok(());}let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){if city.slip_input(seat,input){self.dirty=true;}}Ok(())
    }
    pub fn city_tool(&mut self,user:&str,tool:crate::city_heist::Tool)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Ok(());}let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){city.use_tool(seat,tool);}self.dirty=true;Ok(())
    }
    pub fn city_automate(&mut self,user:&str,on:bool)->Result<(),RoomError>{
        let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){city.automate(seat,on);}self.dirty=true;Ok(())
    }
    pub fn city_ready(&mut self,user:&str)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Err(RoomError::WrongPhase);}
        let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){city.ready(seat);}self.dirty=true;Ok(())
    }
    /// Puts a stuck patrol car back on a clear lane.
    pub fn city_reset_car(&mut self,user:&str)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Err(RoomError::WrongPhase);}
        let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let (Some(city),Some(board))=(self.city.as_mut(),self.board.as_mut()){if city.reset_car(seat,board){self.dirty=true;}}
        Ok(())
    }
    pub fn city_vehicle(&mut self,user:&str)->Result<(),RoomError>{
        if self.phase!=Phase::CityHeist{return Err(RoomError::WrongPhase);}
        let seat=self.seat_of(user).ok_or(RoomError::WrongPhase)?;
        if let Some(city)=self.city.as_mut(){city.toggle_car(seat);}self.dirty=true;Ok(())
    }
    fn step_city(&mut self){
        let movement:Vec<_>=self.members.iter().filter(|m|m.connected&&self.tick.saturating_sub(m.input_tick)<=15).map(|m|(m.seat,m.stick,m.yaw)).collect();
        let crouches:Vec<_>=self.members.iter().filter(|m|m.connected&&!m.is_bot).map(|m|(m.seat,self.tick.saturating_sub(m.input_tick)<=15 && m.crouch)).collect();
        let eligible:Vec<_>=self.members.iter().filter(|m|m.connected).map(|m|m.seat).collect();
        let mut end_session=None;
        let mut start_intermission=false;
        if let (Some(city),Some(board))=(self.city.as_mut(),self.board.as_mut()){
            for (seat,sneaking) in crouches {city.set_crouch(seat,sneaking);}
            if city.resolved.is_none() && city.life.is_none(){let world=TICK_DT;board.traffic_tick_city(world,&city.patrol_traffic_obstacles(),&city.patrol_sirens());board.pedestrians_tick(world);}
            city.tick_streets(TICK_DT,&movement,&eligible,board);
            if city.resolved_for>=4.{
                if city.round>=city.config.jobs{
                    end_session=Some(city.standings());
                }else{
                    start_intermission=true;
                }
            }
        }
        if let Some(standings)=end_session{
            self.phase_ticks=GAME_OVER_TICKS;
            self.phase=Phase::GameOver{seconds:GAME_OVER_TICKS as f32/TICK_HZ as f32,standings};
            self.dirty=true;
        }else if start_intermission{
            self.open_vote();
        }
        if self.tick%3==0{self.dirty=true;}
    }
}
