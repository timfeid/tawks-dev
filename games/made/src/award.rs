//! Turns a finished round into the report Tawks pays from.
use made_protocol::RosterSeat;
use made_protocol::protocol::EndReason;
use serde_json::{Value, json};

pub const GAME: &str = "made";

/// Only a round that played out pays; a crash pays nobody.
pub fn pays(reason: &EndReason) -> bool {
    !matches!(reason, EndReason::Crashed)
}

/// People by place, ties sharing one. Bot seats keep their places, so a
/// person behind one is not moved up, but they are not reported. People
/// seated but left out of the placements played without a place.
pub fn players(roster: &[RosterSeat], placements: &[Vec<u8>]) -> Vec<Value> {
    let person = |seat: u8| {
        roster
            .iter()
            .find(|s| s.seat == seat && !s.bot)
            .and_then(|s| s.user_id.clone())
    };
    let mut out: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut place = 1usize;
    for group in placements {
        for seat in group {
            if let Some(user) = person(*seat).filter(|u| !seen.contains(u)) {
                out.push(json!({ "user_id": user, "place": place }));
                seen.push(user);
            }
        }
        place += group.len().max(1);
    }
    for seat in roster {
        if let Some(user) = person(seat.seat).filter(|u| !seen.contains(u)) {
            out.push(json!({ "user_id": user }));
            seen.push(user);
        }
    }
    out
}

/// Whether a seat no person holds is among the first finishers alone.
pub fn bot_won(roster: &[RosterSeat], placements: &[Vec<u8>]) -> bool {
    placements.first().is_some_and(|first| {
        !first.is_empty()
            && first.iter().all(|seat| {
                roster
                    .iter()
                    .find(|s| s.seat == *seat)
                    .is_none_or(|s| s.bot || s.user_id.is_none())
            })
    })
}

/// The round report predictions settle from: the people with a place, and
/// whether a bot finished ahead of all of them.
pub fn round_report(
    lobby_id: &str,
    activity_id: &str,
    roster: &[RosterSeat],
    placements: &[Vec<u8>],
) -> Value {
    let places: Vec<Value> = players(roster, placements)
        .into_iter()
        .filter(|p| p.get("place").is_some())
        .collect();
    json!({
        "lobby_id": lobby_id,
        "activity_id": activity_id,
        "event": "finished",
        "places": places,
        "bot_won": bot_won(roster, placements),
    })
}

/// `room_opened_ms` tells apart rooms the relay opened for the same lobby at
/// different times, since each one counts its rounds from one.
pub fn reference_id(lobby_id: &str, room_opened_ms: u64, round: u32) -> String {
    format!("{GAME}:{lobby_id}:{room_opened_ms}:{round}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seat(seat: u8, user: Option<&str>) -> RosterSeat {
        RosterSeat {
            seat,
            name: format!("Seat {seat}"),
            bot: user.is_none(),
            skill: None,
            user_id: user.map(str::to_string),
            avatar_url: None,
            costume: None,
            connected: true,
        }
    }

    #[test]
    fn places_follow_seats_and_bots_keep_theirs() {
        let roster = [seat(1, Some("ann")), seat(2, None), seat(3, Some("bob")), seat(4, Some("cy"))];
        let out = players(&roster, &[vec![2], vec![1, 3]]);
        assert_eq!(
            out,
            vec![
                json!({ "user_id": "ann", "place": 2 }),
                json!({ "user_id": "bob", "place": 2 }),
                json!({ "user_id": "cy" }),
            ]
        );
    }

    #[test]
    fn a_round_a_bot_wins_names_no_person_the_winner() {
        let roster = [seat(1, Some("ann")), seat(2, None), seat(3, Some("bob"))];
        let report = round_report("l1", "act_1", &roster, &[vec![2], vec![3], vec![1]]);
        assert_eq!(report["bot_won"], json!(true));
        assert_eq!(
            report["places"],
            json!([{ "user_id": "bob", "place": 2 }, { "user_id": "ann", "place": 3 }])
        );
        let tied = round_report("l1", "act_1", &roster, &[vec![1, 2], vec![3]]);
        assert_eq!(tied["bot_won"], json!(false), "a person level with the bot shares the win");
        let won = round_report("l1", "act_1", &roster, &[vec![3], vec![2], vec![1]]);
        assert_eq!(won["bot_won"], json!(false));
        assert_eq!(won["places"][0], json!({ "user_id": "bob", "place": 1 }));
    }

    #[test]
    fn crashed_rounds_do_not_pay() {
        assert!(pays(&EndReason::Finished));
        assert!(pays(&EndReason::Timeout));
        assert!(!pays(&EndReason::Crashed));
    }

    #[test]
    fn rounds_and_reopened_rooms_get_new_references() {
        assert_ne!(reference_id("l1", 5, 1), reference_id("l1", 5, 2));
        assert_ne!(reference_id("l1", 5, 1), reference_id("l1", 6, 1));
    }
}
