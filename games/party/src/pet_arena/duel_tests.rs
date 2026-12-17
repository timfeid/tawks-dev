use super::*;

const TICK: f32 = 1.0 / 60.0;

fn tick(game: &mut PetArena, seconds: f32) -> Vec<Value> {
    let mut events = Vec::new();
    for _ in 0..(seconds / TICK).round() as usize { game.step(&[], TICK, &mut events); }
    events
}
fn live(contestants: &[Contestant], seed: u64) -> PetArena {
    let mut game = PetArena::new_crown_duel(contestants, seed);
    for p in &mut game.players { p.selected = true; }
    game.time = DRAFT + MATCH_HOLD + 30.0;
    game
}

#[test]
fn a_duel_is_one_champion_a_side_on_the_rush_lane() {
    let game = PetArena::new_crown_duel(&[Contestant::person(0).on_team(0)], 3);
    assert_eq!(game.key(), DUEL_KEY);
    assert!(game.short && game.duel());
    assert_eq!(game.players.len(), 2);
    let bot = game.players.iter().find(|p| p.is_bot).expect("one bot opponent");
    assert!(bot.phantom && bot.team == 1);
    assert!(game.players.iter().any(|p| !p.is_bot && p.team == 0));
    assert_eq!(game.towers.len(), 4);
    assert!(game.towers.iter().all(|t| t.lane == Some(SHORT_LANE)));
    assert_eq!(game.lanes(), SHORT_LANE..SHORT_LANE + 1);
    assert!(!game.party_contests, "no portal duels in a duel");
    assert!(game.camps.is_empty());
    let view = game.snapshot();
    assert_eq!(view["short"], true);
    assert_eq!(view["rift"]["live"], false);
    assert_eq!(view["draft_flow"]["lacks"], json!([[], []]));
    for p in &game.players {
        assert_eq!(p.level, DUEL_START_LEVEL);
        assert_eq!(p.gold, DUEL_START_GOLD);
        assert_eq!(p.position, None, "no lane positions in a duel");
    }
}

#[test]
fn two_people_duel_each_other_and_no_bot_is_added() {
    let people = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(0)];
    let game = PetArena::new_crown_duel(&people, 5);
    assert_eq!(game.players.len(), 2);
    assert!(game.players.iter().all(|p| !p.is_bot && !p.phantom));
    assert_ne!(game.players[0].team, game.players[1].team, "the second person moves across");
    let crowd = (0..4).map(|seat| Contestant::person(seat).on_team(seat % 2)).collect::<Vec<_>>();
    assert_eq!(PetArena::new_crown_duel(&crowd, 5).players.len(), 2, "only two are seated");
}

#[test]
fn a_person_against_a_lobby_bot_gets_no_arena_bot() {
    let roster = [Contestant::person(0).on_team(0), Contestant::bot(1, 0.95).on_team(1)];
    let game = PetArena::new_crown_duel(&roster, 7);
    assert_eq!(game.players.len(), 2);
    assert!(game.players.iter().all(|p| !p.phantom));
    let bot = game.players.iter().find(|p| p.is_bot).unwrap();
    assert_eq!(bot_tier(bot.skill), BotTier::Sharp);
}

#[test]
fn the_duel_keeps_rush_and_clash_numbers_apart() {
    let duel = Tuning::duel();
    assert_eq!(DUEL_START_LEVEL, 6);
    assert_eq!(DUEL_START_GOLD, 1400);
    assert_eq!(duel.short_stop, DUEL_STOP);
    assert_eq!(duel.short_overtime, DUEL_OVERTIME);
    assert_eq!(duel.pet_gold, DUEL_PET_GOLD);
    assert_eq!(duel.pet_xp, DUEL_PET_XP);
    let rush = Tuning::default();
    assert_eq!((rush.short_stop, rush.short_overtime, rush.short_backdoor),
        (SHORT_STOP, SHORT_OVERTIME, SHORT_BACKDOOR_SHARE));
    let short = PetArena::new_short(&[Contestant::person(0).on_team(0)], 3);
    assert_eq!(short.tuning, rush);
    assert_eq!(short.players.len(), 6);
    assert_eq!(short.limit(), DRAFT + SHORT_STOP);
    let game = PetArena::new_crown_duel(&[Contestant::person(0).on_team(0)], 3);
    assert_eq!(game.limit(), DRAFT + DUEL_STOP);
    assert_eq!(side_size(DUEL_KEY), 1);
    assert_eq!(side_size(SHORT_KEY), 3);
    assert_eq!(side_size(KEYS[1]), 4);
    assert!(one_lane(DUEL_KEY) && one_lane(SHORT_KEY) && !one_lane(KEYS[1]));
    assert!(is_crownfall(DUEL_KEY) && is_arena(DUEL_KEY));
}

#[test]
fn a_duel_tower_takes_a_whole_hit_with_or_without_pets() {
    let roster = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = live(&roster, 9);
    game.minion_wave = f32::MAX;
    let outer = game.towers.iter().position(|t| t.team == 1 && t.tier == 0).unwrap();
    let mut events = Vec::new();
    game.damage_tower(outer, 100.0, &mut events);
    let max = game.towers[outer].max_hp;
    assert!((max - game.towers[outer].hp - 100.0).abs() < 0.01);
    let (x, z) = (game.towers[outer].x, game.towers[outer].z);
    game.minions.push(Minion { kind: PetKind::Guard, id: 900, team: 0, lane: SHORT_LANE,
        x: x - 2.0, z, hp: 100.0, max_hp: 100.0, attack: 0.0, held: 0.0, aggro: None,
        chase: None, surged: false, camp: None });
    let before = game.towers[outer].hp;
    game.damage_tower(outer, 100.0, &mut events);
    assert!((before - game.towers[outer].hp - 100.0).abs() < 0.01);
}

#[test]
fn breaking_the_crown_wins_a_duel() {
    let roster = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = live(&roster, 9);
    game.minion_wave = f32::MAX;
    for tower in game.towers.iter_mut().filter(|t| t.team == 1) { tower.hp = 0.0; }
    assert!(game.crown_open(0));
    let mut events = Vec::new();
    game.damage_crown(1, game.crown_max_hp() * 2.0, Some(0), &mut events);
    tick(&mut game, CROWN_FALL_SECONDS + 0.5);
    assert_eq!(game.placements(), Some(vec![vec![0], vec![1]]));
}

#[test]
fn the_duel_stops_at_its_clock_on_crown_health() {
    let roster = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = live(&roster, 9);
    game.time = DRAFT + DUEL_STOP - 0.01;
    game.crown_hp = [400.0, 900.0];
    game.step(&[], 0.02, &mut Vec::new());
    assert_eq!(game.placements(), Some(vec![vec![1], vec![0]]));
}

#[test]
fn a_bot_against_a_person_ranks_only_the_person() {
    let mut game = live(&[Contestant::person(0).on_team(0)], 9);
    game.time = DRAFT + DUEL_STOP - 0.01;
    game.crown_hp = [900.0, 400.0];
    game.step(&[], 0.02, &mut Vec::new());
    assert_eq!(game.placements(), Some(vec![vec![0]]));
}

#[test]
fn a_duel_bot_holds_the_lane_and_the_match_ends_inside_its_clock() {
    for seed in [21, 22] {
        let roster = [Contestant::bot(0, 0.7).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
        let mut game = PetArena::new_crown_duel(&roster, seed);
        let mut events = Vec::new();
        let mut last_hits_by_three = None;
        while game.placements().is_none() {
            let inputs = [0u8, 1].map(|seat| (seat, game.bot_input(seat, TICK)));
            game.step(&inputs, TICK, &mut events);
            events.clear();
            if last_hits_by_three.is_none() && game.time >= DRAFT + 180.0 {
                last_hits_by_three = Some(game.players.iter().map(|p| p.last_hits).collect::<Vec<_>>());
            }
            assert!(game.players.iter().all(|p| p.runner.z.abs() <= SHORT_HALF_WIDTH + 0.01));
        }
        assert!(game.time - DRAFT <= DUEL_STOP + 0.1);
        let farmed = last_hits_by_three.unwrap_or_else(|| {
            game.players.iter().map(|p| p.last_hits).collect::<Vec<_>>()
        });
        assert!(farmed.iter().all(|hits| *hits >= 5), "both bots farm: {farmed:?}");
        assert!(!game.tower_kills.is_empty(), "somebody pushes a tower down");
        let ranked = game.placements().unwrap().into_iter().flatten().collect::<Vec<_>>();
        assert_eq!(ranked.len(), 2);
    }
}

#[test]
fn duel_bot_defends_exposed_crown_instead_of_walking_past_attacker() {
    let roster = [Contestant::person(0).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
    let mut game = live(&roster, 17);
    game.minion_wave = f32::MAX;
    for tower in game.towers.iter_mut().filter(|t| t.team == 1) { tower.hp = 0.0; }
    assert!(game.crown_open(0));
    let crown_x = game.layout().crowns[1].0;
    game.players[0].runner = Runner::at(crown_x - 2.5, 0.0);
    game.players[0].hp = game.players[0].stats().health;
    game.players[1].runner = Runner::at(crown_x + 4.0, 0.0);
    game.players[1].hp = game.players[1].stats().health;

    let input = game.bot_input(1, TICK);
    assert_eq!(input.arena_target, Some(ArenaTarget::Champion { seat: 0 }),
        "full-HP defender fights the attacker at its exposed Crown");

    game.players[1].hp = game.players[1].stats().health * 0.38;
    let hurt_input = game.bot_input(1, TICK);
    assert_eq!(hurt_input.arena_target, Some(ArenaTarget::Champion { seat: 0 }),
        "behind-HP defender stays to defend its exposed Crown instead of retreating into the hut");
}

#[test]
fn duel_bot_leaves_fountain_early_when_crown_is_under_attack() {
    let roster = [Contestant::person(0).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
    let mut game = live(&roster, 19);
    game.minion_wave = f32::MAX;
    for tower in game.towers.iter_mut().filter(|t| t.team == 1) { tower.hp = 0.0; }
    assert!(game.crown_open(0));
    let crown_x = game.layout().crowns[1].0;
    game.players[0].runner = Runner::at(crown_x - 2.5, 0.0);
    game.players[0].hp = game.players[0].stats().health;
    game.players[1].runner = Runner::at(HUT_POS[1].0, HUT_POS[1].1);
    game.players[1].hp = game.players[1].stats().health * 0.50;

    let input = game.bot_input(1, TICK);
    assert!(input.arena_target.is_some() || input.stick.x.hypot(input.stick.z) > 0.1,
        "bot in the hut at 50% HP leaves immediately when its exposed Crown is under attack: {input:?}");
}
