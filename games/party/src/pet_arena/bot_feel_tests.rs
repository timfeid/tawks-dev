//! How a bot's play reads to the person facing it: how soon it answers a
//! change of direction, how sharply it turns and how exactly it holds a gap.
use super::*;

const TICK: f32 = 1.0 / 60.0;

fn roll(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9E3779B97F4A7C15);
    let mut value = *state;
    value = (value ^ value >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
    value = (value ^ value >> 27).wrapping_mul(0x94D049BB133111EB);
    ((value ^ value >> 31) >> 40) as f32 / (1u64 << 24) as f32
}
fn turned(a: (f32, f32), b: (f32, f32)) -> f32 {
    use std::f32::consts::{PI, TAU};
    ((b.0.atan2(b.1) - a.0.atan2(a.1) + PI).rem_euclid(TAU) - PI).abs().to_degrees()
}

/// What one bot did over a stretch of play.
#[derive(Default)]
pub(super) struct Feel {
    /// Seconds from a scripted turn to the bot's answer.
    pub reactions: Vec<f32>,
    pub unanswered: u32,
    /// Degrees the bot's walk turned from one tick to the next.
    pub turns: Vec<f32>,
    /// Reversals of more than 120 degrees inside 50 ms.
    pub snaps: u32,
    /// Starts and stops less than 150 ms after the last one.
    pub stutters: u32,
    pub moving_seconds: f32,
    /// The gap to the champion it is fighting, while it stands its ground.
    pub gaps: Vec<f32>,
}
impl Feel {
    fn share(sorted: &[f32], share: f32) -> f32 {
        if sorted.is_empty() { return f32::NAN; }
        sorted[((sorted.len() - 1) as f32 * share).round() as usize]
    }
    pub fn line(&mut self, name: &str) -> String {
        self.reactions.sort_by(f32::total_cmp);
        self.turns.sort_by(f32::total_cmp);
        let minutes = (self.moving_seconds / 60.0).max(0.01);
        let quick = self.reactions.iter().filter(|seconds| **seconds < 0.1).count();
        let mean = self.gaps.iter().sum::<f32>() / self.gaps.len().max(1) as f32;
        let spread = (self.gaps.iter().map(|gap| (gap - mean).powi(2)).sum::<f32>()
            / self.gaps.len().max(1) as f32).sqrt();
        format!("{name}: answers {} (none to {}), under 0.1 s {}, fastest {:.2} median {:.2} \
            slowest tenth {:.2} | turn a tick: median {:.1} 99th {:.1} most {:.0} degrees | \
            snaps {:.1} and stutters {:.1} a minute walking | gap held {:.2} +- {:.2}",
            self.reactions.len(), self.unanswered, quick, Self::share(&self.reactions, 0.0),
            Self::share(&self.reactions, 0.5), Self::share(&self.reactions, 0.9),
            Self::share(&self.turns, 0.5), Self::share(&self.turns, 0.99),
            Self::share(&self.turns, 1.0), self.snaps as f32 / minutes,
            self.stutters as f32 / minutes, mean, spread)
    }
}

/// Follows one bot's walk tick by tick.
#[derive(Default)]
pub(super) struct Walk {
    last: Option<(f32, f32)>,
    recent: Vec<(f32, (f32, f32))>,
    toggled_at: f32,
    was_moving: bool,
}
impl Walk {
    pub fn tick(&mut self, feel: &mut Feel, now: f32, stick: Stick, walking: bool) {
        let step = (stick.x, stick.z);
        let moving = walking && step.0.hypot(step.1) > 0.1;
        if moving != self.was_moving {
            if now - self.toggled_at < 0.15 { feel.stutters += 1; }
            self.toggled_at = now;
            self.was_moving = moving;
        }
        if !moving {
            self.last = None;
            self.recent.clear();
            return;
        }
        feel.moving_seconds += TICK;
        if let Some(last) = self.last { feel.turns.push(turned(last, step)); }
        self.recent.retain(|(at, _)| now - at <= 0.05);
        if self.recent.iter().any(|(_, old)| turned(*old, step) > 120.0) {
            feel.snaps += 1;
            self.recent.clear();
        }
        self.recent.push((now, step));
        self.last = Some(step);
    }
}

/// A scripted person on a melee champion walks at a ranged bot, hitting it,
/// then turns and walks off, again and again. The bot's answers are timed
/// from each turn.
pub(super) fn chase_and_turn(skill: f32, seed: u64) -> Feel {
    let z = lane_path_z(1, 0.0);
    let mut game = PetArena::new_duel(DuelSetup { champions: [3, 5], level: 6,
        items: [&[], &[]], gap: 8.0, ultimates: true, at: (-4.0, z) }, seed);
    game.players[1].skill = skill;
    let mut feel = Feel::default();
    let mut walk = Walk::default();
    let mut state = seed ^ 0x5EED;
    let mut events = Vec::new();
    let mut chasing = true;
    let mut until = game.time + 2.5 + 2.0 * roll(&mut state);
    // The turn the bot has not answered yet, and how it was walking then.
    let mut open: Option<(f32, (f32, f32), bool)> = None;
    let mut last_stick = Stick::default();
    let started = game.time;
    while game.time < started + 60.0 {
        for p in game.players.iter_mut() {
            p.hp = p.hp.max(p.stats().health * 0.6);
            p.mana = p.stats().mana;
            p.respawn = 0.0;
        }
        let (me, bot) = (&game.players[0], &game.players[1]);
        let (dx, dz) = (bot.runner.x - me.runner.x, bot.runner.z - me.runner.z);
        let gap = dx.hypot(dz).max(0.01);
        if game.time >= until {
            chasing = !chasing;
            until = game.time + if chasing { 2.5 + 2.0 * roll(&mut state) }
                else { 1.5 + 1.5 * roll(&mut state) };
            if open.take().is_some() { feel.unanswered += 1; }
            open = Some((game.time, (last_stick.x, last_stick.z),
                last_stick.x.hypot(last_stick.z) > 0.1));
        }
        let person = if chasing {
            Input { stick: if gap > 2.2 { Stick { x: dx / gap, z: dz / gap } } else { Stick::default() },
                yaw: dx.atan2(dz), arena_target: Some(ArenaTarget::Champion { seat: 1 }),
                ..Input::default() }
        } else {
            Input { stick: Stick { x: -1.0, z: 0.0 }, yaw: -std::f32::consts::FRAC_PI_2,
                ..Input::default() }
        };
        let input = game.bot_input(1, TICK);
        let now = game.time;
        let moving = input.stick.x.hypot(input.stick.z) > 0.1;
        if let Some((at, stick, was_moving)) = open {
            let answered = moving != was_moving
                || moving && turned(stick, (input.stick.x, input.stick.z)) > 60.0;
            if answered {
                feel.reactions.push(now - at);
                open = None;
            }
        }
        walk.tick(&mut feel, now, input.stick, !game.players[1].effects.cannot_move());
        if chasing && !moving && gap < 9.0 { feel.gaps.push(gap); }
        last_stick = input.stick;
        game.step(&[(0, person), (1, input)], TICK, &mut events);
        events.clear();
        // The lane is short: both are walked back to its middle together.
        let drift = (game.players[0].runner.x + game.players[1].runner.x) / 2.0;
        if drift.abs() > 14.0 {
            for p in game.players.iter_mut() { p.runner.x -= drift; }
        }
    }
    feel
}

/// A hurt bot backs away from a scripted person who walks at it and comes
/// back when the person leaves. Its answers are timed from the moment the
/// person crosses the distance at which it cares.
pub(super) fn hunted_and_left(skill: f32, seed: u64) -> Feel {
    const CARES: f32 = 9.0;
    let z = lane_path_z(1, 0.0);
    let mut game = PetArena::new_duel(DuelSetup { champions: [3, 5], level: 6,
        items: [&[], &[]], gap: 12.0, ultimates: true, at: (-6.0, z) }, seed);
    game.players[1].skill = skill;
    let mut feel = Feel::default();
    let mut walk = Walk::default();
    let mut state = seed ^ 0xB0A7;
    let mut events = Vec::new();
    let mut chasing = true;
    let mut until = game.time + 3.0 + 2.0 * roll(&mut state);
    let mut open: Option<(f32, (f32, f32), bool)> = None;
    let mut inside = false;
    let started = game.time;
    while game.time < started + 90.0 {
        game.players[0].hp = game.players[0].stats().health;
        game.players[1].hp = game.players[1].stats().health * 0.36;
        game.players[1].flasks = 0;
        let (me, bot) = (&game.players[0], &game.players[1]);
        let (dx, dz) = (bot.runner.x - me.runner.x, bot.runner.z - me.runner.z);
        let gap = dx.hypot(dz).max(0.01);
        if game.time >= until {
            chasing = !chasing;
            until = game.time + if chasing { 3.0 + 2.0 * roll(&mut state) }
                else { 2.5 + 2.0 * roll(&mut state) };
        }
        let person = if chasing {
            Input { stick: if gap > 4.0 { Stick { x: dx / gap, z: dz / gap } } else { Stick::default() },
                yaw: dx.atan2(dz), ..Input::default() }
        } else {
            Input { stick: Stick { x: -dx / gap, z: -dz / gap }, yaw: (-dx).atan2(-dz),
                ..Input::default() }
        };
        let input = game.bot_input(1, TICK);
        let now = game.time;
        let moving = input.stick.x.hypot(input.stick.z) > 0.1;
        if (gap < CARES) != inside {
            inside = gap < CARES;
            if open.take().is_some() { feel.unanswered += 1; }
            open = Some((now, (input.stick.x, input.stick.z), moving));
        } else if let Some((at, stick, was_moving)) = open {
            let answered = moving != was_moving
                || moving && turned(stick, (input.stick.x, input.stick.z)) > 90.0;
            if answered {
                feel.reactions.push(now - at);
                open = None;
            }
        }
        walk.tick(&mut feel, now, input.stick, !game.players[1].effects.cannot_move());
        game.step(&[(0, person), (1, input)], TICK, &mut events);
        events.clear();
        let drift = (game.players[0].runner.x + game.players[1].runner.x) / 2.0;
        if drift.abs() > 10.0 {
            for p in game.players.iter_mut() { p.runner.x -= drift; }
        }
    }
    feel
}

/// Every bot of a full match at one tier, for its first eight minutes.
pub(super) fn match_walks(skill: f32, seed: u64) -> Feel {
    let contestants = (0..8u8).map(|seat| Contestant::bot(seat, skill).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, seed);
    let mut feel = Feel::default();
    let mut walks = (0..8).map(|_| Walk::default()).collect::<Vec<_>>();
    let mut events = Vec::new();
    while game.time < DRAFT + 480.0 && game.placements().is_none() {
        let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, TICK)))
            .collect::<Vec<_>>();
        if game.time > DRAFT + MATCH_HOLD {
            for (index, (_, input)) in inputs.iter().enumerate() {
                let p = &game.players[index];
                let walking = p.in_play() && !p.effects.cannot_move() && p.recall <= 0.0;
                walks[index].tick(&mut feel, game.time, input.stick, walking);
            }
        }
        game.step(&inputs, TICK, &mut events);
        events.clear();
    }
    feel
}

#[test]
#[ignore]
fn naturalness_report() {
    for (name, skill) in [("easy", 0.35), ("steady", 0.7), ("sharp", 0.95)] {
        let mut feel = Feel::default();
        for seed in 0..16u64 {
            let one = chase_and_turn(skill, 40 + seed * 7919);
            feel.reactions.extend(one.reactions);
            feel.unanswered += one.unanswered;
            feel.turns.extend(one.turns);
            feel.snaps += one.snaps;
            feel.stutters += one.stutters;
            feel.moving_seconds += one.moving_seconds;
            feel.gaps.extend(one.gaps);
        }
        println!("chased, {}", feel.line(name));
        let mut feel = Feel::default();
        for seed in 0..16u64 {
            let one = hunted_and_left(skill, 40 + seed * 7919);
            feel.reactions.extend(one.reactions);
            feel.unanswered += one.unanswered;
            feel.turns.extend(one.turns);
            feel.snaps += one.snaps;
            feel.stutters += one.stutters;
            feel.moving_seconds += one.moving_seconds;
        }
        println!("hunted, {}", feel.line(name));
        let mut feel = Feel::default();
        for seed in 0..4u64 {
            let one = match_walks(skill, 100 + seed * 7919);
            feel.turns.extend(one.turns);
            feel.snaps += one.snaps;
            feel.stutters += one.stutters;
            feel.moving_seconds += one.moving_seconds;
        }
        println!("matches, {}", feel.line(name));
    }
}

fn staged(skill: f32, seed: u64) -> PetArena {
    let contestants = (0..8u8).map(|seat| Contestant::bot(seat, skill).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, seed);
    game.time = DRAFT + 400.0;
    game.rift.opens_at = game.time + 150.0;
    game.minion_wave = 10_000.0;
    for p in game.players.iter_mut() {
        p.runner = Runner::at(if p.team == 0 { -40.0 } else { 40.0 }, -30.0);
    }
    game
}
fn pair(game: &PetArena) -> (usize, usize) {
    let blue = game.players.iter().position(|p| p.team == 0 && p.position == Some(1)).unwrap();
    let red = game.players.iter().position(|p| p.team == 1 && p.position == Some(1)).unwrap();
    (blue, red)
}

#[test]
fn no_tier_snaps_round_or_answers_a_turn_at_once() {
    for (skill, row) in [(0.35, 0), (0.7, 1), (0.95, 2)] {
        let mut feel = Feel::default();
        for seed in [40, 7959, 15878] {
            let one = chase_and_turn(skill, seed);
            feel.reactions.extend(one.reactions);
            feel.turns.extend(one.turns);
            feel.snaps += one.snaps;
        }
        feel.reactions.sort_by(f32::total_cmp);
        let widest = feel.turns.iter().copied().fold(0.0, f32::max);
        assert_eq!(feel.snaps, 0, "skill {skill}");
        assert!(widest <= (BOT_TURN[row] * TICK).to_degrees() + 0.5,
            "skill {skill} turned {widest} degrees in a tick");
        let median = Feel::share(&feel.reactions, 0.5);
        assert!(median >= BOT_SIGHT_LAG[row].0 * 0.8, "skill {skill} answers in {median} s");
        let quick = feel.reactions.iter().filter(|seconds| **seconds < 0.1).count();
        assert!(quick * 3 < feel.reactions.len(), "skill {skill}: {quick} of {} answers at once",
            feel.reactions.len());
    }
}

#[test]
fn bots_in_a_match_do_not_shake_on_the_spot() {
    let contestants = (0..8u8).map(|seat| Contestant::bot(seat, [0.95, 0.7][usize::from(seat % 2)])
        .on_team(seat % 2)).collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 100);
    let mut feel = Feel::default();
    let mut walks = (0..8).map(|_| Walk::default()).collect::<Vec<_>>();
    let mut events = Vec::new();
    while game.time < DRAFT + 150.0 {
        let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, TICK)))
            .collect::<Vec<_>>();
        if game.time > DRAFT + MATCH_HOLD {
            for (index, (_, input)) in inputs.iter().enumerate() {
                let p = &game.players[index];
                let walking = p.in_play() && !p.effects.cannot_move() && p.recall <= 0.0;
                walks[index].tick(&mut feel, game.time, input.stick, walking);
            }
        }
        game.step(&inputs, TICK, &mut events);
        events.clear();
    }
    assert_eq!(feel.snaps, 0, "reversals inside 50 ms in {:.0} s of walking", feel.moving_seconds);
}

#[test]
fn a_bot_sees_an_enemy_where_it_stood_a_moment_ago() {
    for (skill, row) in [(0.35, 0), (0.7, 1), (0.95, 2)] {
        let mut game = staged(skill, 5);
        let (blue, red) = pair(&game);
        game.players[blue].runner = Runner::at(0.0, 31.0);
        let seat = game.players[blue].seat;
        // The enemy walks along x at 6 a second for two seconds.
        for tick in 0..120 {
            game.players[red].runner = Runner::at(6.0 + 0.1 * tick as f32, 31.0);
            let sight = game.bot_perceive(seat);
            game.bot_show_present(sight);
            game.time += TICK;
        }
        let truth = game.players[red].runner.x;
        let sight = game.bot_perceive(seat);
        let seen = game.players[red].runner.x;
        game.bot_show_present(sight);
        assert_eq!(game.players[red].runner.x, truth, "the enemy is put back");
        let behind = (truth - seen) / 6.0;
        let (low, high) = BOT_SIGHT_LAG[row];
        assert!(behind >= low * 0.9 && behind <= high * 2.3 * 2.0,
            "skill {skill} sees {behind} s behind");
    }
}

#[test]
fn a_sharp_bot_leads_a_walking_enemy_and_an_easy_one_aims_where_it_was() {
    let lead = |skill: f32| {
        let mut game = staged(skill, 5);
        let blue = game.players.iter().position(|p| p.team == 0).unwrap();
        let red = game.players.iter().position(|p| p.team == 1).unwrap();
        PetArena::set_champion(&mut game.players[blue], 0);
        game.players[blue].runner = Runner::at(0.0, 31.0);
        let seat = game.players[blue].seat;
        let mut ahead = 0.0;
        // Averaged over a few seconds of the enemy walking across the aim.
        for tick in 0..240 {
            game.players[red].runner = Runner::at(6.0, 25.0 + 0.1 * tick as f32);
            let sight = game.bot_perceive(seat);
            let ((_, z), _) = game.bot_aim_point(blue, 0, red);
            let seen = game.players[red].runner.z;
            game.bot_show_present(sight);
            if tick >= 120 { ahead += (z - seen) / 120.0; }
            game.time += TICK;
        }
        ahead
    };
    let (easy, steady, sharp) = (lead(0.35), lead(0.7), lead(0.95));
    assert!(easy < steady && steady < sharp, "{easy} {steady} {sharp}");
    assert!(sharp > 1.5, "a Sharp bot aims {sharp} ahead of an enemy walking at 6");
}

#[test]
fn a_sharp_bot_takes_a_fight_it_wins_and_leaves_one_it_loses() {
    let mut game = staged(0.95, 5);
    let (blue, red) = pair(&game);
    // The pairing this test was written on, whatever the seed drafts now.
    PetArena::set_champion(&mut game.players[blue], 0);
    PetArena::set_champion(&mut game.players[red], FLINTFINCH);
    game.players[blue].runner = Runner::at(-2.0, lane_path_z(1, -2.0));
    game.players[red].runner = Runner::at(2.5, lane_path_z(1, 2.5));
    assert_eq!(game.bot_engage(blue), None, "an even fight is not started");
    game.players[red].hp = game.players[red].stats().health * 0.45;
    assert_eq!(game.bot_engage(blue), Some(red), "an enemy at under half health is");
    assert!(!game.bot_outmatched(blue));
    // The same fight under the enemy's tower is left alone.
    let tower = game.towers.iter().find(|tower| tower.team == 1 && tower.lane == Some(1)
        && tower.tier == 0).map(|tower| (tower.x, tower.z)).unwrap();
    game.players[blue].mind.engage = None;
    game.players[red].runner = Runner::at(tower.0 - 2.0, tower.1);
    game.players[blue].runner = Runner::at(tower.0 - 6.0, tower.1);
    assert_eq!(game.bot_engage(blue), None);
    // Hurt, with a healthy enemy on it, it gives the fight up.
    game.players[red].runner = Runner::at(2.5, lane_path_z(1, 2.5));
    game.players[blue].runner = Runner::at(-2.0, lane_path_z(1, -2.0));
    game.players[red].hp = game.players[red].stats().health;
    game.players[blue].hp = game.players[blue].stats().health * 0.45;
    assert!(game.bot_outmatched(blue));
    // The other tiers do not start a fight on a reading.
    for skill in [0.35, 0.7] {
        let mut game = staged(skill, 5);
        let (blue, red) = pair(&game);
        game.players[blue].runner = Runner::at(-2.0, lane_path_z(1, -2.0));
        game.players[red].runner = Runner::at(2.5, lane_path_z(1, 2.5));
        game.players[red].hp = game.players[red].stats().health * 0.3;
        assert_eq!(game.bot_engage(blue), None, "skill {skill}");
    }
}

#[test]
fn rush_bots_push_a_tower_the_enemy_has_left_and_guard_their_own() {
    let contestants = (0..6u8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_short(&contestants, 9);
    game.time = DRAFT + 60.0;
    game.minion_wave = 10_000.0;
    for p in game.players.iter_mut() {
        p.runner = Runner::at(if p.team == 0 { -3.0 } else { 3.0 }, 0.0);
    }
    assert_eq!(game.bot_rush_push(0), None, "three stand against three");
    let outer = game.towers.iter().position(|tower| tower.team == 1 && tower.tier == 0).unwrap();
    let red = game.players.iter().position(|p| p.team == 1).unwrap();
    game.players[red].respawn = 6.0;
    assert_eq!(game.bot_rush_push(0), Some(outer), "one of theirs is down");
    assert_eq!(game.bot_rush_push(1), None);
    assert!(game.bot_rush_alarm(1) && !game.bot_rush_alarm(0));
    // Hurt champions do not make a push.
    for p in game.players.iter_mut().filter(|p| p.team == 0).take(2) {
        p.hp = p.stats().health * 0.2;
    }
    assert_eq!(game.bot_rush_push(0), None);
}

#[test]
fn a_bot_match_replays_the_same_from_its_seed() {
    let play = |seed: u64| {
        let contestants = (0..8u8).map(|seat| Contestant::bot(seat, [0.95, 0.7][usize::from(seat % 2)])
            .on_team(seat % 2)).collect::<Vec<_>>();
        let mut game = PetArena::new(1, &contestants, seed);
        let mut events = Vec::new();
        while game.time < DRAFT + 150.0 {
            let inputs = contestants.iter().map(|c| (c.seat, game.bot_input(c.seat, TICK)))
                .collect::<Vec<_>>();
            game.step(&inputs, TICK, &mut events);
            events.clear();
        }
        game.players.iter().map(|p| (p.runner.x.to_bits(), p.runner.z.to_bits(), p.hp.to_bits(),
            p.gold)).collect::<Vec<_>>()
    };
    assert_eq!(play(77), play(77));
    assert_ne!(play(77), play(78), "another seed plays another match");
}

#[test]
fn sharp_flintfinch_does_not_freeze_at_roost_range_without_ult() {
    let mut game = staged(0.95, 7);
    let blue = game.players.iter().position(|p| p.team == 0 && p.position == Some(1)).unwrap();
    for index in 0..8 {
        if index != blue { game.players[index].runner = Runner::at(40.0, -30.0); }
    }
    PetArena::set_champion(&mut game.players[blue], FLINTFINCH);
    game.players[blue].ranks = [1, 1, 1, 0];
    let tower_idx = game.towers.iter().position(|t| t.team == 1 && t.tier == 0 && t.lane == Some(1)).unwrap();
    let (tx, tz) = (game.towers[tower_idx].x, game.towers[tower_idx].z);
    let guard_hp = PetKind::Guard.stats().health;
    game.minions = vec![Minion {
        kind: PetKind::Guard, max_hp: guard_hp, id: 1, team: 0, lane: 1,
        x: tx - 3.0, z: tz, hp: guard_hp, attack: 0.0, held: 0.0,
        aggro: None, chase: None, surged: false, camp: None,
    }];
    game.players[blue].runner = Runner::at(tx - (TOWER_RANGE + 0.35), tz);
    let seat = game.players[blue].seat;
    let order = Input {
        stick: Stick { x: 1.0, z: 0.0 },
        arena_target: Some(ArenaTarget::Tower { index: tower_idx as u8 }),
        ..Default::default()
    };
    let no_ult = game.bot_kit(seat, order);
    assert!(no_ult.stick.x > 0.9, "without ult unlocked it does not freeze at roost site: {:?}", no_ult.stick);

    game.players[blue].ranks[3] = 1;
    game.players[blue].cooldown[3] = 8.0;
    let on_cd = game.bot_kit(seat, order);
    assert!(on_cd.stick.x > 0.9, "with ult on cooldown it does not freeze at roost site: {:?}", on_cd.stick);

    // Once perched, recall or tower flee un-perches Flintfinch cleanly.
    game.players[blue].cooldown[3] = 0.0;
    game.players[blue].kit.roost = 5.0;
    game.players[blue].kit.roost_age = ROOST_MINIMUM + 0.1;
    let recalling = game.bot_kit(seat, Input { pitch: 0.6, ..Default::default() });
    assert_eq!(recalling.press, Some(crate::bout::Press::Both), "un-perches to recall");

    game.players[blue].tower_flee_until = game.time + 1.0;
    let fleeing = game.bot_kit(seat, order);
    assert_eq!(fleeing.press, Some(crate::bout::Press::Both), "un-perches when fleeing tower");
}

#[test]
fn bot_steers_around_enemy_tower_instead_of_halting() {
    let mut game = staged(0.7, 11);
    let blue = game.players.iter().position(|p| p.team == 0 && p.position == Some(0)).unwrap();
    for index in 0..8 {
        if index != blue { game.players[index].runner = Runner::at(40.0, -30.0); }
    }
    let tower_idx = game.towers.iter().position(|t| t.team == 1 && t.tier == 0 && t.lane == Some(0)).unwrap();
    let (tx, tz) = (game.towers[tower_idx].x, game.towers[tower_idx].z);
    // Approaching an enemy lane tower from in front with no cover backs off cleanly
    // on the bot's own side instead of orbiting around behind the tower.
    let front_edge = (tx - TOWER_RANGE - 0.3, tz + 0.6);
    game.players[blue].runner = Runner::at(front_edge.0, front_edge.1);
    let seat = game.players[blue].seat;
    let toward = Input { stick: Stick { x: 1.0, z: 0.0 }, ..Default::default() };
    let guarded = game.bot_tower_guard(seat, toward);
    assert!(guarded.stick.x < -0.5, "backs off on own side instead of orbiting behind tower: {:?}", guarded.stick);
    let next = (front_edge.0 + guarded.stick.x * 0.5, front_edge.1 + guarded.stick.z * 0.5);
    assert!((tx - next.0).hypot(tz - next.1) >= TOWER_RANGE, "stays outside tower range");

    // Caught behind an enemy tower heading home (with no inner tower behind it),
    // the bot skirts tangentially around it without halting and stays outside tower range.
    for (ti, t) in game.towers.iter_mut().enumerate() {
        if t.team == 1 && ti != tower_idx { t.hp = 0.0; }
    }
    let behind_edge = (tx + TOWER_RANGE + 0.3, tz + 0.6);
    game.players[blue].runner = Runner::at(behind_edge.0, behind_edge.1);
    let homeward = Input { stick: Stick { x: -1.0, z: 0.0 }, ..Default::default() };
    let escaped = game.bot_tower_guard(seat, homeward);
    assert!(escaped.stick.x.hypot(escaped.stick.z) > 0.9,
        "skirts around tower when returning from behind instead of halting: {:?}", escaped.stick);
    let esc_next = (behind_edge.0 + escaped.stick.x * 0.5, behind_edge.1 + escaped.stick.z * 0.5);
    assert!((tx - esc_next.0).hypot(tz - esc_next.1) >= TOWER_RANGE, "escape stays outside tower range");

    // Waiting on its own tower target with an approaching wave steps smoothly to
    // TOWER_RANGE + 0.9 and stops cleanly.
    let guard_hp = PetKind::Guard.stats().health;
    game.minions.push(Minion {
        kind: PetKind::Guard, max_hp: guard_hp, id: 99, team: 0, lane: 0,
        x: tx - (TOWER_RANGE + 0.6), z: tz, hp: guard_hp, attack: 0.0, held: 0.0,
        aggro: None, chase: None, surged: false, camp: None,
    });
    game.players[blue].runner = Runner::at(tx - TOWER_RANGE - 0.3, tz);
    let wait_order = Input {
        stick: Stick { x: 1.0, z: 0.0 },
        arena_target: Some(ArenaTarget::Tower { index: tower_idx as u8 }),
        ..Default::default()
    };
    let step_out = game.bot_tower_guard(seat, wait_order);
    assert!(step_out.stick.x < -0.9, "steps back toward waiting ring: {:?}", step_out.stick);
    game.players[blue].runner = Runner::at(tx - (TOWER_RANGE + 0.9), tz);
    let settled = game.bot_tower_guard(seat, wait_order);
    assert_eq!(settled.stick, Stick::default(), "rests cleanly at waiting ring");
}

#[test]
fn bot_does_not_freeze_at_tier2_tower_when_wave_is_nearby() {
    let mut game = staged(0.7, 13);
    let blue = game.players.iter().position(|p| p.team == 0 && p.position == Some(0)).unwrap();
    for index in 0..8 {
        if index != blue { game.players[index].runner = Runner::at(-40.0, -30.0); }
    }
    // Knock down all Tier-0 and Tier-1 red towers so Tier-2 is open.
    for tower in &mut game.towers {
        if tower.team == 1 && tower.tier < 2 { tower.hp = 0.0; }
    }
    let tier2 = game.towers.iter().find(|t| t.team == 1 && t.tier == 2).unwrap();
    let (tx, tz) = (tier2.x, tier2.z);
    // Bot stands outside Tier-2 with enemy minions in reach and no allied cover.
    game.players[blue].runner = Runner::at(tx - TOWER_RANGE - 2.0, tz);
    game.minions = vec![Minion {
        kind: PetKind::Guard, max_hp: 300.0, id: 77, team: 1, lane: 1,
        x: tx - TOWER_RANGE - 5.0, z: tz, hp: 300.0, attack: 0.0, held: 0.0,
        aggro: None, chase: None, surged: false, camp: None,
    }];
    let seat = game.players[blue].seat;
    let input = game.bot_input(seat, TICK);
    assert!(matches!(input.arena_target, Some(ArenaTarget::Minion { .. })),
        "farms nearby minions instead of walking into unshielded Tier-2: {:?}", input.arena_target);
}

#[test]
fn bot_pressed_against_jungle_wall_corner_escapes() {
    let mut game = staged(0.7, 17);
    let blue = game.players.iter().position(|p| p.team == 0 && p.position == Some(3)).unwrap();
    // Press bot inside WALL_MARGIN against a jungle wall while targeting across it.
    let pressed = (23.0, 5.2 - 0.44);
    assert!(inside_jungle_wall(pressed.0, pressed.1, 0.45));
    let wp = crownfall_path_waypoint(pressed, (23.0, 12.0));
    assert!((wp.0 - pressed.0).hypot(wp.1 - pressed.1) > 0.05, "escaped wall: {wp:?}");
    assert!(!inside_jungle_wall(wp.0, wp.1, 0.45), "waypoint is on open ground: {wp:?}");

    game.players[blue].runner = Runner::at(pressed.0, pressed.1);
    let seat = game.players[blue].seat;
    let order = Input { stick: Stick { x: 0.0, z: 1.0 }, ..Default::default() };
    let steered = game.bot_round_walls(seat, order);
    assert!(steered.stick.x.hypot(steered.stick.z) > 0.5 && steered.stick.z < 0.0,
        "walks outward from wall instead of into it: {:?}", steered.stick);
}

#[test]
fn bots_never_freeze_idle_in_active_lane_or_fight() {
    let check_match = |short: bool, skill: f32, seed: u64| {
        let seats = 6u8;
        let contestants = (0..seats).map(|seat| Contestant::bot(seat, skill).on_team(seat % 2))
            .collect::<Vec<_>>();
        let mut game = if short { PetArena::new_short(&contestants, seed) }
            else { PetArena::new(1, &contestants, seed) };
        let mut events = Vec::new();
        let mut anchor = vec![((0.0f32, 0.0f32), (0.0f32, 0.0f32), 0.0f32, 0.0f32); usize::from(seats)];
        while game.placements().is_none() && game.time < DRAFT + 300.0 {
            let inputs = contestants.iter()
                .map(|c| (c.seat, game.bot_input(c.seat, TICK))).collect::<Vec<_>>();
            if game.time > DRAFT + MATCH_HOLD + 5.0 {
                for (index, (_, input)) in inputs.iter().enumerate() {
                    let p = &game.players[index];
                    let pos = (p.runner.x, p.runner.z);
                    let on_portal = game.portal_queue.as_ref().is_some_and(|q| q.seat == p.seat);
                    let attacking = p.auto_windup > 0.0 || p.auto_cd > 0.0 || p.auto_backswing > 0.0;
                    let zoned_under_tower = input.stick.x.hypot(input.stick.z) < 0.1
                        && game.towers.iter().any(|t| t.team == p.team && t.hp > 0.0
                            && (t.x - pos.0).hypot(t.z - pos.1) < 4.5)
                        && game.players.iter().enumerate().any(|(other, o)|
                            o.team != p.team && o.in_play() && !game.hidden_from(index, other)
                            && (o.runner.x - pos.0).hypot(o.runner.z - pos.1) < 12.0);
                    let (rx, rz) = game.rift_pos();
                    let holding_rift = game.rift_calls(game.bot_rift_lead(index))
                        && input.stick.x.hypot(input.stick.z) < 0.1
                        && input.arena_target.is_none()
                        && (pos.0 - rx).hypot(pos.1 - rz) <= RIFT_RADIUS + 5.5;
                    let exempt = !p.in_play() || p.recall > 0.0 || p.effects.cannot_move()
                        || p.kit.casting.is_some() || on_portal || attacking
                        || zoned_under_tower || holding_rift || at_hut(p.team, pos.0, pos.1);
                    let near = |x: f32, z: f32| (x - pos.0).hypot(z - pos.1) < 15.0;
                    let active_near = game.players.iter().enumerate().any(|(other, o)|
                            o.team != p.team && o.in_play()
                            && !game.hidden_from(index, other) && near(o.runner.x, o.runner.z))
                        || game.minions.iter().any(|m| m.team != p.team && m.hp > 0.0
                            && m.camp.is_none_or(|(camp, _)| game.camps[usize::from(camp)].target == Some(p.seat))
                            && near(m.x, m.z))
                        || game.towers.iter().enumerate().any(|(ti, t)| t.team != p.team
                            && t.hp > 0.0 && game.tower_open(ti) && near(t.x, t.z))
                        || (game.crown_open(p.team as usize)
                            && near(CROWN_POS[1 - p.team as usize].0, CROWN_POS[1 - p.team as usize].1));
                    let (anc, prev, traveled, since) = &mut anchor[index];
                    *traveled += (pos.0 - prev.0).hypot(pos.1 - prev.1);
                    *prev = pos;
                    if exempt || !active_near || (pos.0 - anc.0).hypot(pos.1 - anc.1) > 1.5
                        || *traveled > 2.5 {
                        *anc = pos;
                        *traveled = 0.0;
                        *since = game.time;
                    } else if game.time - *since > 5.0 {
                        panic!("bot freeze in {} seed {seed} skill {skill} at t={:.1}s seat {} champ {} \
                            at ({:.2},{:.2}) hp {:.0}/{:.0} stick ({:.2},{:.2}) target {:?} roost {:.2}",
                            if short { "rush" } else { "clash" }, game.time - DRAFT, p.seat, p.champ,
                            pos.0, pos.1, p.hp, p.stats().health, input.stick.x, input.stick.z,
                            input.arena_target, p.kit.roost);
                    }
                }
            }
            game.step(&inputs, TICK, &mut events);
            events.clear();
        }
    };
    for seed in [11u64, 23] {
        check_match(false, 0.7, seed);
        check_match(false, 0.95, seed);
        check_match(true, 0.7, seed);
    }
}

#[test]
fn sharp_bot_steps_out_of_active_hazard_zone_and_does_not_overshoot_stunned_target() {
    let mut game = staged(0.95, 19);
    let (blue, red) = pair(&game);
    PetArena::set_champion(&mut game.players[blue], 0);
    game.players[blue].runner = Runner::at(0.5, 31.0);
    game.players[red].runner = Runner::at(8.0, 31.0);
    let seat = game.players[blue].seat;
    // Active hostile Whiteout zone centered at (0, 31) that has been visible long enough to react.
    game.add_zone(red, ZoneKind::Whiteout, (0.0, 31.0), 3.5, 0.0, 2.0, 60.0);
    game.zones[0].born = game.time - 1.0;
    let dodged = game.bot_dodge(seat, Input::default());
    assert!(dodged.stick.x > 0.5, "Sharp bot steps out of active Whiteout hazard: {:?}", dodged.stick);

    // Build velocity history for a walking target, then stun it: aim should not overshoot.
    for tick in 0..90 {
        game.players[red].runner = Runner::at(6.0, 26.0 + 0.1 * tick as f32);
        let sight = game.bot_perceive(seat);
        game.bot_show_present(sight);
        game.time += TICK;
    }
    let sight_moving = game.bot_perceive(seat);
    let ((_, z_moving), _) = game.bot_aim_point(blue, 0, red);
    let seen_z = game.players[red].runner.z;
    game.bot_show_present(sight_moving);
    assert!(z_moving - seen_z > 1.0, "leads a moving target");

    game.players[red].effects.apply(Effect::timed(EffectKind::Stun, 1.5));
    let sight_stunned = game.bot_perceive(seat);
    let ((_, z_stunned), _) = game.bot_aim_point(blue, 0, red);
    let seen_z_stunned = game.players[red].runner.z;
    game.bot_show_present(sight_stunned);
    assert!((z_stunned - seen_z_stunned).abs() < 0.05,
        "does not overshoot stunned target: aimed {z_stunned} vs seen {seen_z_stunned}");
}

#[test]
fn sharp_bot_finishes_low_enemy_even_while_hurt_instead_of_walking_past() {
    let mut game = staged(0.95, 29);
    let (blue, red) = pair(&game);
    PetArena::set_champion(&mut game.players[blue], 5);
    game.players[blue].runner = Runner::at(0.0, lane_path_z(1, 0.0));
    game.players[red].runner = Runner::at(3.5, lane_path_z(1, 3.5));
    // Bot is hurt (34% HP) but enemy is critically low (15% HP) right in range.
    game.players[blue].hp = game.players[blue].stats().health * 0.34;
    game.players[red].hp = game.players[red].stats().health * 0.15;
    let seat = game.players[blue].seat;
    let red_seat = game.players[red].seat;
    let input = game.bot_input(seat, TICK);
    assert_eq!(input.arena_target, Some(ArenaTarget::Champion { seat: red_seat }),
        "finishes the critically low enemy instead of retreating or walking past");
}

#[test]
fn overextended_laner_breaks_engage_and_retreats_on_two_on_one_gank() {
    let mut game = staged(0.95, 31);
    let blue = game.players.iter().position(|p| p.team == 0 && p.position == Some(0)).unwrap();
    let red_laner = game.players.iter().position(|p| p.team == 1 && p.position == Some(0)).unwrap();
    let red_jungler = game.players.iter().position(|p| p.team == 1 && p.position != Some(0)).unwrap();
    for index in 0..game.players.len() {
        if index != blue && index != red_laner && index != red_jungler {
            game.players[index].runner = Runner::at(-55.0, -35.0);
        }
    }
    // Blue is pushed deep into enemy half (> 22u from own outer tower) and locked onto red_laner.
    let home_tower = game.towers.iter()
        .find(|t| t.team == 0 && t.tier == 0 && t.lane == Some(0)).unwrap();
    let (htx, htz) = (home_tower.x, home_tower.z);
    game.players[blue].runner = Runner::at(htx + 26.0, htz);
    game.players[red_laner].runner = Runner::at(htx + 31.0, htz);
    game.players[red_jungler].runner = Runner::at(htx + 24.0, htz - 8.5);
    game.players[blue].mind.engage = Some(game.players[red_laner].seat);
    game.players[blue].mind.engage_until = game.time + 2.0;
    let seat = game.players[blue].seat;
    let input = game.bot_input(seat, TICK);
    assert!(game.players[blue].mind.engage.is_none(),
        "breaks active engage lock when ganked 2v1");
    assert!(input.stick.x < -0.5,
        "retreats back toward own tower even when >18u away: {:?}", input.stick);
}

#[test]
fn bot_holds_outside_enemy_tower_instead_of_orbiting_when_target_is_under_tower() {
    let mut game = staged(0.7, 37);
    let blue = game.players.iter().position(|p| p.team == 0 && p.position == Some(0)).unwrap();
    for index in 0..game.players.len() {
        if index != blue { game.players[index].runner = Runner::at(40.0, -30.0); }
    }
    let tower_idx = game.towers.iter()
        .position(|t| t.team == 1 && t.tier == 0 && t.lane == Some(0)).unwrap();
    let (tx, tz) = (game.towers[tower_idx].x, game.towers[tower_idx].z);
    // No friendly minions anywhere near the tower; enemy minion stands inside tower range.
    game.minions = vec![Minion {
        kind: PetKind::Guard, max_hp: 300.0, id: 88, team: 1, lane: 0,
        x: tx - 3.0, z: tz, hp: 300.0, attack: 0.0, held: 0.0,
        aggro: None, chase: None, surged: false, camp: None,
    }];
    let seat = game.players[blue].seat;
    // Slightly off-axis right at the tower edge targeting the tower or the minion under it.
    game.players[blue].runner = Runner::at(tx - (TOWER_RANGE + 0.9), tz + 0.8);
    let tower_order = Input {
        stick: Stick { x: 1.0, z: -0.1 },
        arena_target: Some(ArenaTarget::Tower { index: tower_idx as u8 }),
        ..Default::default()
    };
    let tower_held = game.bot_tower_guard(seat, tower_order);
    assert!(tower_held.stick.x < -0.5 && tower_held.stick.z.abs() < 0.2,
        "steps cleanly back away from enemy tower with no wave instead of orbiting: {:?}", tower_held.stick);

    let minion_order = Input {
        stick: Stick { x: 1.0, z: -0.1 },
        arena_target: Some(ArenaTarget::Minion { id: 88 }),
        ..Default::default()
    };
    let minion_held = game.bot_tower_guard(seat, minion_order);
    assert!(minion_held.stick.x < -0.5 && minion_held.stick.z.abs() < 0.2,
        "steps cleanly back when targeting a minion inside tower range instead of orbiting: {:?}", minion_held.stick);
}

#[test]
fn summit_bot_lane_bots_never_orbit_behind_standing_towers() {
    let contestants = (0..10u8)
        .map(|seat| Contestant::bot(seat, 0.7).on_team(seat / 5))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_summit(&contestants, 2028);
    game.time = DRAFT + MATCH_HOLD + 30.0;
    for p in &mut game.players {
        p.selected = true;
        p.runner = Runner::at(-55.0, -55.0);
    }
    let layout = game.layout();
    let blue_outer_idx = game.towers.iter()
        .position(|t| t.team == 0 && t.tier == 0 && t.lane == Some(1)).unwrap();
    let red_outer_idx = game.towers.iter()
        .position(|t| t.team == 1 && t.tier == 0 && t.lane == Some(1)).unwrap();
    let blue_bot = game.players.iter().position(|p| p.team == 0 && p.position == Some(1)).unwrap();
    let red_bot = game.players.iter().position(|p| p.team == 1 && p.position == Some(1)).unwrap();

    // 1. Both bot-lane outer towers have a 3-4m gap between TOWER_RANGE and the outer wall.
    //    Pushing toward the tower with arena_target: None and no minion cover must hold on the
    //    own-team side and never orbit around the outer-wall gap behind the tower.
    for &(bot_idx, tower_idx) in &[(blue_bot, red_outer_idx), (red_bot, blue_outer_idx)] {
        let team = game.players[bot_idx].team;
        let seat = game.players[bot_idx].seat;
        let tower = game.towers[tower_idx].clone();
        let standoff = game.safe_tower_standoff(team, &tower);
        let dir_to_tower = (tower.x - standoff.0, tower.z - standoff.1);
        let dlen = dir_to_tower.0.hypot(dir_to_tower.1).max(0.01);
        let ux = dir_to_tower.0 / dlen;
        let uz = dir_to_tower.1 / dlen;
        // Start right at the edge of TOWER_RANGE slightly offset toward the outer-wall gap.
        let mut pos = (tower.x - ux * (TOWER_RANGE + 0.35) + uz * 1.2,
                       tower.z - uz * (TOWER_RANGE + 0.35) - ux * 1.2);
        for _ in 0..90 {
            game.players[bot_idx].runner = Runner::at(pos.0, pos.1);
            let raw = Input { stick: Stick { x: ux, z: uz }, ..Default::default() };
            let guarded = game.bot_tower_guard(seat, raw);
            pos.0 += guarded.stick.x * 5.0 * (1.0 / 30.0);
            pos.1 += guarded.stick.z * 5.0 * (1.0 / 30.0);
            assert!(!game.bot_behind_tower(team, &tower, pos),
                "team {team} bot orbited behind bot-lane tower #{tower_idx} at {pos:?}");
        }
    }

    // 2. An enemy champion standing behind Red's standing bot-lane outer tower must not
    //    lure a Blue bot around the tower to chase them.
    let red_tower = game.towers[red_outer_idx].clone();
    let blue_standoff = game.safe_tower_standoff(0, &red_tower);
    let red_behind_t = (layout.lane_progress(1, (red_tower.x, red_tower.z)) + 0.055).min(1.0);
    let red_behind_pos = layout.lane_point(1, red_behind_t);
    game.players[blue_bot].runner = Runner::at(blue_standoff.0, blue_standoff.1);
    game.players[red_bot].runner = Runner::at(red_behind_pos.0, red_behind_pos.1);
    game.players[red_bot].hp = game.players[red_bot].stats().health * 0.45;
    game.minions.clear();
    let blue_seat = game.players[blue_bot].seat;
    let chase_check = game.bot_input(blue_seat, TICK);
    assert_ne!(chase_check.arena_target, Some(ArenaTarget::Champion { seat: game.players[red_bot].seat }),
        "must not target an enemy champion behind a standing bot-lane tower");

    // 3. A friendly minion slightly past Red's outer tower center without wave cover must not
    //    project a standoff site behind the tower.
    game.players[red_bot].runner = Runner::at(-55.0, -55.0);
    let past_t = (layout.lane_progress(1, (red_tower.x, red_tower.z)) + 0.008).min(1.0);
    let past_pos = layout.lane_point(1, past_t);
    game.minions = vec![Minion {
        kind: PetKind::Guard, max_hp: 300.0, id: 501, team: 0, lane: 1,
        x: past_pos.0, z: past_pos.1, hp: 60.0, attack: 0.0, held: 0.0,
        aggro: None, chase: None, surged: false, camp: None,
    }];
    let mut blue_pos = blue_standoff;
    for _ in 0..60 {
        game.players[blue_bot].runner = Runner::at(blue_pos.0, blue_pos.1);
        let inp = game.bot_input(blue_seat, TICK);
        blue_pos.0 += inp.stick.x * 5.0 * TICK;
        blue_pos.1 += inp.stick.z * 5.0 * TICK;
        assert!(!game.bot_behind_tower(0, &red_tower, blue_pos),
            "blue bot walked behind red bot-lane tower following dying minion at {blue_pos:?}");
    }

    // 4. Caught inside TOWER_RANGE slightly past tower center when cover dies, the bot flees
    //    back toward its own side instead of exiting out the back of the tower.
    game.minions.clear();
    let past_center = layout.lane_point(1, (layout.lane_progress(1, (red_tower.x, red_tower.z)) + 0.005).min(1.0));
    game.players[blue_bot].runner = Runner::at(past_center.0, past_center.1);
    let fled = game.bot_tower_guard(blue_seat, Input { stick: Stick { x: 0.0, z: -1.0 }, ..Default::default() });
    let to_standoff = (blue_standoff.0 - past_center.0, blue_standoff.1 - past_center.1);
    let dot_home = fled.stick.x * to_standoff.0 + fled.stick.z * to_standoff.1;
    assert!(dot_home > 0.0,
        "fleeing from slightly past tower center must exit toward own side, got {:?}", fled.stick);
}

#[test]
fn retreating_bot_casts_defensive_peel_and_focuses_fed_assassin() {
    let mut game = staged(0.7, 11);
    let (blue, red) = pair(&game);
    // Runewisp (#2) with W root ready being chased by Shadepaw (#1) while retreating (`arena_target: None`).
    PetArena::set_champion(&mut game.players[blue], 2);
    PetArena::set_champion(&mut game.players[red], 1);
    game.players[blue].ranks = [1, 1, 1, 0];
    game.players[blue].mana = game.players[blue].stats().mana;
    game.players[blue].hp = game.players[blue].stats().health * 0.62;
    game.players[blue].hurt_at = game.time - 0.3;
    game.players[blue].runner = Runner::at(-2.0, lane_path_z(1, -2.0));
    game.players[red].runner = Runner::at(2.0, lane_path_z(1, 2.0));
    let blue_seat = game.players[blue].seat;
    let retreating = Input { stick: Stick { x: -1.0, z: 0.0 }, arena_target: None, ..Default::default() };
    let out = game.bot_kit(blue_seat, retreating);
    assert!(out.jump || out.fire || out.crouch,
        "retreating mage must cast defensive CC/poke back at chasing diver, got {out:?}");

    // Teamfight focus: with a healthy frontline tank and a fed high-streak assassin both in reach,
    // Steady bot switches focus to shut down the fed assassin.
    let tank = game.players.iter().position(|p| p.team == 1 && p.seat != game.players[red].seat).unwrap();
    PetArena::set_champion(&mut game.players[tank], 3);
    game.players[tank].runner = Runner::at(1.5, lane_path_z(1, 1.5));
    game.players[tank].hp = game.players[tank].stats().health;
    game.players[red].streak = 5;
    game.players[red].level = game.players[blue].level + 3;
    game.players[red].hp = game.players[red].stats().health;
    let initial = Input {
        arena_target: Some(ArenaTarget::Champion { seat: game.players[tank].seat }),
        ..Default::default()
    };
    let focused = game.bot_focus(blue_seat, initial);
    assert_eq!(focused.arena_target, Some(ArenaTarget::Champion { seat: game.players[red].seat }),
        "bot must switch focus to shut down the fed high-streak assassin");
}
