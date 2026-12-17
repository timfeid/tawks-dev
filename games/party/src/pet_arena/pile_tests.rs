use super::*;
use crate::bout::ArenaOrder;

const TICK: f32 = 1.0 / 60.0;
/// The snow pile on the outer edge of the bottom lane, on the enemy's half.
const PILE: (f32, f32) = BRUSH[7];
const VOLTKIT: usize = 5;
const CINDERFOX: usize = 0;

fn lane(champion: usize) -> PetArena {
    let contestants = [Contestant::person(0).on_team(0), Contestant::person(1).on_team(1)];
    let mut game = PetArena::new(1, &contestants, 5);
    game.time = DRAFT + MATCH_HOLD + 5.0;
    game.minion_wave = f32::MAX;
    game.rift = Rift::new(false);
    for p in &mut game.players {
        p.selected = true;
        p.shopped = true;
        p.ranks = [1; 4];
        p.points = 0;
    }
    let p = &mut game.players[0];
    p.champ = champion;
    p.hp = p.stats().health;
    p.mana = p.stats().mana;
    game.players[1].runner = Runner::at(40.0, -20.0);
    game
}
fn pet(id: u32, kind: PetKind, team: u8, x: f32, z: f32) -> Minion {
    Minion { kind, id, team, lane: 1, x, z, hp: 1.0e6, max_hp: 1.0e6, attack: 0.0, held: 0.0,
        aggro: None, chase: None, surged: false, camp: None }
}
fn stand(game: &mut PetArena, x: f32, z: f32) {
    game.players[0].runner = Runner::at(x, z);
}
fn run(game: &mut PetArena, seconds: f32) -> Vec<Value> {
    let mut events = Vec::new();
    for _ in 0..(seconds / TICK).round() as usize {
        game.step(&[(0, Input::default()), (1, Input::default())], TICK, &mut events);
    }
    events
}
fn pets_only(game: &mut PetArena, seconds: f32) -> Vec<Value> {
    let mut events = Vec::new();
    for _ in 0..(seconds / 0.1).round() as usize {
        game.step_minions(0.1, &mut events);
        game.time += 0.1;
    }
    events
}
fn bites(events: &[Value], id: u32) -> usize {
    events.iter().filter(|event| event["kind"] == "pet_minion_attack" && event["id"] == id
        && event["victim"] == 0).count()
}
fn bitten(events: &[Value]) -> usize {
    events.iter().filter(|event| event["kind"] == "pet_minion_attack" && event["victim"] == 0)
        .count()
}
fn in_pile(game: &PetArena) -> bool {
    let p = &game.players[0];
    game.pile_at(p.runner.x, p.runner.z).is_some()
}
/// A wave of three with nothing to fight, standing just off the pile.
fn lone_wave(game: &mut PetArena) {
    for (id, kind, x) in [(900, PetKind::Guard, 7.0), (901, PetKind::Lantern, 7.6),
        (902, PetKind::Lantern, 8.2)] {
        game.minions.push(pet(id, kind, 1, x, PILE.1 - 4.5));
    }
}
/// The enemy wave held in a fight by an allied guard, in reach of a ranged
/// champion in the pile and further from it than pets turn on a champion.
fn wave_in_a_fight(game: &mut PetArena) {
    let road = PILE.1 - 5.4;
    game.minions.push(pet(910, PetKind::Guard, 1, 7.0, road));
    game.minions.push(pet(911, PetKind::Lantern, 1, 8.6, road));
    game.minions.push(pet(912, PetKind::Lantern, 1, 8.6 + PILE_CALL_RANGE + 1.0, road));
    game.minions.push(pet(920, PetKind::Guard, 0, 5.2, road));
}

#[test]
fn a_pet_keeps_the_champion_it_is_fighting_when_it_walks_into_a_snow_pile() {
    let mut game = lane(VOLTKIT);
    lone_wave(&mut game);
    stand(&mut game, 7.0, PILE.1 - 6.5);
    assert!(!in_pile(&game));
    assert!(bitten(&pets_only(&mut game, 0.1)) > 0);
    assert_eq!(game.minions[0].chase, Some(0));

    stand(&mut game, 7.0, PILE.1 - 3.0);
    assert!(in_pile(&game) && !game.players[0].effects.has(EffectKind::Reveal));
    let health = game.players[0].hp;
    let events = pets_only(&mut game, 1.5);
    assert!(game.minions.iter().all(|m| m.chase == Some(0)), "the wave is still on it");
    assert!(bitten(&events) >= 3 && game.players[0].hp < health,
        "and still hitting it: {}", bitten(&events));
}

#[test]
fn a_pet_that_never_saw_the_champion_does_not_find_it_in_a_snow_pile() {
    let mut game = lane(VOLTKIT);
    stand(&mut game, 7.0, PILE.1 - 3.0);
    lone_wave(&mut game);
    assert!((game.minions[0].z - game.players[0].runner.z).abs() < PET_AGGRO);
    let health = game.players[0].hp;
    let events = pets_only(&mut game, 3.0);
    assert_eq!(bitten(&events), 0);
    assert_eq!(game.players[0].hp, health);
    assert!(game.minions.iter().all(|m| m.chase.is_none() && m.x < 7.0),
        "the wave marched past");
}

#[test]
fn a_pet_loses_track_of_a_champion_out_of_sight_in_a_pile_after_two_seconds() {
    assert_eq!(PET_LOSE_TRACK, 2.0);
    let mut game = lane(VOLTKIT);
    lone_wave(&mut game);
    stand(&mut game, 7.0, PILE.1 - 6.5);
    pets_only(&mut game, 0.1);
    stand(&mut game, 7.0, PILE.1 - 3.0);
    pets_only(&mut game, PET_LOSE_TRACK - 0.2);
    assert_eq!(game.minions[0].chase, Some(0), "not yet");
    pets_only(&mut game, 0.4);
    assert!(game.minions.iter().all(|m| m.chase.is_none()), "it has lost track");
    let (health, held) = (game.players[0].hp, game.minions[0].x);
    let events = pets_only(&mut game, 2.0);
    assert_eq!(bitten(&events), 0);
    assert_eq!(game.players[0].hp, health);
    assert!(game.minions[0].x < held, "and marches on");

    // Being seen again starts the count afresh.
    let mut game = lane(VOLTKIT);
    lone_wave(&mut game);
    stand(&mut game, 7.0, PILE.1 - 6.5);
    pets_only(&mut game, 0.1);
    stand(&mut game, 7.0, PILE.1 - 3.0);
    pets_only(&mut game, PET_LOSE_TRACK - 0.5);
    game.players[0].effects.apply(Effect::timed(EffectKind::Reveal, 1.0));
    pets_only(&mut game, 0.1);
    game.players[0].effects.remove(EffectKind::Reveal);
    pets_only(&mut game, PET_LOSE_TRACK - 0.5);
    assert_eq!(game.minions[0].chase, Some(0));
}

#[test]
fn a_champion_shooting_a_pet_from_a_snow_pile_is_attacked_by_it_and_its_allies() {
    let mut game = lane(VOLTKIT);
    wave_in_a_fight(&mut game);
    stand(&mut game, PILE.0, PILE.1);
    assert!(in_pile(&game));
    let gap = (game.minions[1].x - PILE.0).hypot(game.minions[1].z - PILE.1);
    assert!(gap > PET_LEASH && gap < game.players[0].stats().range);
    let health = game.players[0].hp;
    game.arena_action(0, ArenaAction::Order { seq: 1,
        order: ArenaOrder::Attack { target: ArenaTarget::Minion { id: 911 } } });
    let events = run(&mut game, 4.0);
    assert!(events.iter().any(|event| event["kind"] == "pet_minion_hit" && event["seat"] == 0
        && event["id"] == 911), "the basic attack landed");
    assert!(bites(&events, 911) > 0, "the pet that was shot answers");
    assert!(bites(&events, 910) > 0, "and so does the guard beside it");
    assert_eq!(bites(&events, 912), 0, "a pet too far from the one shot stays in its fight");
    assert!(game.players[0].hp < health);
    assert!(in_pile(&game), "it never left the pile");
}

#[test]
fn an_ability_cast_from_a_snow_pile_draws_the_pets_it_hits() {
    let mut game = lane(CINDERFOX);
    wave_in_a_fight(&mut game);
    stand(&mut game, PILE.0, PILE.1);
    let target = &game.minions[1];
    let yaw = (target.x - PILE.0).atan2(target.z - PILE.1);
    let mut events = Vec::new();
    assert!(game.cast(0, 0, yaw, &mut events));
    game.players[0].orders.current = Some(ArenaOrder::Hold);
    events.extend(run(&mut game, 2.0));
    let struck = events.iter().filter(|event| event["kind"] == "pet_minion_hit"
        && event["seat"] == 0).map(|event| event["id"].as_u64().unwrap() as u32)
        .collect::<Vec<_>>();
    assert!(!struck.is_empty(), "the ability hit a pet");
    assert!(bites(&events, struck[0]) > 0, "which answers");
}

#[test]
fn pets_drawn_from_a_pile_go_back_to_their_fight_when_the_shooting_stops() {
    let mut game = lane(VOLTKIT);
    wave_in_a_fight(&mut game);
    stand(&mut game, PILE.0, PILE.1);
    game.damage_pet(1, 5.0, Some(0), &mut Vec::new());
    let events = pets_only(&mut game, REVEAL_ON_ACT + 0.1);
    assert!(bites(&events, 911) > 0 && bites(&events, 910) > 0);
    let later = pets_only(&mut game, 3.0);
    assert_eq!(bitten(&later), 0, "nothing after the reveal runs out");
    assert!(later.iter().any(|event| event["kind"] == "pet_minion_attack"
        && event["id"] == 910 && event["target_id"] == 920), "back on the allied guard");

    // From open ground at the same distance the wave keeps to its fight.
    let mut game = lane(VOLTKIT);
    wave_in_a_fight(&mut game);
    stand(&mut game, PILE.0, PILE.1 - 10.8);
    assert!(!in_pile(&game));
    game.damage_pet(1, 5.0, Some(0), &mut Vec::new());
    assert_eq!(bitten(&pets_only(&mut game, 2.0)), 0);
}

fn tower_by_the_pile(game: &mut PetArena) -> usize {
    let tower = game.towers.iter().position(|tower| tower.team == 1 && tower.tier == 0).unwrap();
    game.towers[tower].x = PILE.0 + TOWER_RANGE - 1.0;
    game.towers[tower].z = PILE.1;
    tower
}
fn towers_only(game: &mut PetArena, seconds: f32) {
    let mut events = Vec::new();
    for _ in 0..(seconds / 0.01).round() as usize {
        game.step_minions(0.01, &mut events);
        game.step_towers(0.01, &mut events);
        game.time += 0.01;
    }
}

#[test]
fn a_tower_does_not_find_a_champion_hidden_in_a_snow_pile_until_it_is_seen() {
    let mut game = lane(VOLTKIT);
    let tower = tower_by_the_pile(&mut game);
    stand(&mut game, PILE.0, PILE.1);
    assert!(in_pile(&game) && game.hidden_from(1, 0));
    let health = game.players[0].hp;
    towers_only(&mut game, TOWER_WARNING + 1.0);
    assert_eq!(game.towers[tower].target, None);
    assert_eq!(game.players[0].hp, health, "unseen in the pile, it is not shot");

    game.players[0].effects.apply(Effect::timed(EffectKind::Reveal, REVEAL_ON_ACT));
    towers_only(&mut game, TOWER_WARNING + 0.5);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Champion(0)));
    assert!(game.players[0].hp < health, "given away by attacking, it is");

    // An enemy champion in the pile is the tower's eyes.
    let mut game = lane(VOLTKIT);
    let tower = tower_by_the_pile(&mut game);
    stand(&mut game, PILE.0, PILE.1);
    game.players[1].runner = Runner::at(PILE.0 - 1.0, PILE.1);
    towers_only(&mut game, TOWER_WARNING + 0.5);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Champion(0)));
}

#[test]
fn a_tower_keeps_shooting_a_champion_that_ducks_into_a_snow_pile_until_it_loses_track() {
    let mut game = lane(VOLTKIT);
    let tower = tower_by_the_pile(&mut game);
    let (x, z) = (game.towers[tower].x, game.towers[tower].z);
    stand(&mut game, x - PILE_RADIUS - 0.5, z - PILE_RADIUS - 0.5);
    assert!(!in_pile(&game));
    towers_only(&mut game, TOWER_WARNING + 0.2);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Champion(0)));

    stand(&mut game, PILE.0 + 1.0, PILE.1);
    assert!(in_pile(&game) && game.hidden_from(1, 0));
    towers_only(&mut game, PET_LOSE_TRACK - 0.2);
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Champion(0)), "not yet");
    towers_only(&mut game, 0.4);
    assert_eq!(game.towers[tower].target, None, "it has lost track");
    towers_only(&mut game, 0.5);
    let health = game.players[0].hp;
    towers_only(&mut game, 3.0);
    assert_eq!(game.players[0].hp, health);
}
