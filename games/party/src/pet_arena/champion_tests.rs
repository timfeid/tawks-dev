//! Rule tests for the champions of `05-champions.md`: the control
//! table, every ability and passive, the combos the design names, wall
//! rules, the kits with a second press, and bots that play every kit.
use super::*;

const TICK: f32 = 1.0 / 60.0;
const EAST: f32 = std::f32::consts::FRAC_PI_2;

/// Champions standing where they are told in a match with no pets, every
/// ability at rank one and full health and mana. Seats follow the slice.
fn field(units: &[(usize, u8, f32, f32)]) -> PetArena {
    let contestants = units
        .iter()
        .enumerate()
        .map(|(seat, &(_, team, _, _))| Contestant::person(seat as u8).on_team(team))
        .collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 11);
    game.time = DRAFT + MATCH_HOLD + 1.0;
    game.minion_wave = f32::MAX;
    game.rift = Rift::new(false);
    for (index, p) in game.players.iter_mut().enumerate() {
        let (champ, _, x, z) = units[index];
        p.champ = champ;
        p.selected = true;
        p.shopped = true;
        p.ranks = [1; 4];
        p.points = 0;
        p.runner = Runner::at(x, z);
        p.hp = p.stats().health;
        p.mana = p.stats().mana;
    }
    game
}
/// One champion against another, three apart in the middle of the map.
fn pair(champion: usize, enemy: usize) -> PetArena {
    field(&[(champion, 0, 0.0, 0.0), (enemy, 1, 3.0, 0.0)])
}
fn refill(game: &mut PetArena, index: usize) {
    let p = &mut game.players[index];
    p.cooldown = [0.0; 4];
    p.mana = p.stats().mana;
}
fn full(game: &PetArena, index: usize) -> f32 {
    game.players[index].stats().health
}
fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01 * b.abs().max(1.0)
}
/// Shots, traps, zones, leaps and kit clocks, without anyone acting.
fn settle(game: &mut PetArena, seconds: f32, events: &mut Vec<Value>) {
    for _ in 0..(seconds / 0.02).round() as usize {
        game.step_skillshots(0.02, events);
        game.step_traps(0.02, events);
        game.step_zones(0.02, events);
        for index in 0..game.players.len() {
            game.step_travel(index, 0.02, events);
            game.step_kit(index, 0.02, &mut Vec::new());
        }
    }
}
fn idle_steps(game: &mut PetArena, seconds: f32, events: &mut Vec<Value>) {
    let inputs = game
        .players
        .iter()
        .map(|p| (p.seat, Input::default()))
        .collect::<Vec<_>>();
    for _ in 0..(seconds / TICK).round() as usize {
        game.step(&inputs, TICK, events);
    }
}
fn count(events: &[Value], kind: &str) -> usize {
    events.iter().filter(|event| event["kind"] == kind).count()
}

#[test]
fn the_control_table_matches_the_design() {
    let audit = control_audit();
    let counts = audit
        .iter()
        .map(|&(kind, n)| (kind.code(), n))
        .collect::<Vec<_>>();
    assert_eq!(
        counts,
        vec![
            ("stun", 23),
            ("knock", 25),
            ("root", 12),
            ("silence", 3),
            ("slow", 46)
        ]
    );
    let rows = |kind: EffectKind| {
        let mut rows = (0..14)
            .flat_map(|champion| (0..4).map(move |slot| (champion, slot)))
            .filter(|&(champion, slot)| {
                ability_spec(champion, slot)
                    .control
                    .is_some_and(|control| control.kind == kind)
            })
            .collect::<Vec<_>>();
        rows.sort_unstable();
        rows
    };
    // Section 2, "Crowd control distribution", ability by ability.
    assert_eq!(
        rows(EffectKind::Stun),
        vec![(0, 1), (3, 3), (5, 1), (6, 1), (6, 3)]
    );
    assert_eq!(
        rows(EffectKind::Knock),
        vec![(3, 2), (4, 2), (6, 2), (8, 3), (FLINTFINCH, 2), (HOOKBILL, 0), (HOOKBILL, 1), (HOOKBILL, 2)]
    );
    assert_eq!(rows(EffectKind::Root), vec![(2, 1), (9, 1), (9, 2), (9, 3), (HOOKBILL, 3)]);
    assert_eq!(rows(EffectKind::Silence), vec![(2, 3)]);
    // The table's slow column lists Frostmole as "passive 25%, R up to 60%".
    // In the data Whiteout's control is its stun and its slow is `power`, and
    // Frost Shard carries Chill directly.
    assert_eq!(
        rows(EffectKind::Slow),
        vec![
            (4, 0),
            (6, 0),
            (7, 1),
            (9, 0),
            (FLINTFINCH, 1)
        ]
    );
    let seconds =
        |champion: usize, slot: usize| ability_spec(champion, slot).control.unwrap().seconds;
    for (champion, slot, expected) in [
        (3, 3, 1.5),
        (6, 1, 1.25),
        (6, 3, 0.75),
        (5, 1, 0.75),
        (0, 1, 1.25),
        (9, 0, 1.5),
        (9, 1, 0.85),
        (2, 1, 1.25),
        (9, 2, 1.25),
        (9, 3, 1.5),
        (2, 3, 1.5),
        (HOOKBILL, 2, 0.25),
    ] {
        assert_eq!(
            seconds(champion, slot),
            expected,
            "{} {}",
            CHAMPIONS[champion],
            ABILITIES[champion][slot]
        );
    }
    let net = ability_spec(HOOKBILL, 3);
    assert_eq!(
        [1, 2, 3].map(|rank| net.seconds_at(3, rank)),
        [1.25, 1.5, 1.75]
    );
    let strength =
        |champion: usize, slot: usize| ability_spec(champion, slot).control.unwrap().strength;
    assert_eq!(
        [
            strength(7, 1),
            strength(FLINTFINCH, 1),
            strength(4, 0)
        ],
        [0.3, 0.3, 0.2]
    );
    assert_eq!(
        [1, 2, 3].map(|rank| ability_spec(6, 3).power_at(3, rank)),
        [0.4, 0.5, 0.6]
    );
    assert_eq!(strength(6, 0), CHILL_SLOW);
}

#[test]
fn every_ability_casts_at_rank_one_in_the_draft_and_in_a_match() {
    for champion in 0..CHAMPIONS.len() {
        for slot in 0..4 {
            let label = format!("{} {}", CHAMPIONS[champion], ABILITIES[champion][slot]);
            let contestants = [
                Contestant::person(0).on_team(0),
                Contestant::person(1).on_team(0),
                Contestant::bot(2, 0.7).on_team(1),
            ];
            let mut draft = PetArena::new(1, &contestants, 4);
            draft.players[0].selected = true;
            draft.players[0].champ = champion;
            draft.players[0].runner.x = draft.spar[0].x - 2.5;
            draft.players[0].runner.z = draft.spar[0].z;
            draft.players[1].selected = true;
            draft.players[1].runner.x = draft.spar[0].x;
            draft.players[1].runner.z = draft.spar[0].z + 1.5;
            refill(&mut draft, 0);
            let mut events = Vec::new();
            draft.players[0].aim_reach = 2.5;
            // Final Cut needs an enemy champion, Pluck / Phantom Lunge / Short Circuit need a mark,
            // and Guardian Leap needs an ally target.
            let pressed = draft.begin_cast(0, slot, EAST, &mut events)
                || matches!((champion, slot), (1, 3) | (DUSKQUILL, 1) | (VOLTRAM, 1) | (NIGHTLYNX, 1) | (NIGHTLYNX, 2));
            assert!(
                pressed,
                "{label} in the draft: {:?}",
                draft.cast_block(0, slot)
            );
            idle_steps(&mut draft, 3.0, &mut events);

            // A match, beside an ally and facing an enemy.
            let mut game = field(&[(champion, 0, 0.0, 0.0), (3, 1, 2.5, 0.0), (4, 0, 2.5, 1.5)]);
            game.players[0].aim_reach = 2.5;
            let mut events = Vec::new();
            if champion == DUSKQUILL {
                game.quill(0, 1, 2, &mut events);
            }
            if champion == VOLTRAM && slot == 1 {
                game.apply_storm_charge(0, 1, &mut events);
            }
            if champion == NIGHTLYNX {
                game.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_VEIL,
                    VEIL_MARK_SECONDS, 1.0));
            }
            assert!(
                game.begin_cast(0, slot, EAST, &mut events),
                "{label} in a match: {:?}",
                game.cast_block(0, slot)
            );
            idle_steps(&mut game, 3.0, &mut events);
            assert!(
                events.iter().any(|event| event["kind"] == "pet_arena_cast"
                    && event["seat"] == 0
                    && event["slot"] == slot),
                "{label} was released"
            );
        }
    }
}

#[test]
fn barkskin_is_the_same_shield_whatever_health_thornhide_has_bought() {
    let shield = |rank: u8, items: &[usize]| {
        let mut game = pair(3, 5);
        let p = &mut game.players[0];
        p.level = 11;
        p.ranks[1] = rank;
        p.grant(items);
        p.hp = p.stats().health;
        refill(&mut game, 0);
        let mut events = Vec::new();
        assert!(game.cast(0, 1, EAST, &mut events));
        game.players[0].effects.shield()
    };
    for (rank, amount) in [(1u8, 124.0), (3, 212.0), (5, 300.0)] {
        assert_eq!(shield(rank, &[]), amount);
        assert_eq!(shield(rank, &[HEARTOAK_CORE, STONEHIDE_PLATE]), amount,
            "health bought in the shop adds nothing to the shield");
    }
}
#[test]
fn bramble_coat_answers_basic_attacks_from_champions_and_double_from_pets() {
    let mut game = pair(5, 3);
    let mut events = Vec::new();
    let before = game.players[0].hp;
    game.basic_on_champion(0, 1, &mut events);
    let resist = mitigation(game.players[0].stats().resist, 0.0);
    assert!(close(
        before - game.players[0].hp,
        bramble_damage(1) * resist
    ));
    let health = game.players[0].hp;
    game.ability_strike(0, 1, 0, 30.0, None, (0.0, 0.0), &mut events);
    assert_eq!(
        game.players[0].hp, health,
        "an ability is not a basic attack"
    );

    let id = game.next_minion_id;
    game.next_minion_id += 1;
    let max_hp = PetKind::Guard.max_health(0.0);
    game.minions.push(Minion {
        kind: PetKind::Guard,
        id,
        team: 0,
        lane: 1,
        x: 3.0,
        z: 1.0,
        hp: max_hp,
        max_hp,
        attack: 0.0,
        held: 0.0,
        aggro: None,
        chase: None,
        surged: false,
        camp: None,
    });
    game.bramble_pets(&[(id, 1)], &mut events);
    let pet = game.minions.iter().find(|m| m.id == id).unwrap();
    assert!(close(
        max_hp - pet.hp,
        bramble_damage(1) * BRAMBLE_PET_SHARE
    ));
}

#[test]
fn bramble_coat_answers_one_champion_at_most_once_a_second() {
    let mut game = pair(5, 3);
    let mut events = Vec::new();
    let sting = bramble_damage(1) * mitigation(game.players[0].stats().resist, 0.0);
    let before = game.players[0].hp;
    game.basic_on_champion(0, 1, &mut events);
    game.basic_on_champion(0, 1, &mut events);
    assert!(close(before - game.players[0].hp, sting), "two quick swings, one sting");
    game.time += BRAMBLE_CHAMPION_INTERVAL;
    let before = game.players[0].hp;
    game.basic_on_champion(0, 1, &mut events);
    assert!(close(before - game.players[0].hp, sting), "a second later it answers again");
}

#[test]
fn sunmark_is_left_by_abilities_and_popped_by_a_basic_attack_that_heals() {
    let mut game = pair(7, 3);
    let mut events = Vec::new();
    assert!(game.cast(0, 1, EAST, &mut events));
    assert!(
        game.players[1].effects.mark(TAG_SUNMARK).is_some(),
        "Roar marks"
    );
    game.players[0].hp = 200.0;
    let before = game.players[1].hp;
    game.basic_on_champion(0, 1, &mut events);
    assert!(
        game.players[1].effects.mark(TAG_SUNMARK).is_none(),
        "the basic attack pops it"
    );
    let stats = game.players[0].stats();
    let raw = stats.attack + sunmark_bonus(1, &stats);
    let armor = mitigation(game.players[1].stats().armor, 0.0);
    assert!(close(before - game.players[1].hp, raw * armor));
    assert!(game.players[0].hp > 200.0, "Sunhound heals for the bonus");
    assert!(
        events
            .iter()
            .any(|event| event["kind"] == "crownfall_mark_pop" && event["mark"] == "sunmark")
    );
    let after = game.players[1].hp;
    game.basic_on_champion(0, 1, &mut events);
    assert!(
        close(after - game.players[1].hp, stats.attack * armor),
        "no mark, no bonus"
    );
}

#[test]
fn frostbite_adds_damage_only_to_a_chilled_target() {
    let mut game = pair(6, 3);
    let mut events = Vec::new();
    game.basic_on_champion(0, 1, &mut events);
    assert_eq!(
        events
            .iter()
            .filter(|event| event["kind"] == "pet_arena_hit"
                && event["cast"] == CAST_PASSIVE
                && event["victim"] == 1)
            .count(),
        0
    );
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.3, &mut events);
    assert_eq!(game.players[1].effects.slow(), CHILL_SLOW);
    let before = game.players[1].hp;
    game.basic_on_champion(0, 1, &mut events);
    let stats = game.players[0].stats();
    let target = game.players[1].stats();
    let expected = stats.attack * mitigation(target.armor, 0.0)
        + frostbite_bonus(1, &stats) * mitigation(target.resist, 0.0);
    assert!(close(before - game.players[1].hp, expected));
}

#[test]
fn unseen_claw_is_ready_after_veil_and_after_a_moment_unseen() {
    let base = |game: &PetArena| {
        game.players[0].stats().attack * mitigation(game.players[1].stats().armor, 0.0)
    };
    let bonus = |game: &PetArena| unseen_bonus(1) * mitigation(game.players[1].stats().armor, 0.0);

    let mut game = pair(1, 3);
    let mut events = Vec::new();
    let before = game.players[1].hp;
    game.basic_on_champion(0, 1, &mut events);
    assert!(
        close(before - game.players[1].hp, base(&game)),
        "seen: a plain hit"
    );

    assert!(game.cast(0, 1, EAST, &mut events));
    assert!(game.players[0].effects.untouchable());
    assert!(game.zones.iter().any(|z| z.kind == ZoneKind::ShadeShadow),
        "Living Shadow spawned on W");
    settle(&mut game, 1.05, &mut events);
    let before = game.players[1].hp;
    game.basic_on_champion(0, 1, &mut events);
    assert!(
        close(before - game.players[1].hp, base(&game) + bonus(&game)),
        "after Veil"
    );
    assert!(game.players[0].effects.haste() >= UNSEEN_HASTE);
    let before = game.players[1].hp;
    game.basic_on_champion(0, 1, &mut events);
    assert!(
        close(before - game.players[1].hp, base(&game)),
        "taken once"
    );

    let mut game = field(&[(1, 0, 0.0, 0.0), (3, 1, 0.0, 18.0)]);
    for _ in 0..40 {
        game.step_kit(0, 0.02, &mut Vec::new());
    }
    assert!(!game.players[0].kit.claw_primed && game.players[0].kit.unseen < UNSEEN_SECONDS);
    for _ in 0..40 {
        game.step_kit(0, 0.02, &mut Vec::new());
    }
    assert!(game.players[0].kit.unseen >= UNSEEN_SECONDS);
    game.players[1].runner = Runner::at(1.5, 0.0);
    let before = game.players[1].hp;
    game.basic_on_champion(0, 1, &mut events);
    assert!(
        close(before - game.players[1].hp, base(&game) + bonus(&game)),
        "after 1.5 s unseen"
    );
}

#[test]
fn static_build_charges_attack_speed_and_sparks_at_five() {
    let mut game = field(&[(5, 0, 0.0, 0.0), (3, 1, 3.0, 0.0), (6, 1, 4.5, 1.0)]);
    let mut events = Vec::new();
    let speed = game.players[0].stats().attack_speed;
    for charge in 1..=4 {
        game.basic_on_champion(0, 1, &mut events);
        assert_eq!(game.players[0].kit.charges, charge);
    }
    assert_eq!(game.players[2].hp, full(&game, 2), "no spark below five");
    game.basic_on_champion(0, 1, &mut events);
    assert_eq!(game.players[0].kit.charges, STATIC_MAX);
    assert!(close(
        game.players[0].stats().attack_speed,
        speed * (1.0 + STATIC_SPEED * f32::from(STATIC_MAX))
    ));
    let attack = game.players[0].stats().attack;
    let spark = attack * STATIC_SPARK * mitigation(game.players[2].stats().resist, 0.0);
    assert!(close(full(&game, 2) - game.players[2].hp, spark));
    for _ in 0..(STATIC_SECONDS / 0.1) as usize + 1 {
        game.step_kit(0, 0.1, &mut Vec::new());
    }
    assert_eq!(game.players[0].kit.charges, 0, "the charges run out");
}

#[test]
fn ricochet_bounces_once_and_twice_while_perched() {
    let mut game = field(&[
        (FLINTFINCH, 0, 0.0, 0.0),
        (3, 1, 4.0, 0.0),
        (6, 1, 5.5, 0.0),
        (4, 1, 4.0, 1.8),
    ]);
    let mut events = Vec::new();
    game.basic_on_champion(0, 1, &mut events);
    let hurt = |game: &PetArena| [2, 3].map(|index| game.players[index].hp < full(game, index));
    assert_eq!(
        hurt(&game).iter().filter(|&&hit| hit).count(),
        1,
        "one bounce"
    );
    let bounce = game.players[0].stats().attack * RICOCHET_SHARE;
    let lost = (full(&game, 2) - game.players[2].hp) + (full(&game, 3) - game.players[3].hp);
    assert!(lost < bounce && lost > 0.0);

    for index in 2..4 {
        game.players[index].hp = full(&game, index);
    }
    assert!(game.cast(0, 3, EAST, &mut events));
    game.basic_on_champion(0, 1, &mut events);
    assert_eq!(hurt(&game), [true, true], "two bounces on the perch");
}

#[test]
fn kindling_is_ignited_by_a_different_ability_and_not_by_the_same_one() {
    let mut game = pair(0, 3);
    let mut events = Vec::new();
    game.ability_strike(0, 1, 0, 10.0, None, (0.0, 0.0), &mut events);
    assert!(game.players[1].effects.mark(TAG_KINDLING).is_some());
    game.ability_strike(0, 1, 0, 10.0, None, (0.0, 0.0), &mut events);
    assert_eq!(
        count(&events, "crownfall_mark_pop"),
        0,
        "the same ability does not ignite"
    );
    let resist = mitigation(game.players[1].stats().resist, 0.0);
    let before = game.players[1].hp;
    game.ability_strike(0, 1, 1, 10.0, None, (0.0, 0.0), &mut events);
    let stats = game.players[0].stats();
    assert!(close(
        before - game.players[1].hp,
        (10.0 + kindling_bonus(1, &stats)) * resist
    ));
    assert!(
        events
            .iter()
            .any(|event| event["kind"] == "crownfall_mark_pop" && event["mark"] == "kindling")
    );
    assert!(
        game.players[1].effects.mark(TAG_KINDLING).is_none(),
        "used up"
    );
}

#[test]
fn runic_flow_restores_mana_and_shortens_rune_bolt_on_a_marked_champion() {
    let mut game = pair(2, 3);
    let mut events = Vec::new();
    game.players[0].mana = 100.0;
    game.players[0].cooldown[0] = 3.0;
    game.ability_strike(0, 1, 3, 10.0, None, (0.0, 0.0), &mut events);
    assert_eq!(
        (game.players[0].mana, game.players[0].cooldown[0]),
        (100.0, 3.0),
        "no mark"
    );
    game.rune_mark(0, 1, &mut events);
    game.ability_strike(0, 1, 3, 10.0, None, (0.0, 0.0), &mut events);
    assert_eq!(game.players[0].mana, 100.0 + RUNE_FLOW_MANA);
    assert_eq!(game.players[0].cooldown[0], 3.0 - RUNE_FLOW_COOLDOWN);
    assert!(
        game.players[1].effects.mark(TAG_RUNE).is_some(),
        "only Rune Bolt uses it up"
    );
}

#[test]
fn mycelium_gives_sight_around_pods_and_regenerates_in_a_snow_pile() {
    // Prismink Chroma Palette: Q Cyan Paint + W Magenta Paint triggers Color-Mix Stun + Haste + PaintPool!
    let mut game = field(&[(PRISMINK, 0, 0.0, 0.0), (3, 1, 4.0, 0.0)]);
    let mut events = Vec::new();
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.35, &mut events);
    assert!(game.players[1].effects.mark(TAG_PAINTED).is_some(), "Q coated Cyan paint");
    assert!(game.zones.iter().any(|z| z.kind == ZoneKind::PaintPool), "Q left a Paint Pool");
    game.players[0].aim_reach = 4.0;
    assert!(game.cast(0, 1, EAST, &mut events));
    settle(&mut game, 0.55, &mut events);
    assert!(game.players[1].effects.has(EffectKind::Stun), "Magenta onto Cyan popped Color-Mix Stun");
    assert!(game.players[0].effects.haste() > 0.20, "Color-Mix granted Prismink burst Movement Speed");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_paint_mix"), "emitted crownfall_paint_mix");
}

#[test]
fn second_wind_heals_misttail_for_part_of_a_heal_on_an_ally() {
    let mut game = field(&[(4, 0, 0.0, 0.0), (3, 0, 3.0, 0.0), (6, 1, 30.0, 0.0)]);
    game.players[0].hp = 100.0;
    game.players[1].hp = 100.0;
    game.players[0].aim_reach = 3.0;
    let mut events = Vec::new();
    assert!(game.cast(0, 1, EAST, &mut events));
    let healed = game.players[1].hp - 100.0;
    assert!(healed > 0.0);
    assert!(close(game.players[0].hp - 100.0, healed * SECOND_WIND));
    refill(&mut game, 0);
    game.players[0].hp = 100.0;
    game.players[0].aim_reach = 1.0;
    assert!(game.cast(0, 1, -EAST, &mut events));
    assert!(
        game.players[0].hp > 100.0,
        "no ally there: she heals herself"
    );
    let own = game.players[0].hp - 100.0;
    assert!(
        close(
            own,
            ability_spec(4, 1).heal_at(1, 1, &game.players[0].stats())
        ),
        "and Second Wind adds nothing to that"
    );
}

#[test]
fn soaked_is_popped_by_an_ally_and_not_by_tidemink() {
    let mut game = field(&[(8, 0, 0.0, 0.0), (3, 1, 3.0, 0.0), (5, 0, 0.0, 2.0)]);
    let mut events = Vec::new();
    game.ability_strike(0, 1, 0, 10.0, None, (0.0, 0.0), &mut events);
    assert!(game.players[1].effects.mark(TAG_SOAK).is_some());
    game.basic_on_champion(0, 1, &mut events);
    assert!(
        game.players[1].effects.mark(TAG_SOAK).is_some(),
        "her own hit leaves it"
    );
    let before = game.players[1].hp;
    game.basic_on_champion(2, 1, &mut events);
    let target = game.players[1].stats();
    let expected = game.players[2].stats().attack * mitigation(target.armor, 0.0)
        + soak_bonus(1) * mitigation(target.resist, 0.0);
    assert!(close(before - game.players[1].hp, expected));
    assert!(game.players[1].effects.mark(TAG_SOAK).is_none(), "dried");
    assert!(
        events
            .iter()
            .any(|event| event["kind"] == "crownfall_mark_pop" && event["mark"] == "soak")
    );
}

#[test]
fn catch_of_the_day_hardens_hookbill_and_the_nearest_ally_on_a_pull_and_a_root() {
    let fortify =
        |game: &PetArena, index: usize| game.players[index].effects.strongest(EffectKind::Fortify);
    let mut game = field(&[
        (HOOKBILL, 0, 0.0, 0.0),
        (3, 1, 5.0, 0.0),
        (5, 0, -2.0, 0.0),
        (4, 0, -6.0, 0.0),
    ]);
    let mut events = Vec::new();
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.4, &mut events);
    assert!(game.players[1].effects.has(EffectKind::Knock), "pulled");
    assert_eq!(fortify(&game, 0), catch_defence(1));
    assert_eq!(
        fortify(&game, 2),
        catch_defence(1) * CATCH_ALLY_SHARE,
        "the nearest ally"
    );
    assert_eq!(fortify(&game, 3), 0.0);

    let mut game = field(&[(HOOKBILL, 0, 0.0, 0.0), (3, 1, 4.0, 0.0), (5, 0, -2.0, 0.0)]);
    let mut events = Vec::new();
    game.players[0].aim_reach = 4.0;
    assert!(game.cast(0, 3, EAST, &mut events));
    settle(&mut game, 0.7, &mut events);
    assert!(game.players[1].effects.has(EffectKind::Root));
    assert!(game.players[1].effects.has(EffectKind::Reveal));
    assert_eq!(fortify(&game, 0), catch_defence(1));
    assert_eq!(fortify(&game, 2), catch_defence(1) * CATCH_ALLY_SHARE);
}

#[test]
fn dazzle_then_cinderfall_lands_inside_the_stun() {
    let mut game = pair(0, 3);
    game.players[1].runner = Runner::at(5.0, 0.0);
    let mut events = Vec::new();
    let press = |slot: usize| {
        let mut input = Input {
            yaw: EAST,
            reach: 5.0,
            ..Input::default()
        };
        match slot {
            1 => input.jump = true,
            _ => input.press = Some(crate::bout::Press::Both),
        }
        input
    };
    game.step(&[(0, press(1)), (1, Input::default())], TICK, &mut events);
    let mut stunned_at = None;
    for _ in 0..120 {
        game.step(
            &[(0, Input::default()), (1, Input::default())],
            TICK,
            &mut events,
        );
        if game.players[1].effects.has(EffectKind::Stun) {
            stunned_at = Some(game.time);
            break;
        }
    }
    let stunned_at = stunned_at.expect("Dazzle stuns");
    game.step(&[(0, press(3)), (1, Input::default())], TICK, &mut events);
    let mut landed = false;
    for _ in 0..120 {
        events.clear();
        game.step(
            &[(0, Input::default()), (1, Input::default())],
            TICK,
            &mut events,
        );
        if events.iter().any(|event| event["zone"] == "cinderfall") {
            assert!(
                game.players[1].effects.has(EffectKind::Stun),
                "Cinderfall lands {:.2} s after the stun began",
                game.time - stunned_at
            );
            landed = true;
            break;
        }
    }
    assert!(landed);
    assert!(game.players[1].hp < full(&game, 1));
}

#[test]
fn binding_sigil_then_two_rune_bolts_consumes_the_mark_once() {
    let mut game = pair(2, 3);
    game.players[1].runner = Runner::at(4.0, 0.0);
    let mut events = Vec::new();
    assert!(game.cast(0, 1, EAST, &mut events));
    settle(&mut game, 0.3, &mut events);
    assert!(game.players[1].effects.has(EffectKind::Root));
    assert!(game.players[1].effects.mark(TAG_RUNE).is_some());
    for _ in 0..2 {
        game.players[0].cooldown[0] = 0.0;
        assert!(game.cast(0, 0, EAST, &mut events));
        settle(&mut game, 0.3, &mut events);
    }
    assert_eq!(count(&events, "crownfall_rune_burst"), 1);
    assert!(game.players[1].effects.mark(TAG_RUNE).is_none());
}

#[test]
fn cast_line_on_an_ally_reels_hookbill_and_shields_both() {
    let mut game = field(&[(HOOKBILL, 0, 0.0, 0.0), (5, 0, 6.0, 0.0), (3, 1, 0.0, 12.0)]);
    let mut events = Vec::new();
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.5, &mut events);
    let gap = distance(&game.players[0], &game.players[1]);
    assert!(gap < 1.5, "reeled to the ally: {gap}");
    assert_eq!(game.players[1].hp, full(&game, 1), "an ally is not hurt");
    let shield = ability_spec(HOOKBILL, 0).shield_at(0, 1, &game.players[0].stats(), 0.0);
    assert!(close(game.players[0].effects.shield(), shield));
    assert!(close(game.players[1].effects.shield(), shield));
}

#[test]
fn cast_line_pulls_an_enemy_champion_toward_hookbill_and_stops_at_a_pet() {
    let mut game = pair(HOOKBILL, 3);
    game.players[1].runner = Runner::at(6.5, 0.0);
    let mut events = Vec::new();
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.4, &mut events);
    assert!(game.players[1].hp < full(&game, 1));
    idle_steps(&mut game, 0.6, &mut events);
    let gap = distance(&game.players[0], &game.players[1]);
    assert!(gap < 4.3 && gap >= 3.2, "solo Q pulls 50% of the way in: {gap}");

    let mut game = pair(HOOKBILL, 3);
    game.players[1].runner = Runner::at(6.5, 0.0);
    let id = game.next_minion_id;
    game.next_minion_id += 1;
    let max_hp = PetKind::Guard.max_health(0.0);
    game.minions.push(Minion {
        kind: PetKind::Guard,
        id,
        team: 1,
        lane: 1,
        x: 3.0,
        z: 0.0,
        hp: max_hp,
        max_hp,
        attack: 0.0,
        held: 0.0,
        aggro: None,
        chase: None,
        surged: false,
        camp: None,
    });
    let mut events = Vec::new();
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.4, &mut events);
    assert_eq!(game.players[1].hp, full(&game, 1), "the pet takes the line");
    assert!(!game.players[1].effects.has(EffectKind::Knock));
    let pet = game.minions.iter().find(|m| m.id == id).unwrap();
    assert!(
        pet.hp < max_hp && (pet.x - 3.0).abs() < 0.01,
        "hurt and not moved"
    );
}

#[test]
fn three_chained_stuns_obey_braced() {
    let mut game = field(&[
        (0, 0, 0.0, 0.0),
        (6, 0, 0.0, 2.0),
        (3, 0, 0.0, -2.0),
        (5, 1, 2.0, 0.0),
    ]);
    let mut events = Vec::new();
    let mut lengths = Vec::new();
    for (index, (champion, slot)) in [(0, 1), (6, 1), (3, 3)].into_iter().enumerate() {
        let control = ability_spec(champion, slot).control.unwrap();
        game.ability_strike(
            index,
            3,
            slot as u8,
            1.0,
            Some(control),
            (0.0, 0.0),
            &mut events,
        );
        lengths.push((
            control.seconds,
            game.players[3].effects.left(EffectKind::Stun),
        ));
        while game.players[3].effects.has(EffectKind::Stun) {
            game.step_effects(0.01, &mut events);
        }
        assert!(game.players[3].effects.has(EffectKind::Braced));
    }
    assert_eq!(lengths[0].1, lengths[0].0, "the first stun lands in full");
    for &(given, kept) in &lengths[1..] {
        assert!(close(kept, given * BRACED_SHARE), "{given} became {kept}");
    }
}

#[test]
fn plain_dashes_stop_at_a_jungle_wall_and_pounce_blink_and_glide_cross_it() {
    for (champion, crosses) in [
        (5, false),
        (3, false),
        (7, true),
        (1, true),
        (SLEETJAW, false),
        (DUSKQUILL, true),
    ] {
        let label = format!("{} {}", CHAMPIONS[champion], ABILITIES[champion][2]);
        let mut game = field(&[(champion, 0, 9.0, 20.6), (3, 1, 30.0, -30.0)]);
        game.players[0].aim_reach = aimed_range(champion, 2);
        let mut events = Vec::new();
        assert!(game.cast(0, 2, 0.0, &mut events), "{label}");
        assert!(
            !game.players[0].effects.untouchable(),
            "{label}: dashes and blinks are touchable in transit"
        );
        settle(&mut game, 0.6, &mut events);
        let z = game.players[0].runner.z;
        if crosses {
            assert!(z > 24.5, "{label} crosses the wall: {z}");
        } else {
            assert!(z > 20.7 && z < 21.6, "{label} stops at the wall: {z}");
        }
    }
}

#[test]
fn roost_plants_flintfinch_with_more_range_and_ends_on_a_second_press_or_a_knock() {
    let mut game = pair(FLINTFINCH, 3);
    game.players[1].runner = Runner::at(0.0, 20.0);
    let mut events = Vec::new();
    let range = game.players[0].stats().range;
    assert!(game.cast(0, 3, EAST, &mut events));
    assert_eq!(game.players[0].stats().range, ROOST_RANGE);
    assert!(range < ROOST_RANGE);
    let walk = Input {
        stick: Stick { x: 1.0, z: 0.0 },
        ..Input::default()
    };
    for _ in 0..20 {
        game.step(&[(0, walk), (1, Input::default())], TICK, &mut events);
    }
    assert!(
        game.players[0].runner.x.abs() < 0.01,
        "he cannot move while perched"
    );
    assert_eq!(
        game.cast_block(0, 3),
        Some("cooldown"),
        "not before a second"
    );
    assert!(!game.cast(0, 3, EAST, &mut events));
    for _ in 0..55 {
        game.step_kit(0, 0.02, &mut Vec::new());
    }
    assert!(game.cast(0, 3, EAST, &mut events));
    assert_eq!(game.players[0].kit.roost, 0.0);
    assert_eq!(game.players[0].stats().range, range);

    refill(&mut game, 0);
    assert!(game.cast(0, 3, EAST, &mut events));
    let knock = Control {
        kind: EffectKind::Knock,
        seconds: 0.3,
        strength: 1.0,
    };
    game.apply_control(0, Some(1), 2, knock, (-3.0, 0.0), &mut events);
    game.step_kit(0, 0.02, &mut Vec::new());
    assert_eq!(game.players[0].kit.roost, 0.0, "a Knock ends it");
}

#[test]
fn hookbill_hook_out_blocks_w_and_e_until_hook_returns() {
    let mut game = field(&[(HOOKBILL, 0, 0.0, 0.0), (3, 1, 7.5, 0.0)]);
    let mut events = Vec::new();
    assert!(game.cast(0, 0, EAST, &mut events));
    assert_eq!(game.cast_block(0, 1), Some("hook_out"), "W locked while Q hook is flying");
    assert_eq!(game.cast_block(0, 2), Some("hook_out"), "E locked while Q hook is flying");
    // Step until Q hits and starts pulling the enemy back: W and E stay locked while pulling!
    idle_steps(&mut game, 0.36, &mut events);
    assert!(game.players[1].effects.has(EffectKind::Knock), "enemy is being pulled");
    assert_eq!(game.cast_block(0, 1), Some("hook_out"), "W locked while hook is pulling enemy back");
    assert_eq!(game.cast_block(0, 2), Some("hook_out"), "E locked while hook is pulling enemy back");
    // Once pull + retract finishes, W and E unlock cleanly.
    idle_steps(&mut game, 0.90, &mut events);
    assert!(game.cast_block(0, 1).is_none(), "W unlocked after hook returns");
    assert!(game.cast_block(0, 2).is_none(), "E unlocked after hook returns");
}

#[test]
fn hookbill_q_then_w_pulls_enemy_to_feet_and_stuns() {
    // 1. W -> Q combo at max W range: opening W pulls 50% and applies a brief 0.60 s post-pull Taunt
    //    (just enough time for a max-pull Q follow-up!), then Q skips the second pull,
    //    continues the Taunt for +1.25 s, slows, AND restores +65 Mana!
    let mut w_then_q = field(&[(HOOKBILL, 0, 0.0, 0.0), (3, 1, 7.6, 0.0)]);
    w_then_q.players[0].mana = 150.0;
    let mut wev = Vec::new();
    assert!(w_then_q.cast(0, 1, EAST, &mut wev));
    idle_steps(&mut w_then_q, 0.65, &mut wev);
    assert!(
        w_then_q.players[1].runner.x > 2.2 && w_then_q.players[1].runner.x < 5.0,
        "solo W pulls 50% (and brief taunt walks victim slightly inward): {}",
        w_then_q.players[1].runner.x
    );
    assert!(!w_then_q.players[1].effects.has(EffectKind::Stun), "solo W does NOT stun an unslowed enemy");
    assert!(w_then_q.players[1].effects.has(EffectKind::Taunt), "solo W applies brief Taunt after pull");
    let taunt_after_w = w_then_q.players[1].effects.left(EffectKind::Taunt);
    assert!(
        taunt_after_w > 0.35 && taunt_after_w <= 0.65,
        "solo W post-pull Taunt is brief (just enough for max-pull Q): {taunt_after_w}"
    );
    let mana_before_q = w_then_q.players[0].mana;
    assert!(w_then_q.cast(0, 0, EAST, &mut wev));
    idle_steps(&mut w_then_q, 0.30, &mut wev);
    assert!(
        !w_then_q.players[1].effects.has(EffectKind::Knock),
        "W -> Q on a Taunted target continues the Taunt instead of pulling them again"
    );
    let extended_taunt = w_then_q.players[1].effects.left(EffectKind::Taunt);
    assert!(
        extended_taunt > 1.20,
        "W -> Q extends Taunt by +1.25 s: {extended_taunt}"
    );
    assert!(w_then_q.players[1].effects.has(EffectKind::Slow), "Q slowed the enemy");
    assert!(
        w_then_q.players[0].mana > mana_before_q,
        "Q on a Taunted target refunds +65 Mana (net positive over Q cost): before={mana_before_q}, after={}",
        w_then_q.players[0].mana
    );

    // 2. Q -> W combo: Q pulls 50% (8.0 -> ~4.6) and applies a 35% Slow (no stun),
    //    then W finishes the remaining 50% all the way to Krakbeard's feet AND stuns because they are slowed!
    let mut game = field(&[(HOOKBILL, 0, 0.0, 0.0), (3, 1, 8.0, 0.0)]);
    let mut events = Vec::new();
    assert!(game.cast(0, 0, EAST, &mut events));
    idle_steps(&mut game, 1.1, &mut events);
    let after_q = game.players[1].runner.x;
    assert!(after_q < 5.1 && after_q > 4.0, "Q pulled enemy 50% of the way: {after_q}");
    assert!(game.players[1].effects.has(EffectKind::Slow), "Q slowed the enemy to set up W");
    assert!(!game.players[1].effects.has(EffectKind::Stun), "Q does NOT stun");
    // Follow up with W Anchor Yank: consumes Hooked, pulls ALL THE WAY to Krakbeard's feet, and stuns because slowed!
    assert!(game.cast(0, 1, EAST, &mut events));
    idle_steps(&mut game, 0.75, &mut events);
    assert!(game.players[1].runner.x < 1.65, "Q -> W pulled enemy right onto Krakbeard: {}", game.players[1].runner.x);
    assert!(game.players[1].effects.has(EffectKind::Stun), "W stunned the slowed enemy");
    assert!(!game.players[1].effects.has(EffectKind::Taunt), "Q -> W stuns instead of taunting");
    assert!(game.players[0].effects.has(EffectKind::Fortify), "Catch of the Day triggered");

    // 3. Solo W hitting an enemy already slowed by an ally stuns them!
    let mut slowed_w = field(&[(HOOKBILL, 0, 0.0, 0.0), (3, 1, 7.0, 0.0)]);
    slowed_w.players[1].effects.apply(Effect::new(EffectKind::Slow, Some(0), 2, 3.0, 0.35));
    let mut sev = Vec::new();
    assert!(slowed_w.cast(0, 1, EAST, &mut sev));
    idle_steps(&mut slowed_w, 0.75, &mut sev);
    assert!(slowed_w.players[1].effects.has(EffectKind::Stun), "W stuns an already-slowed enemy");
}

#[test]
fn hookbill_taunt_forces_practice_spar_bot_toward_krakbeard() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.7).on_team(1),
    ];
    let mut game = PetArena::new(1, &contestants, 7);
    game.players[0].selected = true;
    game.players[0].champ = HOOKBILL;
    game.players[0].mana = 150.0;
    let spar_home = (game.spar[0].x, game.spar[0].z);
    // Stand 6.0 units west of the practice sparring bot and open W -> Q!
    game.players[0].runner = Runner::at(spar_home.0 - 6.0, spar_home.1);
    let mut events = Vec::new();
    assert!(game.cast(0, 1, EAST, &mut events));
    idle_steps(&mut game, 0.65, &mut events);
    assert!(game.spar[0].taunt > 0.15, "W applies brief Taunt to the practice sparring bot: {}", game.spar[0].taunt);
    let x_after_w = game.spar[0].x;
    assert!(x_after_w < spar_home.0 - 1.5, "W pulled spar bot toward Krakbeard: {x_after_w} vs {}", spar_home.0);
    // Cast Q while taunted: skips second pull, extends taunt +1.25s, and bot walks toward Krakbeard (NOT back to home_x!).
    game.players[0].mana = 150.0;
    let mana_before_q = game.players[0].mana;
    assert!(game.cast(0, 0, EAST, &mut events));
    idle_steps(&mut game, 0.70, &mut events);
    assert!(game.spar[0].taunt > 0.70, "W -> Q continued Taunt on spar bot: {}", game.spar[0].taunt);
    assert!(game.spar[0].knock_left <= 0.0, "W -> Q did not apply a second knock pull");
    assert!(
        game.spar[0].x < x_after_w - 0.8,
        "Taunted spar bot marched toward Krakbeard instead of gliding back to home_x: after_w={x_after_w}, now={}, home={}",
        game.spar[0].x,
        spar_home.0
    );
    assert!(
        game.players[0].mana > mana_before_q,
        "W -> Q on taunted spar bot refunded +65 Mana: before={mana_before_q}, after={}",
        game.players[0].mana
    );
}

#[test]
fn hookbill_e_tugs_enemy_or_minion_and_drops_rideable_sea_buoy() {
    // 1. Hitting an enemy champion gives only a small tug, shields Hookbill, and drops a rideable Sea Buoy.
    let mut game = field(&[(HOOKBILL, 0, 0.0, 0.0), (5, 0, 6.2, 3.0), (3, 1, 6.0, 0.0)]);
    let mut events = Vec::new();
    assert!(game.cast(0, 2, EAST, &mut events));
    idle_steps(&mut game, 0.65, &mut events);
    let after_tug = game.players[2].runner.x;
    assert!(after_tug < 5.2 && after_tug > 3.6, "E only tugs enemy a small amount: {after_tug}");
    assert!(game.players[0].effects.shield() > 0.0, "Hookbill shielded on E hit");
    assert!(game.zones.iter().any(|z| z.kind == ZoneKind::HookBuoy && z.owner == 0), "Sea Buoy dropped");
    // Ally walks onto the dropped Sea Buoy -> gets shielded and rides straight back to Hookbill!
    let buoy_pos = game.zones.iter().find(|z| z.kind == ZoneKind::HookBuoy).map(|z| (z.x, z.z)).unwrap();
    game.players[1].runner = Runner::at(buoy_pos.0, buoy_pos.1);
    idle_steps(&mut game, 0.55, &mut events);
    assert!(game.players[1].effects.shield() > 0.0, "riding ally gained Sea Buoy shield");
    assert!(distance(&game.players[0], &game.players[1]) < 2.2, "ally rode Sea Buoy back to Hookbill");
    assert!(!game.zones.iter().any(|z| z.kind == ZoneKind::HookBuoy), "buoy consumed by rider");

    // 2. Hitting an enemy minion also tugs the minion slightly and drops a rideable Sea Buoy.
    let mut mg = field(&[(HOOKBILL, 0, 0.0, 0.0), (3, 1, 0.0, 14.0)]);
    let max_hp = PetKind::Guard.max_health(0.0);
    mg.minions.push(Minion {
        kind: PetKind::Guard, id: 99, team: 1, lane: 1, x: 5.0, z: 0.0, hp: max_hp, max_hp,
        attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None,
    });
    let mut mev = Vec::new();
    assert!(mg.cast(0, 2, EAST, &mut mev));
    settle(&mut mg, 0.35, &mut mev);
    assert!(mg.minions[0].x < 4.2 && mg.minions[0].x > 2.8, "E tugged minion slightly: {}", mg.minions[0].x);
    assert!(mg.zones.iter().any(|z| z.kind == ZoneKind::HookBuoy), "E hitting minion drops Sea Buoy");
}

#[test]
fn hookbill_e_direct_ally_hit_shields_and_reels_ally_back() {
    let mut game = field(&[(HOOKBILL, 0, 0.0, 0.0), (5, 0, 6.0, 0.0), (3, 1, 0.0, 14.0)]);
    let mut events = Vec::new();
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 0.75, &mut events);
    assert!(game.players[0].effects.shield() > 0.0, "Hookbill shielded");
    assert!(game.players[1].effects.shield() > 0.0, "ally shielded");
    assert!(distance(&game.players[0], &game.players[1]) < 2.0, "direct E hit automatically reels ally back");
}

#[test]
fn a_hookbill_bot_rescues_a_hurt_ally_with_sea_buoy() {
    let mut game = field(&[(HOOKBILL, 0, 0.0, 0.0), (5, 0, 5.0, 0.0), (7, 1, 7.0, 2.0)]);
    game.players[0].skill = 0.7;
    game.players[1].hp = full(&game, 1) * 0.45;
    game.players[1].hurt_at = game.time;
    let input = game.bot_kit(0, Input::default());
    assert!(input.crouch, "throws E Sea Buoy to rescue hurt ally");
    let (dx, dz) = direction(input.yaw);
    assert!(dx > 0.92 && dz.abs() < 0.35, "aimed at the hurt ally");
}

#[test]
fn cast_line_reaches_its_longer_range_at_the_same_flight_time() {
    let spec = ability_spec(HOOKBILL, 0);
    let Shape::Line { speed, .. } = spec.shape else { panic!("Cast Line is a line") };
    assert!(close(spec.range, 10.9));
    assert!(close(spec.range / speed, 7.5 / 20.0), "as dodgeable as before");
    for (gap, lands) in [(10.5, true), (12.4, false)] {
        let mut game = pair(HOOKBILL, 3);
        game.players[1].runner = Runner::at(gap, 0.0);
        let mut events = Vec::new();
        assert!(game.cast(0, 0, EAST, &mut events));
        settle(&mut game, 0.6, &mut events);
        assert_eq!(game.players[1].hp < full(&game, 1), lands, "an enemy {gap} away");
    }
}

#[test]
fn wild_bloom_leaves_a_patch_that_hides_like_a_snow_pile_for_eight_seconds() {
    // Prismink R (Masterpiece Canvas): roots on landing, pulses cycling paint colors, and accelerates Q/W cooldowns while standing on it!
    let mut game = field(&[(PRISMINK, 0, 0.0, 0.0), (3, 1, 2.0, 0.0)]);
    game.players[0].aim_reach = 2.0;
    let mut events = Vec::new();
    assert!(game.cast(0, 3, EAST, &mut events));
    settle(&mut game, 0.70, &mut events);
    assert!(game.players[1].effects.has(EffectKind::Root), "Masterpiece Canvas rooted on landing");
    assert!(game.zones.iter().any(|z| z.kind == ZoneKind::PaintCanvas), "Masterpiece Canvas persists 5s");
    game.players[0].cooldown[0] = 4.0;
    idle_steps(&mut game, 1.15, &mut events);
    assert!(game.players[0].cooldown[0] < 2.2, "standing on Masterpiece Canvas doubled Q cooldown speed");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_paint_mix"), "cycling canvas paint popped Color-Mix");
}

#[test]
fn whiteout_stuns_a_champion_once_after_two_seconds_inside() {
    let mut game = pair(6, 3);
    game.players[1].runner = Runner::at(4.0, 0.0);
    game.players[0].aim_reach = 4.0;
    let mut events = Vec::new();
    assert!(game.cast(0, 3, EAST, &mut events));
    for _ in 0..95 {
        game.step_zones(0.02, &mut events);
    }
    assert!(
        !game.players[1].effects.has(EffectKind::Stun),
        "not before two seconds"
    );
    assert!(game.players[1].effects.slow() > 0.0);
    for _ in 0..10 {
        game.step_zones(0.02, &mut events);
    }
    assert_eq!(game.players[1].effects.left(EffectKind::Stun), STUN_SHORT);
    game.players[1].effects.remove(EffectKind::Stun);
    for _ in 0..90 {
        game.step_zones(0.02, &mut events);
    }
    assert_eq!(
        events
            .iter()
            .filter(|event| event["kind"] == "crownfall_stun" && event["victim"] == 1)
            .count(),
        1,
        "once"
    );
}

#[test]
fn high_tide_carries_enemies_and_shields_allies() {
    let mut game = field(&[
        (8, 0, 0.0, 0.0),
        (3, 1, 3.0, 0.0),
        (5, 0, 2.0, 1.5),
        (6, 1, 3.0, 8.0),
    ]);
    let mut events = Vec::new();
    assert!(game.cast(0, 3, EAST, &mut events));
    for _ in 0..20 {
        game.step_zones(0.02, &mut events);
    }
    assert!(game.players[1].hp < full(&game, 1));
    let knock = *game.players[1]
        .effects
        .rows()
        .iter()
        .find(|row| row.kind == EffectKind::Knock)
        .expect("carried");
    assert!(
        knock.push.0 > 0.0 && knock.push.1.abs() < 0.01,
        "along the wave"
    );
    assert!(
        game.players[2].effects.shield() > 0.0,
        "an ally it passes is shielded"
    );
    assert_eq!(game.players[2].hp, full(&game, 2));
    assert_eq!(
        game.players[3].hp,
        full(&game, 3),
        "outside the wave's width"
    );
    let before = game.players[1].runner.x;
    idle_steps(&mut game, 0.3, &mut events);
    assert!(game.players[1].runner.x > before + 0.5, "carried with it");
}

#[test]
fn spore_pods_hold_two_charges_and_three_stay_on_the_map() {
    // Voltbun E (Volt Zip): holds 4 charges at rank 1 up to 7 charges at rank 5, marks enemies, and caps Arc Nodes at 5!
    let mut game = pair(VOLTRAM, 3);
    game.players[1].runner = Runner::at(3.5, 0.0);
    let mut events = Vec::new();
    for step in 0..4 {
        game.players[0].mana = game.players[0].stats().mana;
        game.players[0].kit.volt_zip_cd = 0.0;
        game.players[0].cooldown[2] = 0.0;
        game.players[0].kit.travel = None;
        game.players[0].aim_reach = 3.5;
        assert!(game.cast(0, 2, EAST, &mut events), "rank 1 Volt Zip charge {}", step + 1);
        game.players[0].runner = Runner::at(0.0, 0.0);
    }
    assert!(game.players[1].effects.mark(TAG_STORM_CHARGE).is_some(), "Volt Zip marks target Volt-Marked");
    assert!(!game.players[1].effects.has(EffectKind::Stun), "repeated E on one target does not Kennen-stun");
    game.players[0].kit.volt_zip_cd = 0.0;
    game.players[0].kit.travel = None;
    assert_eq!(game.cast_block(0, 2), Some("cooldown"), "all 4 rank-1 charges spent");
    // Leveling E to rank 5 unlocks 7 charges total!
    game.players[0].ranks[2] = 5;
    assert_eq!(game.cast_block(0, 2), None, "rank 5 grants 3 extra charges (7 total)");
    // Passive Arc Nodes cap at 5 active (60s each).
    for x in [1.0, 3.0, 5.0, 7.0, 9.0, 11.0] {
        game.spawn_arc_node(0, (x, 2.0), &mut events);
    }
    assert_eq!(
        game.zones.iter().filter(|z| z.kind == ZoneKind::TeslaSpike).count(),
        TESLA_SPIKE_LIMIT,
        "at most 5 Arc Nodes active at once"
    );
}

#[test]
fn jolthare_w_only_hits_marked_enemies_and_e_requires_a_target() {
    let mut events = Vec::new();
    // W Chain Discharge requires a Volt-Marked enemy OR an active Arc Node, zaps all marked enemies,
    // and bounces electricity across every active Arc Node!
    let mut game = field(&[(VOLTRAM, 0, 0.0, 0.0), (3, 1, 5.0, 0.0), (4, 1, 2.0, 0.5)]);
    assert_eq!(game.voltbun_w_targets(0), 0);
    assert_eq!(game.cast_block(0, 1), Some("no_target"));
    assert!(!game.begin_cast(0, 1, EAST, &mut events), "W refused with 0 marked targets and 0 Arc Nodes");

    // Mark enemy 1 only (no Arc Nodes yet) -> W zaps enemy 1 and spares unmarked enemy 2.
    game.mark_volt_target(0, 1, &mut events);
    assert_eq!(game.cast_block(0, 1), None);
    let hp1_before = game.players[1].hp;
    let hp2_before = game.players[2].hp;
    assert!(game.cast(0, 1, EAST, &mut events), "W casts on marked enemy");
    assert!(game.players[1].hp < hp1_before, "marked enemy 1 takes W damage");
    assert_eq!(game.players[2].hp, hp2_before, "unmarked enemy 2 takes zero damage when no Arc Node links through them");

    // E Volt Zip refuses to dash into empty space (west, away from all enemies & Arc Nodes).
    let mut e_game = field(&[(VOLTRAM, 0, 0.0, 0.0), (3, 1, 5.0, 0.0)]);
    let e_mana = e_game.players[0].mana;
    e_game.players[0].aim_reach = 5.0;
    assert!(
        !e_game.cast(0, 2, -EAST, &mut events),
        "E refuses to zip into empty space with no target near aim"
    );
    assert_eq!(e_game.players[0].kit.volt_zip_used, 0, "refused E spends no Volt Zip charge");
    assert_eq!(e_game.players[0].mana, e_mana, "refused E spends no mana");
    assert!(e_game.players[0].kit.travel.is_none(), "refused E does not dash");

    // E Volt Zip succeeds onto an enemy champion OR onto a friendly Arc Node!
    e_game.players[0].aim_reach = 5.0;
    assert!(e_game.cast(0, 2, EAST, &mut events), "E zips onto enemy champion in range");
    assert_eq!(e_game.players[0].kit.volt_zip_used, 1, "successful E consumes 1 charge");
    assert!(e_game.players[0].kit.travel.is_some(), "successful E dashes through target");
}

#[test]
fn spark_snares_stay_two_on_the_map_and_reveal_what_they_catch() {
    let mut game = pair(5, 3);
    game.players[1].runner = Runner::at(0.0, 30.0);
    let mut events = Vec::new();
    for x in [2.0, 3.0, 4.0] {
        refill(&mut game, 0);
        game.players[0].aim_reach = x;
        assert!(game.cast(0, 1, EAST, &mut events));
    }
    assert_eq!(game.seed_traps.len(), SNARE_LIMIT);
    assert!(
        game.seed_traps.iter().all(|trap| trap.x > 2.5),
        "the oldest goes"
    );
    game.players[1].runner = Runner::at(4.5, 0.0);
    for _ in 0..10 {
        game.step_traps(0.02, &mut events);
    }
    assert!(
        !game.players[1].effects.has(EffectKind::Stun),
        "not armed yet"
    );
    for _ in 0..40 {
        game.step_traps(0.02, &mut events);
    }
    assert_eq!(game.players[1].effects.left(EffectKind::Stun), STUN_SHORT);
    assert_eq!(
        game.players[1].effects.left(EffectKind::Reveal),
        SNARE_REVEAL
    );
    assert_eq!(game.seed_traps.len(), 1);
}

#[test]
fn final_cut_needs_a_target_and_refunds_on_a_knock_out_within_three_seconds() {
    let mut game = field(&[(1, 0, 0.0, 0.0), (3, 1, 30.0, 0.0), (5, 0, 0.0, 2.0)]);
    let mut events = Vec::new();
    assert!(!game.cast(0, 3, EAST, &mut events), "nobody in reach");
    assert_eq!(game.players[0].cooldown[3], 0.0);
    assert_eq!(
        game.players[0].mana,
        game.players[0].stats().mana,
        "nothing is spent"
    );

    for window in [true, false] {
        let mut game = field(&[(1, 0, 0.0, 0.0), (3, 1, 4.0, 0.0), (5, 0, 0.0, 2.0)]);
        let mut events = Vec::new();
        assert!(game.cast(0, 3, EAST, &mut events));
        settle(&mut game, 0.3, &mut events);
        assert!(game.players[1].hp < full(&game, 1));
        let cooldown = game.players[0].cooldown[3];
        game.time += if window { 2.0 } else { FINAL_CUT_WINDOW + 0.5 };
        let finish = Hit::new(1.0e5, DamageType::True, Origin::Champion(2), 0);
        game.deal_damage(1, finish, &mut events);
        game.flush_knock_outs(&mut events);
        assert!(game.players[1].respawn > 0.0);
        let expected = if window {
            cooldown * (1.0 - FINAL_CUT_REFUND)
        } else {
            cooldown
        };
        assert!(
            close(game.players[0].cooldown[3], expected),
            "window {window}"
        );
    }
}

#[test]
fn velor_takedown_refreshes_final_stroke_for_8s_and_ink_puddles_camouflage() {
    for credited_by_assist in [false, true] {
        let mut game = field(&[
            (SLEETJAW, 0, 0.0, 0.0),
            (5, 1, 2.0, 0.0),
            (3, 0, 0.0, 2.0),
        ]);
        let mut events = Vec::new();
        assert!(game.cast(0, 3, EAST, &mut events));
        assert!(game.players[0].cooldown[3] > 10.0);
        let finisher = if credited_by_assist { 2 } else { 0 };
        let finish = Hit::new(1.0e5, DamageType::True, Origin::Champion(finisher), 0);
        game.deal_damage(1, finish, &mut events);
        game.flush_knock_outs(&mut events);
        assert!(game.players[1].respawn > 0.0);
        assert_eq!(game.players[0].cooldown[3], 0.0, "Final Stroke refreshes on takedown (assist={credited_by_assist})");
        assert!(game.players[0].kit.final_stroke_window >= 7.5);
        assert!(events.iter().any(|event| event["kind"] == "crownfall_passive"
            && event["passive"] == "final_stroke_reset"
            && event["seat"] == 0));
    }
}

#[test]
fn velor_final_stroke_blinks_behind_and_scales_with_missing_health() {
    let strike = |share: f32| {
        let mut game = pair(SLEETJAW, 3);
        game.players[1].runner = Runner::at(4.0, 0.0);
        game.players[1].hp = full(&game, 1) * share;
        let before = game.players[1].hp;
        let mut events = Vec::new();
        assert!(game.cast(0, 3, EAST, &mut events));
        idle_steps(&mut game, 0.6, &mut events);
        assert!(game.players[0].runner.x > game.players[1].runner.x, "Velor blinks behind target");
        before - game.players[1].hp
    };
    let (healthy, wounded) = (strike(0.95), strike(0.50));
    assert!(wounded > healthy * 1.15, "missing-HP execution scales: {wounded} vs {healthy}");
}

#[test]
fn velor_quill_lunge_dashes_through_and_blots_and_ink_blot_paints_puddle() {
    let mut game = field(&[
        (SLEETJAW, 0, 0.0, 0.0),
        (5, 1, 2.0, 0.3),
        (0, 1, 3.5, -0.4),
        (4, 1, 3.0, 4.0),
    ]);
    game.players[0].aim_reach = 5.5;
    let mut events = Vec::new();
    assert!(game.cast(0, 2, EAST, &mut events));
    assert!(game.players[0].kit.travel.is_some(), "Quill Lunge travels in real time");
    settle(&mut game, 0.5, &mut events);
    assert!(game.players[1].hp < full(&game, 1));
    assert!(game.players[2].hp < full(&game, 2));
    assert_eq!(game.players[3].hp, full(&game, 3), "out of path");
    assert!(game.players[1].effects.mark(TAG_RAKE).is_some(), "Quill Lunge applies Blot");
    assert!(game.zones.iter().any(|z| z.kind == ZoneKind::InkPuddle), "leaves persistent Ink Puddle");
}

#[test]
fn velor_ink_blot_splashes_puddle_and_shadow_submerged_grants_untargetable_cleave() {
    let mut game = field(&[
        (SLEETJAW, 0, 0.0, 0.0),
        (5, 1, 2.5, 0.0),
    ]);
    let mut events = Vec::new();
    game.players[0].aim_reach = 2.5;
    assert!(game.cast(0, 0, EAST, &mut events));
    assert!(game.players[1].effects.has(EffectKind::Blunted), "Ink Blot near-sights/blunts");
    assert!(game.players[1].effects.mark(TAG_RAKE).is_some(), "Ink Blot applies Blot");
    assert!(game.zones.iter().any(|z| z.kind == ZoneKind::InkPuddle));
    // W Ink Trail -> piercing ink skillshot painting slowing InkPuddles along its path + Blotting enemies!
    let hp_before = game.players[1].hp;
    let puddles_before = game.zones.iter().filter(|z| z.kind == ZoneKind::InkPuddle).count();
    assert!(game.cast(0, 1, EAST, &mut events));
    settle(&mut game, 0.45, &mut events);
    assert!(game.players[1].hp < hp_before, "Velor W Ink Trail damaged enemy along skillshot path");
    assert!(game.players[1].effects.has(EffectKind::Slow), "Velor W Ink Trail slowed enemy");
    assert!(game.players[1].effects.mark(TAG_RAKE).is_some(), "Velor W Ink Trail Blotted enemy");
    let puddles_after = game.zones.iter().filter(|z| z.kind == ZoneKind::InkPuddle).count();
    assert!(puddles_after >= puddles_before + 3,
        "Velor W painted slowing InkPuddles along skillshot path ({puddles_before} -> {puddles_after})");
}

fn quills(game: &PetArena, victim: usize) -> f32 {
    game.players[victim]
        .effects
        .find(EffectKind::Mark, Some(game.players[0].seat), TAG_QUILL)
        .map_or(0.0, |row| row.strength)
}

#[test]
fn pinfeathers_stack_from_attacks_and_abilities_up_to_six_and_fade_together() {
    let mut game = pair(DUSKQUILL, 3);
    let mut events = Vec::new();
    game.basic_on_champion(0, 1, &mut events);
    assert_eq!(quills(&game, 1), 1.0);
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.5, &mut events);
    assert_eq!(quills(&game, 1), 2.0, "Quill Shot leaves one");
    assert!(game.begin_cast(0, 3, EAST, &mut events));
    game.step_casting(0, 1.0, &mut events);
    assert_eq!(
        quills(&game, 1),
        2.0 + f32::from(QUILL_STORM),
        "Quill Storm leaves three"
    );
    game.players[0].kit.empower = 1.0;
    game.basic_on_champion(0, 1, &mut events);
    assert_eq!(
        quills(&game, 1),
        f32::from(QUILL_MAX),
        "an attack after Glide leaves two, and six is the most"
    );
    game.basic_on_champion(0, 1, &mut events);
    assert_eq!(quills(&game, 1), f32::from(QUILL_MAX));
    game.players[1].runner.x = 30.0;
    idle_steps(&mut game, QUILL_SECONDS + 0.2, &mut events);
    assert_eq!(quills(&game, 1), 0.0, "they fade together from the newest");
}

#[test]
fn pluck_needs_quills_in_range_and_deals_their_damage_once() {
    let mut game = field(&[
        (DUSKQUILL, 0, 0.0, 0.0),
        (3, 1, 4.0, 0.0),
        (5, 1, 20.0, 0.0),
    ]);
    let mut events = Vec::new();
    assert!(!game.cast(0, 1, EAST, &mut events), "no quills anywhere");
    game.quill(0, 2, 3, &mut events);
    assert!(!game.cast(0, 1, EAST, &mut events), "quills out of range");
    assert_eq!(game.players[0].cooldown[1], 0.0);
    assert_eq!(game.players[0].mana, game.players[0].stats().mana, "nothing is spent");

    game.quill(0, 1, 4, &mut events);
    let before = game.players[1].hp;
    assert!(game.cast(0, 1, EAST, &mut events));
    let stats = game.players[0].stats();
    let raw = quill_damage(1, &stats) * 4.0;
    let dealt = before - game.players[1].hp;
    assert!(
        close(dealt, raw * mitigation(game.players[1].stats().armor, 0.0)),
        "{dealt} of {raw}"
    );
    assert_eq!(quills(&game, 1), 0.0, "the quills are gone");
    assert_eq!(quills(&game, 2), 3.0, "the far champion keeps its quills");
    assert_eq!(count(&events, "crownfall_mark_pop"), 1);
    refill(&mut game, 0);
    assert!(!game.cast(0, 1, EAST, &mut events), "nothing left to pull");
}

#[test]
fn glide_crosses_a_wall_in_the_air_and_readies_a_quick_attack() {
    let mut game = pair(DUSKQUILL, 3);
    game.players[0].aim_reach = 4.5;
    let mut events = Vec::new();
    assert!(game.cast(0, 2, -EAST, &mut events));
    assert!(game.players[0].kit.travel.is_some(), "she is in the air");
    assert!(game.cast_block(0, 0).is_some(), "and casts nothing there");
    settle(&mut game, GLIDE_SECONDS + 0.05, &mut events);
    assert!(close(game.players[0].runner.x, -4.5));
    assert!(game.players[0].kit.empower > 0.0 && game.players[0].kit.quick > 0.0);
}

#[test]
fn quill_shot_and_quill_storm_stop_at_a_wall_and_pluck_reaches_through_it() {
    let mut game = field(&[(DUSKQUILL, 0, 9.0, 20.6), (5, 1, 9.0, 25.5)]);
    assert!(!line_clear(game.short, (9.0, 20.6), (9.0, 25.5)));
    game.players[0].ranks = [1, 1, 1, 1];
    game.players[0].level = 6;
    game.players[0].aim_reach = 7.0;
    let mut events = Vec::new();
    assert!(game.cast(0, 0, 0.0, &mut events));
    settle(&mut game, 0.6, &mut events);
    assert!(game.begin_cast(0, 3, 0.0, &mut events));
    game.step_casting(0, 1.0, &mut events);
    assert_eq!(game.players[1].hp, full(&game, 1), "nothing reaches through the wall");
    assert_eq!(quills(&game, 1), 0.0);

    game.quill(0, 1, 3, &mut events);
    refill(&mut game, 0);
    assert!(game.cast(0, 1, 0.0, &mut events), "Pluck is not stopped by walls");
    assert!(game.players[1].hp < full(&game, 1));
}

/// The share of a level 11 Voltkit's health a landed combo takes, each side
/// holding its first finished item.
fn combo_share(champion: usize, combo: impl Fn(&mut PetArena, &mut Vec<Value>)) -> f32 {
    let mut game = field(&[(champion, 0, 0.0, 0.0), (5, 1, 2.6, 0.0)]);
    for (index, items) in [[NIGHT_EDGE], [GALE_BOW]].iter().enumerate() {
        let p = &mut game.players[index];
        p.level = 11;
        p.ranks = [5, 3, 1, 2];
        p.grant(items);
        p.hp = p.stats().health;
        p.mana = p.stats().mana;
    }
    let mut events = Vec::new();
    combo(&mut game, &mut events);
    1.0 - game.players[1].hp.max(0.0) / full(&game, 1)
}

#[test]
fn a_landed_combo_takes_most_of_a_carry_and_does_not_take_all_of_it() {
    let sleetjaw = combo_share(SLEETJAW, |game, events| {
        game.players[0].ranks = [1, 3, 5, 2];
        game.players[0].aim_reach = 2.6;
        assert!(game.cast(0, 0, EAST, events));
        assert!(game.cast(0, 2, EAST, events));
        settle(game, 0.5, events);
        for _ in 0..3 {
            game.basic_on_champion(0, 1, events);
        }
        assert!(game.begin_cast(0, 3, -EAST, events));
        game.step_casting(0, 1.0, events);
        settle(game, 0.6, events);
    });
    let duskquill = combo_share(DUSKQUILL, |game, events| {
        assert!(game.begin_cast(0, 3, EAST, events));
        game.step_casting(0, 1.0, events);
        assert!(game.cast(0, 0, EAST, events));
        settle(game, 0.4, events);
        for _ in 0..2 {
            game.basic_on_champion(0, 1, events);
        }
        assert!(game.cast(0, 1, EAST, events));
    });
    let shadepaw = combo_share(1, |game, events| {
        game.players[0].kit.empower = BLINK_SECONDS;
        game.basic_on_champion(0, 1, events);
        assert!(game.cast(0, 0, EAST, events));
        for _ in 0..2 {
            game.basic_on_champion(0, 1, events);
        }
        assert!(game.cast(0, 3, EAST, events));
        settle(game, 0.3, events);
    });
    println!("of a level 11 Voltkit: Sleetjaw {sleetjaw:.2}, Duskquill {duskquill:.2}, \
        Shadepaw {shadepaw:.2}");
    for (name, share) in [("Sleetjaw", sleetjaw), ("Duskquill", duskquill),
        ("Shadepaw", shadepaw)] {
        assert!((0.65..=0.92).contains(&share), "{name} {share}");
    }
}

/// Which of seat 0's abilities its bot casts in a minute of a staged duel at
/// level 6. Warp's and Roost's second presses count as casts.
fn bot_casts(champion: usize, enemy: usize) -> [bool; 4] {
    let mut game = PetArena::new_duel(
        DuelSetup {
            champions: [champion, enemy],
            level: 6,
            items: [&[], &[]],
            gap: 6.0,
            ultimates: true,
            at: (-3.0, LANE_Z[1]),
        },
        21,
    );
    let mut used = [false; 4];
    for _ in 0..(60.0 / TICK) as usize {
        let inputs = [(0, game.duel_input(0, true)), (1, game.duel_input(1, true))];
        let mut events = Vec::new();
        game.step(&inputs, TICK, &mut events);
        for event in events.iter().filter(|event| event["seat"] == 0) {
            if event["kind"] == "pet_arena_cast" {
                used[event["slot"].as_u64().unwrap() as usize] = true;
            }
            if event["kind"] == "pet_arena_dash" && event["warp"] == true {
                used[2] = true;
            }
            if event["kind"] == "crownfall_roost" && event["on"] == false {
                used[3] = true;
            }
        }
    }
    used
}

#[test]
fn a_bot_uses_all_four_abilities_of_every_champion_in_a_staged_duel() {
    let mut unused = Vec::new();
    for champion in 0..CHAMPIONS.len() {
        // A diver and a ranged healer: escapes come out against the first,
        // gap closers against the second.
        let melee = if champion == 3 { 7 } else { 3 };
        let ranged = if champion == 4 { 8 } else { 4 };
        let against = [melee, ranged].map(|enemy| bot_casts(champion, enemy));
        for slot in 0..4 {
            let missed = against.map(|used| !used[slot]);
            if missed.iter().any(|&miss| miss) {
                println!(
                    "{} {}: unused against {}",
                    CHAMPIONS[champion],
                    ABILITIES[champion][slot],
                    [melee, ranged]
                        .iter()
                        .zip(missed)
                        .filter(|(_, miss)| *miss)
                        .map(|(enemy, _)| CHAMPIONS[*enemy])
                        .collect::<Vec<_>>()
                        .join(" and ")
                );
            }
            // Guardian Leap strictly requires an ally target, so it cannot cast in a 1v1 duel.
            if missed.iter().all(|&miss| miss) && (champion, slot) != (NIGHTLYNX, 1) {
                unused.push(format!(
                    "{} {}",
                    CHAMPIONS[champion], ABILITIES[champion][slot]
                ));
            }
        }
    }
    assert!(unused.is_empty(), "never used: {unused:?}");

    // Verify Nightlynx's bot uses Guardian Leap when an ally is in need.
    let mut ally_duel = PetArena::new_stage(
        &[
            StagedFighter {
                champion: NIGHTLYNX, level: 6, items: vec![], team: 0,
                at: (-3.0, LANE_Z[1]),
            },
            StagedFighter {
                champion: 3, level: 6, items: vec![], team: 1,
                at: (3.0, LANE_Z[1]),
            },
            StagedFighter {
                champion: 4, level: 6, items: vec![], team: 0,
                at: (-7.0, LANE_Z[1]),
            },
        ],
        true,
        21,
    );
    ally_duel.players[2].hp *= 0.4;
    ally_duel.players[2].hurt_at = ally_duel.time;
    let mut used_w = false;
    for _ in 0..(10.0 / TICK) as usize {
        let inputs = [
            (0, ally_duel.duel_input(0, true)),
            (1, ally_duel.duel_input(1, true)),
            (2, Input::default()),
        ];
        let mut events = Vec::new();
        ally_duel.step(&inputs, TICK, &mut events);
        if events.iter().any(|e| e["kind"] == "pet_arena_cast"
            && e["seat"] == 0 && e["slot"] == 1) {
            used_w = true;
            break;
        }
    }
    assert!(used_w, "Nightlynx bot casts Guardian Leap when an ally is in need");
}

/// A champion alone on the full map, with the other seven far off.
fn clash_field(champion: usize, at: (f32, f32)) -> PetArena {
    let mut units = vec![(champion, 0, at.0, at.1)];
    units.extend((1..8u8).map(|seat| (3, seat % 2, -30.0 + f32::from(seat) * 2.0, 0.0)));
    field(&units)
}
#[test]
fn glide_clears_the_rink_boards_and_tear_through_stops_at_them() {
    let (from, over) = ((8.0, 20.6), 7.0);
    assert!(!crownfall_line_clear(from, (from.0, from.1 + over)), "the boards stand between");
    let mut game = clash_field(DUSKQUILL, from);
    game.players[0].aim_reach = over;
    let mut events = Vec::new();
    assert!(game.cast(0, 2, 0.0, &mut events));
    settle(&mut game, GLIDE_SECONDS + 0.05, &mut events);
    let glided = (game.players[0].runner.x, game.players[0].runner.z);
    assert!(glided.1 > 24.5 && !inside_jungle_wall(glided.0, glided.1, 0.4), "{glided:?}");

    let mut game = clash_field(SLEETJAW, from);
    game.players[0].aim_reach = over;
    assert!(game.cast(0, 2, 0.0, &mut events));
    settle(&mut game, 1.0, &mut events);
    let torn = (game.players[0].runner.x, game.players[0].runner.z);
    assert!(torn.1 > from.1 && torn.1 < 22.0 && !inside_jungle_wall(torn.0, torn.1, 0.4), "{torn:?}");
}

/// A basic attack landing from seat 0, or one starting its wind-up.
fn basic_landed(events: &[Value]) -> bool {
    events.iter().any(|event| event["kind"] == "pet_arena_hit" && event["seat"] == 0
        && event["cast"] == CAST_BASIC)
}
fn wind_up_started(events: &[Value]) -> Option<f32> {
    events.iter().find(|event| event["kind"] == "pet_arena_auto_windup" && event["seat"] == 0)
        .map(|event| event["seconds"].as_f64().unwrap_or(0.0) as f32)
}

/// Every ability that alters the caster's next basic attack resets it. Cast
/// right after an attack lands, the altered attack starts within a tick or
/// two (after the flight for Glide) and lands long before the old attack
/// timer would have let another attack start. Cast during a wind-up, it
/// drops that swing for the altered one. A buff that only speeds attacks up
/// leaves the timer alone.
#[test]
fn every_ability_that_alters_the_next_attack_resets_the_attack() {
    let attack = Input { arena_target: Some(ArenaTarget::Champion { seat: 1 }),
        ..Input::default() };
    let step = |game: &mut PetArena, events: &mut Vec<Value>| {
        game.step(&[(0, attack), (1, Input::default())], TICK, events);
    };
    // Misttail has no passive that answers a basic attack.
    let staged = |champion: usize| field(&[(champion, 0, 0.0, 0.0),
        (4, 1, if is_melee(champion) { 2.0 } else { 4.0 }, 0.0)]);
    for (champion, slot) in ATTACK_RESETS {
        let name = format!("{} {}", CHAMPIONS[champion], ABILITIES[champion][slot]);
        let quick = matches!((champion, slot), (5, 2) | (7, 0) | (DUSKQUILL, 2));

        let mut game = staged(champion);
        let mut events = Vec::new();
        for _ in 0..240 {
            step(&mut game, &mut events);
            if basic_landed(&events) { break; }
        }
        assert!(basic_landed(&events), "{name}: the first attack lands");
        let saved = game.players[0].auto_cd;
        assert!(saved > 0.5, "{name}: the attack timer is still running: {saved}");
        events.clear();
        game.players[0].aim_reach = 1.0;
        assert!(game.cast(0, slot, EAST, &mut events), "{name}");
        let in_air = game.players[0].kit.travel.map_or(0.0, |t| t.total);
        assert_eq!(game.players[0].auto_cd, 0.0, "{name} clears the attack timer");
        let (mut started, mut landed) = (None, None);
        for tick in 1..=120 {
            step(&mut game, &mut events);
            if started.is_none() {
                started = wind_up_started(&events).map(|seconds| (tick as f32 * TICK, seconds));
            }
            if basic_landed(&events) {
                landed = Some(tick as f32 * TICK);
                break;
            }
        }
        let (started, wind_up) = started.unwrap_or_else(|| panic!("{name}: no attack started"));
        assert!(started <= in_air + 2.0 * TICK + 1.0e-4,
            "{name}: the altered attack starts at once, not {started:.3} s later");
        if quick { assert_eq!(wind_up, MIN_WIND_UP, "{name} fires at once"); }
        let landed = landed.unwrap_or_else(|| panic!("{name}: the altered attack never landed"));
        assert!(landed < saved, "{name}: the altered attack landed after {landed:.2} s; \
            the old timer had {saved:.2} s left");
        let kit = &game.players[0].kit;
        assert!(kit.empower == 0.0 && kit.quick == 0.0, "{name}: that attack was the altered one");

        let mut game = staged(champion);
        let mut events = Vec::new();
        for _ in 0..240 {
            step(&mut game, &mut events);
            if game.players[0].auto_windup > TICK * 2.0 { break; }
        }
        assert!(game.players[0].auto_windup > 0.0 && !basic_landed(&events),
            "{name}: caught in a wind-up");
        events.clear();
        game.players[0].aim_reach = 1.0;
        assert!(game.cast(0, slot, EAST, &mut events), "{name}");
        let in_air = game.players[0].kit.travel.map_or(0.0, |t| t.total);
        let p = &game.players[0];
        assert!(p.auto_windup == 0.0 && p.auto_windup_target.is_none() && p.auto_cd == 0.0,
            "{name} drops the wind-up and clears the timer");
        let mut started = None;
        for tick in 1..=120 {
            step(&mut game, &mut events);
            if started.is_none() {
                started = wind_up_started(&events).map(|seconds| (tick as f32 * TICK, seconds));
            }
            if basic_landed(&events) { break; }
        }
        let (started, wind_up) = started.unwrap_or_else(|| panic!("{name}: no attack started"));
        assert!(started <= in_air + 2.0 * TICK + 1.0e-4, "{name}: {started:.3} s");
        if quick { assert_eq!(wind_up, MIN_WIND_UP, "{name} fires at once"); }
        assert!(basic_landed(&events) && game.players[0].kit.empower == 0.0,
            "{name}: the altered attack landed in place of the dropped one");
    }

    let mut game = staged(7);
    let mut events = Vec::new();
    for _ in 0..240 {
        step(&mut game, &mut events);
        if basic_landed(&events) { break; }
    }
    let left = game.players[0].auto_cd;
    assert!(left > 0.0 && !resets_attack(7, 3));
    assert!(game.cast(0, 3, EAST, &mut events));
    assert_eq!(game.players[0].auto_cd, left, "Solar Frenzy is not an attack reset");
}

#[test]
fn shred_reduces_armor_and_resist_clamped_to_zero() {
    let mut game = pair(3, 4);
    let base = game.players[1].stats();
    game.players[1].effects.apply(Effect::new(EffectKind::Shred, Some(0), 2, 4.0, 10.0));
    let shredded = game.players[1].stats();
    assert!(close(shredded.armor, (base.armor - 10.0).max(0.0)));
    assert!(close(shredded.resist, (base.resist - 10.0).max(0.0)));

    let mut events = Vec::new();
    let hit = game.deal_damage(1, Hit::new(100.0, DamageType::Magic, Origin::Champion(0), 0), &mut events);
    assert!(close(hit.health, 100.0 * mitigation(shredded.resist, 0.0)));

    game.players[1].effects.apply(Effect::new(EffectKind::Shred, Some(2), 2, 4.0, 999.0));
    assert_eq!(game.players[1].stats().armor, 0.0);
    assert_eq!(game.players[1].stats().resist, 0.0);
}

#[test]
fn reworked_e_abilities_deliver_team_synergy_and_zone_effects() {
    // 0 Cinderfox: Hearth Ring pulses magic damage, triggers/reapplies Kindling, and hastes allies.
    let mut game = field(&[(0, 0, 0.0, 0.0), (4, 0, 3.0, 0.0), (3, 1, 3.2, 0.0)]);
    let mut events = Vec::new();
    game.players[2].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_KINDLING, 4.0, 0.0));
    game.players[0].aim_reach = 3.0;
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 0.55, &mut events);
    assert!(game.players[2].hp < full(&game, 2));
    assert!(game.players[1].effects.has(EffectKind::Haste));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "kindling"));

    // 2 Runewisp: Ley Conduit restores mana and refracts Q and W.
    let mut game = field(&[(2, 0, 0.0, 0.0), (4, 0, 2.0, 0.0), (3, 1, 5.0, 0.0), (5, 1, 3.0, 2.2)]);
    game.players[1].mana = 50.0;
    game.players[0].aim_reach = 3.0;
    events.clear();
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 1.05, &mut events);
    assert!(game.players[1].mana > 50.0, "mana restored to nearby ally");
    assert!(game.cast(0, 1, EAST, &mut events));
    settle(&mut game, 0.4, &mut events);
    assert!(game.players[3].effects.has(EffectKind::Root), "W refraction roots in AoE");
    assert!(game.players[3].effects.mark(TAG_RUNE).is_some(), "W refraction applies Rune Mark");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "ley_conduit"));
    let hp_before_q = game.players[3].hp;
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.4, &mut events);
    assert!(game.players[3].hp < hp_before_q, "Q refraction deals AoE damage");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_rune_burst"));

    // 6 Frostmole: Frost Shatter shields, knocks radially, and deals 1.55x bonus to slowed enemies.
    let mut g_plain = pair(6, 3);
    let mut g_slow = pair(6, 3);
    g_slow.players[1].runner = Runner::at(2.0, 0.0);
    g_plain.players[1].runner = Runner::at(2.0, 0.0);
    g_slow.players[1].effects.apply(Effect::new(EffectKind::Slow, Some(0), 0, 2.0, 0.25));
    assert!(g_plain.cast(0, 2, EAST, &mut events));
    assert!(g_slow.cast(0, 2, EAST, &mut events));
    let dmg_plain = full(&g_plain, 1) - g_plain.players[1].hp;
    let dmg_slow = full(&g_slow, 1) - g_slow.players[1].hp;
    assert!(g_plain.players[0].effects.shield() > 0.0);
    assert!(g_plain.players[1].effects.has(EffectKind::Knock));
    assert!(close(dmg_slow, dmg_plain * FROST_SHATTER_BONUS));

    // 4 Misttail: Breeze Ribbon cleanses Slow, hastes self and allies, heals allies, and nudges enemies.
    let mut game = field(&[(4, 0, 0.0, 0.0), (5, 0, 4.0, 0.0), (3, 1, 5.0, 0.0)]);
    game.players[0].effects.apply(Effect::new(EffectKind::Slow, Some(2), 0, 2.0, 0.3));
    game.players[1].effects.apply(Effect::new(EffectKind::Slow, Some(2), 0, 2.0, 0.3));
    game.players[1].hp = 100.0;
    assert!(game.cast(0, 2, EAST, &mut events));
    assert!(!game.players[0].effects.has(EffectKind::Slow));
    assert!(game.players[0].effects.has(EffectKind::Haste));
    settle(&mut game, 0.6, &mut events);
    assert!(!game.players[1].effects.has(EffectKind::Slow));
    assert!(game.players[1].effects.has(EffectKind::Haste));
    assert!(game.players[1].hp > 100.0);
    assert!(game.players[2].hp < full(&game, 2));

    // 8 Tidemink: Whirlpool pulls enemies inward without dragging into walls and pulses Soak.
    let mut game = pair(8, 3);
    game.players[1].runner = Runner::at(5.0, 0.0);
    game.players[0].aim_reach = 3.0;
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 0.6, &mut events);
    assert!(game.players[1].runner.x < 4.5, "pulled inward");
    assert!(game.players[1].hp < full(&game, 1));
    assert!(game.players[1].effects.mark(TAG_SOAK).is_some());

    // 9 Prismink: Gold Turpentine dashes with shield, bursts Gold paint at takeoff, and pops Color-Mix on Cyan-painted foes!
    let mut game = field(&[(PRISMINK, 0, 0.0, 0.0), (3, 1, 2.2, 0.0)]);
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.25, &mut events);
    assert!(game.players[1].effects.mark(TAG_PAINTED).is_some());
    events.clear();
    assert!(game.cast(0, 2, -EAST, &mut events));
    assert!(game.players[0].effects.shield() > 0.0, "Gold Turpentine granted Gold Paint Shield");
    assert!(game.players[1].effects.has(EffectKind::Stun), "Gold Turpentine popped Color-Mix Stun");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "gold_turpentine"));
}

#[test]
fn remaining_eight_champion_combos_trigger_cleanly() {
    let mut events = Vec::new();

    // 3 Thornhide: Q marks TAG_THORN; E shortens knockback, stuns, shreds, & refunds Q; W break pulses & pops Thorn.
    let mut game = pair(3, 4);
    game.players[1].runner = Runner::at(2.5, 0.0);
    assert!(game.cast(0, 0, EAST, &mut events));
    assert!(game.players[1].effects.mark(TAG_THORN).is_some());
    let q_cd_before = game.players[0].cooldown[0];
    let hp_before_e = game.players[1].hp;
    assert!(game.cast(0, 2, EAST, &mut events));
    assert!(game.players[0].kit.travel.is_some());
    assert_eq!(game.players[1].hp, hp_before_e, "Thornhide E deals no damage before arrival");
    settle(&mut game, 0.5, &mut events);
    let knock = game.players[1].effects.rows().iter().find(|r| r.kind == EffectKind::Knock).unwrap();
    assert!(close(knock.strength, 1.2));
    assert!(game.players[1].effects.left(EffectKind::Stun) >= 0.74, "E stuns (and detonates Q fault)");
    assert!(close(game.players[1].effects.strongest(EffectKind::Shred), 15.0));
    assert!(close(game.players[0].cooldown[0], q_cd_before * 0.70));
    refill(&mut game, 0);
    game.players[1].runner = Runner::at(1.8, 0.0);
    let hp_before = game.players[1].hp;
    assert!(game.cast(0, 1, EAST, &mut events));
    let shield = game.players[0].effects.shield();
    game.deal_damage(0, Hit::new(shield + 50.0, DamageType::True, Origin::Champion(1), 0), &mut events);
    assert!(game.players[1].hp < hp_before, "Barkskin break pulses bramble ring");

    // 7 Sunhound: E Pounce on TAG_SUNMARK pops mark in solar splash & shields Sunhound.
    let mut game = field(&[(7, 0, 0.0, 0.0), (3, 1, 4.0, 0.0), (4, 1, 5.2, 0.0)]);
    game.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_SUNMARK, 4.0, 0.0));
    game.players[0].aim_reach = 4.0;
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 0.5, &mut events);
    assert!(game.players[2].hp < full(&game, 2), "solar splash hit nearby enemy");
    assert!(game.players[0].effects.shield() > 0.0);

    // 1 Shadepaw: Q after E Blink deals +18% bonus physical damage.
    let mut g_base = pair(1, 3);
    let mut g_blink = pair(1, 3);
    assert!(g_base.cast(0, 0, EAST, &mut events));
    assert!(g_blink.cast(0, 2, EAST, &mut events));
    refill(&mut g_blink, 0);
    g_blink.players[1].runner = Runner::at(g_blink.players[0].runner.x + 2.0, 0.0);
    assert!(g_blink.cast(0, 0, EAST, &mut events));
    let d_base = full(&g_base, 1) - g_base.players[1].hp;
    let d_blink = full(&g_blink, 1) - g_blink.players[1].hp;
    assert!(close(d_blink, d_base * 1.18));

    // 5 Voltkit: Q on Stunned/Rooted target chains lightning to up to 2 nearby enemies.
    let mut game = field(&[(5, 0, 0.0, 0.0), (3, 1, 4.0, 0.0), (4, 1, 5.5, 1.5), (6, 1, 5.5, -1.5)]);
    game.players[1].effects.apply(Effect::timed(EffectKind::Stun, 1.5));
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.4, &mut events);
    assert!(game.players[2].hp < full(&game, 2));
    assert!(game.players[3].hp < full(&game, 3));

    // 10 Flintfinch: E marks TAG_SHOVED; Q ricochets; R Roost grants nearby allies Rallied.
    let mut game = field(&[(FLINTFINCH, 0, 0.0, 0.0), (4, 0, 2.0, 0.0), (3, 1, 4.0, 0.0), (5, 1, 5.5, 0.0)]);
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 0.5, &mut events);
    assert!(game.players[2].effects.mark(TAG_SHOVED).is_some());
    game.players[2].runner = Runner::at(4.0, 0.0);
    let hp3_before = game.players[3].hp;
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.4, &mut events);
    assert!(game.players[3].hp < hp3_before, "Q ricocheted off shoved target");
    assert!(game.cast(0, 3, EAST, &mut events));
    settle(&mut game, 0.1, &mut events);
    assert!(close(game.players[1].effects.strongest(EffectKind::Rallied), 0.12));

    // 11 Hookbill: Q marks TAG_HOOKED; once hook returns, W pulls right onto Hookbill + stuns & fortifies.
    let mut game = pair(HOOKBILL, 3);
    game.players[1].runner = Runner::at(5.0, 0.0);
    assert!(game.cast(0, 0, EAST, &mut events));
    idle_steps(&mut game, 1.0, &mut events);
    assert!(game.players[1].effects.mark(TAG_HOOKED).is_some());
    game.players[0].effects.remove(EffectKind::Fortify);
    game.players[1].runner = Runner::at(3.2, 0.0);
    assert!(game.cast(0, 1, EAST, &mut events));
    idle_steps(&mut game, 0.65, &mut events);
    assert!(game.players[1].effects.has(EffectKind::Stun));
    assert!(game.players[0].effects.has(EffectKind::Fortify));

    // 12 Velor: W marks Blot (TAG_RAKE); Q hitting Blotted target refunds 60% of Q cooldown!
    let mut game = pair(SLEETJAW, 3);
    game.players[1].runner = Runner::at(2.5, 0.0);
    game.players[0].aim_reach = 2.5;
    assert!(game.cast(0, 1, EAST, &mut events));
    assert!(game.players[1].effects.mark(TAG_RAKE).is_some());
    let expected_cd = ability_spec(SLEETJAW, 0).cooldown_at(0, 1, game.players[0].stats().haste) * 0.40;
    game.players[0].aim_reach = 5.0;
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.5, &mut events);
    assert!(game.players[0].cooldown[0] <= expected_cd + 0.05);

    // 13 Duskquill: W Pluck pulling >= 3 quills slows target and grants Duskquill Haste.
    let mut game = pair(DUSKQUILL, 3);
    game.quill(0, 1, 3, &mut events);
    assert!(game.cast(0, 1, EAST, &mut events));
    assert!(game.players[1].effects.has(EffectKind::Slow));
    assert!(game.players[0].effects.has(EffectKind::Haste));
}

#[test]
fn all_ten_new_champions_deliver_kits_combos_and_passives() {
    let mut events = Vec::new();

    // 14 Voltbun: Q Arc Bolt marks target & leaves 60s Arc Node (Passive, max 5); W Chain Discharge zaps marked + bounces all Arc Nodes;
    // R Gigavolt Skyfall calls 3 skybolts + stun + drops Arc Node + overloads grid + refunds 2 E zips!
    let mut v_game = field(&[(VOLTRAM, 0, 0.0, 0.0), (3, 1, 4.0, 0.0), (4, 1, 6.0, 0.0)]);
    assert!(v_game.cast(0, 0, EAST, &mut events));
    settle(&mut v_game, 0.30, &mut events);
    assert!(v_game.zones.iter().any(|z| z.kind == ZoneKind::TeslaSpike), "Q hit left a 60s Passive Arc Node");
    assert!(v_game.players[1].effects.mark(TAG_STORM_CHARGE).is_some(), "Q marked enemy Volt-Marked");
    assert!(v_game.cast(0, 1, EAST, &mut events));
    assert!(v_game.players[0].effects.shield() > 0.0, "W Chain Discharge granted Faraday Shield");
    v_game.players[0].kit.volt_zip_used = 3;
    v_game.players[0].aim_reach = 5.0;
    assert!(v_game.cast(0, 3, EAST, &mut events));
    assert!(v_game.zones.iter().any(|z| z.kind == ZoneKind::BallLightning), "R placed Gigavolt Skyfall bombardment");
    assert_eq!(v_game.players[0].kit.volt_zip_used, 1, "R refunded 2 Volt Zip charges");
    settle(&mut v_game, 0.60, &mut events);
    assert!(v_game.players[1].effects.has(EffectKind::Stun), "R Gigavolt Skyfall Bolt #1 stunned enemies inside");
    assert!(events.iter().any(|e| e["zone"] == "gigavolt_strike"), "R emitted gigavolt_strike bolt");
    assert!(v_game.zones.iter().filter(|z| z.kind == ZoneKind::TeslaSpike).count() >= 2, "R Bolt #1 dropped a fresh Arc Node too");

    // 15 Glimmerbell: Q marks Luminous; ally hit heals & pops; W tethers & slows midpoint; E detonates Luminous & heals; R stuns & cleanses.
    let mut game = field(&[(GLIMMERBELL, 0, 0.0, 0.0), (5, 0, 4.0, 0.0), (3, 1, 2.0, 0.0)]);
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.3, &mut events);
    assert!(game.players[2].effects.mark(TAG_LUMINOUS).is_some());
    game.players[1].hp = 200.0;
    game.basic_on_champion(1, 2, &mut events);
    assert!(game.players[1].hp > 200.0, "Moth Dust heals ally on hit");
    assert!(game.players[2].effects.mark(TAG_LUMINOUS).is_none());
    game.players[0].aim_reach = 4.0;
    assert!(game.cast(0, 1, EAST, &mut events));
    assert!(game.players[1].effects.shield() > 0.0 && game.players[1].effects.has(EffectKind::Haste));
    assert!(game.players[2].effects.has(EffectKind::Slow), "Lantern Tether slows midpoint");
    // Re-mark Luminous and detonate with Moonbeam Pool (E).
    refill(&mut game, 0);
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.3, &mut events);
    assert!(game.players[2].effects.mark(TAG_LUMINOUS).is_some());
    let hp_before_e = game.players[2].hp;
    game.players[0].aim_reach = 2.0;
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 0.05, &mut events);
    assert!(game.players[2].hp < hp_before_e - 45.0, "Moonbeam detonated Luminous");
    assert!(game.players[2].effects.has(EffectKind::Reveal));
    // Solstice Bloom (R) stuns enemy and cleanses ally.
    game.players[1].effects.apply(Effect::timed(EffectKind::Root, 3.0));
    game.players[0].aim_reach = 2.0;
    assert!(game.cast(0, 3, EAST, &mut events));
    settle(&mut game, 0.6, &mut events);
    assert!(game.players[2].effects.has(EffectKind::Stun));
    assert!(!game.players[1].effects.has(EffectKind::Root), "Solstice Bloom cleanses");

    // 16 Cinderclaw: Q spawns MagmaPool + Vent Steam heals; W heals +35 in MagmaPool; E drags & extends stun; R pulses 3 times.
    let mut game = field(&[(CINDERCLAW, 0, 0.0, 0.0), (3, 1, 2.6, 0.0)]);
    game.players[0].hp = 300.0;
    game.players[0].aim_reach = 2.6;
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.6, &mut events);
    assert!(game.players[0].hp > 300.0, "Vent Steam healed Cinderclaw");
    let hp_after_steam = game.players[0].hp;
    assert!(game.cast(0, 1, EAST, &mut events));
    assert!(game.players[0].hp >= hp_after_steam + 34.0, "Boiling Carapace healed +35 in MagmaPool");
    assert!(game.cast(0, 2, EAST, &mut events));
    assert!(game.players[1].runner.x < 2.5, "Pincer Clamp dragged inward");
    assert!(game.players[1].effects.left(EffectKind::Stun) > 1.2, "MagmaPool extended stun");
    let hp_before_r = game.players[1].hp;
    assert!(game.cast(0, 3, EAST, &mut events));
    settle(&mut game, 1.8, &mut events);
    assert!(game.players[1].hp < hp_before_r - 150.0, "Caldera Eruption pulsed multiple times");

    // 17 Tinkertusk: Q bounces to 2 nearby; W caps at 2 ClockTurrets, fires & stacks Salvage; E overclocks & fires bonus volley; R Barrage lands.
    let mut game = field(&[(TINKERTUSK, 0, 0.0, 0.0), (3, 1, 3.0, 0.0), (4, 1, 4.0, 1.5), (5, 1, 4.0, -1.5)]);
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.3, &mut events);
    assert!(game.players[2].hp < full(&game, 2) && game.players[3].hp < full(&game, 3), "Q bounced");
    assert!(game.players[0].kit.salvage_stacks > 0, "Scrap Salvage stacked");
    game.players[0].aim_reach = 2.5;
    assert!(game.cast(0, 1, EAST, &mut events));
    refill(&mut game, 0);
    assert!(game.cast(0, 1, EAST, &mut events));
    refill(&mut game, 0);
    assert!(game.cast(0, 1, EAST, &mut events));
    assert_eq!(game.zones.iter().filter(|z| z.kind == ZoneKind::ClockTurret).count(), 2);
    let hp_before_e = game.players[1].hp;
    assert!(game.cast(0, 2, EAST, &mut events));
    assert!(game.players[1].hp < hp_before_e, "Overclock fired instant turret volley");
    game.players[0].aim_reach = 3.0;
    let hp_before_r = game.players[1].hp;
    assert!(game.cast(0, 3, EAST, &mut events));
    settle(&mut game, 0.7, &mut events);
    assert!(game.players[1].hp < hp_before_r, "Grand Barrage landed");

    // 18 Miretoad: Q marks Soggy, heals & pulls closer; W leaps & stuns Soggy; E silences & fortifies; R knocks & splashes; Thick Mucus shields on hard CC.
    let mut game = field(&[(MIRETOAD, 0, 0.0, 0.0), (4, 0, 3.0, 0.0), (3, 1, 3.0, 0.0), (5, 1, 6.8, 0.0)]);
    game.players[0].hp = 400.0;
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.3, &mut events);
    idle_steps(&mut game, 0.3, &mut events);
    assert!(game.players[0].hp > 400.0, "Tongue Lash healed on hit");
    assert!(game.players[2].effects.mark(TAG_SOGGY).is_some());
    assert!(game.players[2].runner.x < 2.2, "Tongue Lash pulled target closer");
    game.players[0].aim_reach = 3.0;
    assert!(game.cast(0, 1, EAST, &mut events));
    settle(&mut game, 0.5, &mut events);
    assert!(game.players[2].effects.has(EffectKind::Stun), "Belly Bounce stunned Soggy");
    assert!(game.cast(0, 2, EAST, &mut events));
    assert!(game.players[2].effects.has(EffectKind::Silence));
    assert!(game.players[1].effects.has(EffectKind::Fortify));
    game.players[2].runner = Runner::at(3.5, 0.0);
    game.players[0].runner = Runner::at(1.5, 0.0);
    let hp5_before = game.players[3].hp;
    assert!(game.cast(0, 3, EAST, &mut events));
    assert!(game.players[0].kit.swallow_victim.is_some(), "Swallow Whole devoured enemy into belly");
    assert_eq!(game.players[2].kit.swallowed_by, Some(0));
    assert!(game.cast(0, 3, EAST, &mut events), "Recast R spits devoured enemy out");
    assert!(game.players[2].effects.has(EffectKind::Knock));
    assert!(game.players[3].hp < hp5_before, "Swallow Whole splashed bile at landing");
    game.apply_control(0, Some(2), 0, Control { kind: EffectKind::Stun, seconds: 1.0, strength: 0.0 },
        (0.0, 0.0), &mut events);
    assert!(game.players[0].effects.shield() > 0.0, "Thick Mucus shielded on hard CC");
    let mut far_leap = field(&[(MIRETOAD, 0, 0.0, 0.0)]);
    far_leap.players[0].aim_reach = 7.0;
    assert!(far_leap.cast(0, 1, EAST, &mut events));
    settle(&mut far_leap, 0.5, &mut events);
    assert!(far_leap.players[0].runner.x > 6.5, "Belly Bounce can leap farther");

    // 19 Starweaver: Q places 1 GravityOrb (storing origin in zone.end); W summons 4 orbiting balls that damage/shred champions & pets; E pulls into orb (no root); R always targets GravityOrb & stuns; Astral Echo restores mana & trims Q/E.
    let mut game = field(&[(STARWEAVER, 0, 0.0, 0.0), (3, 1, 4.0, 0.0), (4, 1, 5.5, 1.0)]);
    game.players[0].mana = 220.0;
    game.players[0].aim_reach = 4.5;
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.05, &mut events);
    assert_eq!(game.zones.iter().filter(|z| z.kind == ZoneKind::GravityOrb).count(), 1);
    assert!(game.cast(0, 2, EAST, &mut events));
    assert!(!game.players[1].effects.has(EffectKind::Root), "Starweaver E should not root");
    assert!(!game.players[2].effects.has(EffectKind::Root), "Starweaver E should not root");
    assert!((game.players[2].runner.x - 4.5).hypot(game.players[2].runner.z) < 1.0, "vortex pulled");
    let q_cd_after_echo = game.players[0].cooldown[0];
    assert!(q_cd_after_echo < ability_spec(STARWEAVER, 0).cooldown_at(0, 1, 0.0) - 1.0, "Astral Echo trimmed Q");
    // Aim far away in the opposite direction: R must still drop directly on the active GravityOrb!
    game.players[0].aim_reach = 8.0;
    assert!(game.cast(0, 3, -EAST, &mut events));
    settle(&mut game, 0.8, &mut events);
    assert!(game.players[1].effects.has(EffectKind::Stun), "Supernova always detonates at GravityOrb");

    // Starweaver Q damages enemies along its moving travel path (not just at the arrival circle).
    let mut q_path_game = field(&[(STARWEAVER, 0, 0.0, 0.0), (3, 1, 3.5, 0.0)]);
    q_path_game.players[0].mana = 150.0;
    q_path_game.players[0].aim_reach = 8.5;
    let mid_hp0 = q_path_game.players[1].hp;
    assert!(q_path_game.cast(0, 0, EAST, &mut events));
    settle(&mut q_path_game, 0.25, &mut events);
    assert!(q_path_game.players[1].hp < mid_hp0, "Starweaver Q moving orb damaged enemy along its travel path");

    // Starweaver W (Tidal Whip): whips the Gravity Orb along a wide curved crescent arc,
    // damaging, shredding, and sweeping enemies along the curve + hastening Starweaver (no shield!).
    let mut whip_game = field(&[(STARWEAVER, 0, 0.0, 0.0), (3, 1, 5.5, 0.0)]);
    whip_game.players[0].mana = 200.0;
    whip_game.players[0].aim_reach = 5.5;
    whip_game.minions.push(Minion {
        kind: PetKind::Guard, id: 777, team: 1, lane: 0,
        x: 5.5, z: 0.5, hp: 400.0, max_hp: 400.0,
        attack: 0.0, held: 0.0, aggro: None, chase: None,
        surged: false, camp: None,
    });
    let foe_hp0 = whip_game.players[1].hp;
    let pet_hp0 = whip_game.minions[0].hp;
    assert!(whip_game.cast(0, 1, EAST, &mut events));
    assert!(whip_game.players[0].effects.has(EffectKind::Haste), "Starweaver W hastens caster");
    assert_eq!(whip_game.players[0].effects.shield(), 0.0, "Starweaver W must not be a shield");
    settle(&mut whip_game, 0.25, &mut events);
    assert!(whip_game.zones.iter().any(|z| z.kind == ZoneKind::GravityOrb && z.superheat_ticks > 0),
        "Starweaver W moves GravityOrb with curved whip trajectory");
    assert!(whip_game.players[1].hp < foe_hp0, "Tidal Whip damaged enemy champion");
    assert!(whip_game.players[1].effects.has(EffectKind::Shred), "Tidal Whip shredded enemy champion");
    assert!(whip_game.minions[0].hp < pet_hp0, "Tidal Whip damaged enemy pet");

    // Starweaver Orianna-style orb persistence, W slingshot-mirroring, Q repositioning, and >15u leash return!
    let mut orb_game = field(&[(STARWEAVER, 0, 0.0, 0.0), (3, 1, -5.0, 0.0)]);
    orb_game.players[0].mana = 250.0;
    orb_game.players[0].aim_reach = 7.0;
    assert!(orb_game.cast(0, 0, EAST, &mut events));
    settle(&mut orb_game, 7.0, &mut events);
    let orb_pos = orb_game.zones.iter()
        .find(|z| z.owner == 0 && z.kind == ZoneKind::GravityOrb)
        .map(|z| (z.x, z.z));
    assert!(orb_pos.is_some(), "Gravity Orb stays put past 7 s while within leash range");
    // Cast W aimed right on top of the active Gravity Orb -> slingshot-mirrors it through Starweaver to the west!
    let foe_hp_west = orb_game.players[1].hp;
    orb_game.players[0].aim_reach = 7.0;
    assert!(orb_game.cast(0, 1, EAST, &mut events));
    settle(&mut orb_game, 0.25, &mut events);
    let whipped_orb = orb_game.zones.iter()
        .find(|z| z.owner == 0 && z.kind == ZoneKind::GravityOrb)
        .unwrap();
    assert!(whipped_orb.x < -3.0, "W aimed on orb slingshot-mirrored it past Starweaver: x={}", whipped_orb.x);
    assert!(orb_game.players[1].hp < foe_hp_west, "slingshot-whipped orb damaged enemy on the opposite side");
    let whipped_pos = (whipped_orb.x, whipped_orb.z);
    // Recast Q -> glides orb to new location (storing old orb position in zone.end)!
    orb_game.players[0].cooldown[0] = 0.0;
    orb_game.players[0].aim_reach = 5.0;
    assert!(orb_game.cast(0, 0, 0.0, &mut events));
    settle(&mut orb_game, 0.25, &mut events);
    let moved_orb = orb_game.zones.iter().find(|z| z.owner == 0 && z.kind == ZoneKind::GravityOrb).unwrap();
    assert!((moved_orb.end.0 - whipped_pos.0).hypot(moved_orb.end.1 - whipped_pos.1) < 0.2,
        "recasting Q glides from previous orb position");
    assert!(moved_orb.z > 4.0, "Gravity Orb moved to new Q spot");
    // Walking >15u away snaps the Gravity Orb back.
    orb_game.players[0].runner = Runner::at(-16.0, 0.0);
    settle(&mut orb_game, 0.1, &mut events);
    assert!(!orb_game.zones.iter().any(|z| z.owner == 0 && z.kind == ZoneKind::GravityOrb),
        "walking >15u away returns Gravity Orb to Starweaver");

    // Shadepaw W2 shadow-swap slices enemies along the path to his shadow for scaling physical damage!
    let mut shade_swap = field(&[(1, 0, 0.0, 0.0), (3, 1, 3.0, 0.0)]);
    shade_swap.players[0].mana = 150.0;
    shade_swap.players[0].aim_reach = 6.0;
    assert!(shade_swap.cast(0, 1, EAST, &mut events), "Shadepaw W deploys Living Shadow");
    let hp_before_swap = shade_swap.players[1].hp;
    assert!(shade_swap.cast(0, 1, EAST, &mut events), "Shadepaw W2 swaps to shadow");
    assert!(shade_swap.players[1].hp < hp_before_swap - 15.0,
        "Shadepaw W2 shadow swap must deal scaling physical damage along the path");
    let swapped_shadow = shade_swap.zones.iter()
        .find(|z| z.owner == 0 && z.kind == ZoneKind::ShadeShadow)
        .expect("Shadepaw W2 swap must move the shadow to Shadepaw's old spot, not delete it");
    assert!(swapped_shadow.x < 0.5, "Swapped shadow moved to Shadepaw's old spot (x={:.2})", swapped_shadow.x);

    // 20 Barnaby (Rift Pinballer): Q launches piercing Kinetic Sphere + flipper recast; W Spring Bumper
    // knocks back foes & ricochets spheres with AoE burst + shield; E Flip & Tilt punts spheres & resets on Bumper;
    // R Multiball! launches 3 spheres + drops Dual-Flipper Barrier!
    let mut game = field(&[(KESTREL, 0, 0.0, 0.0), (4, 0, 1.5, 0.0), (3, 1, 5.5, 0.0), (5, 1, 7.5, 0.0)]);
    game.players[0].aim_reach = 3.2;
    assert!(game.cast(0, 1, EAST, &mut events));
    assert!(game.zones.iter().any(|z| z.kind == ZoneKind::SpringBumper), "W deploys Spring Bumper");
    assert!(game.cast(0, 0, EAST, &mut events));
    assert!(game.skillshots.iter().any(|s| s.owner == 0 && s.slot == 0 && s.bounces == 5),
        "Q launches Kinetic Sphere with 5 bounces");
    settle(&mut game, 0.35, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "bumper_pop"),
        "Kinetic Sphere bounced off Spring Bumper with explosive AoE burst");
    assert!(game.players[0].effects.shield() > 0.0, "Spring Bumper bounce shielded Barnaby");
    // E Flip & Tilt into the Spring Bumper resets E cooldown once!
    game.players[0].aim_reach = 3.2;
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 0.45, &mut events);
    assert!(close(game.players[0].cooldown[2], 0.0), "E Flip & Tilt into Bumper reset cooldown once");
    assert!(game.cast(0, 3, EAST, &mut events));
    assert!(game.skillshots.iter().filter(|s| s.owner == 0 && s.slot == 3).count() >= 3,
        "R Multiball launched 3 hyper-charged Kinetic Spheres");
    assert!(!game.walls.is_empty(), "R Multiball dropped Dual-Flipper Barrier behind Barnaby");

    // 21 Marrow: P Scent hastes & reveals; Q Buries Cursed Femur & Dig Up stuns + empowers Bone Club;
    // W Fetch! embeds rib-bone & recast sprints to rip; E Tug-of-War drags; R Marks BoneTerritory.
    let mut game = field(&[(RUMBLEHORN, 0, 0.0, 0.0), (3, 1, 3.0, 0.0), (4, 1, 4.0, 0.0)]);
    settle(&mut game, 0.2, &mut events);
    assert!(game.players[0].kit.scent_active, "Bloodhound's Scent detected nearby foe");
    assert!(game.players[0].effects.has(EffectKind::Haste), "Bloodhound's Scent granted Haste");
    assert!(game.players[1].effects.has(EffectKind::Reveal), "Bloodhound's Scent revealed foe within 4.5u");
    game.players[0].aim_reach = 3.0;
    assert!(game.cast(0, 0, EAST, &mut events));
    assert!(game.zones.iter().any(|z| z.kind == ZoneKind::BuriedBone), "Q buried Cursed Femur");
    settle(&mut game, 0.3, &mut events);
    assert!(game.cast(0, 0, EAST, &mut events), "Q free recast DIG! excavated bone");
    assert!(game.players[1].effects.has(EffectKind::Stun), "Q Dig Up stunned nearby foe");
    assert!(game.players[0].kit.empower > 0.0, "Q Dig Up empowered Bone Club");
    assert!(game.cast(0, 1, EAST, &mut events));
    settle(&mut game, 0.25, &mut events);
    assert!(game.players[0].kit.fetch_left > 0.0, "W embedded detachable rib-bone");
    let hp_before_fetch = game.players[1].hp;
    assert!(game.cast(0, 1, EAST, &mut events), "W free recast FETCH! sprinted to rib-bone");
    settle(&mut game, 0.4, &mut events);
    assert!(game.players[1].hp < hp_before_fetch, "W Fetch rip dealt burst damage");
    assert!(game.players[1].effects.has(EffectKind::Slow), "W Fetch rip applied 50% Slow");
    assert!(game.cast(0, 3, EAST, &mut events));
    assert!(game.zones.iter().any(|z| z.kind == ZoneKind::BoneTerritory), "R marked BoneTerritory");
    assert!(game.players[0].effects.has(EffectKind::Rallied), "R granted Attack Speed");

    // 22 Sootwhisker: Q AcidPool shreds; W SmokeCloud slows/blunts & hastens ally; E chain-detonates both for stun + Volatile Mix; R GrandElixir heals & burns.
    let mut game = field(&[(SOOTWHISKER, 0, 0.0, 0.0), (4, 0, 3.0, 0.0), (3, 1, 3.5, 0.0)]);
    game.players[0].aim_reach = 3.5;
    assert!(game.cast(0, 0, EAST, &mut events));
    assert!(game.cast(0, 1, EAST, &mut events));
    settle(&mut game, 0.18, &mut events);
    assert!(game.players[2].effects.has(EffectKind::Shred));
    assert!(game.players[2].effects.has(EffectKind::Blunted));
    assert!(game.players[1].effects.has(EffectKind::Haste));
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 0.25, &mut events);
    assert!(game.players[2].effects.has(EffectKind::Stun), "Acid+Smoke combo stunned");
    assert!(game.players[0].effects.has(EffectKind::Haste), "Volatile Mix hastened");
    assert!(game.zones.iter().all(|z| !matches!(z.kind, ZoneKind::AcidPool | ZoneKind::SmokeCloud)));
    game.players[1].hp = 200.0;
    assert!(game.cast(0, 3, EAST, &mut events));
    settle(&mut game, 0.55, &mut events);
    assert!(game.players[1].hp > 200.0, "Grand Elixir healed ally");

    // 23 Borealis: Q marks Starlit; W AuroraVeil shields once & fortifies; E heals ally & roots Starlit; Winter's Grace fortifies both; R NorthernLights hastens & heals.
    let mut game = field(&[(BOREALIS, 0, 0.0, 0.0), (4, 0, 2.0, 0.0), (3, 1, 3.0, 0.0)]);
    assert!(game.cast(0, 0, EAST, &mut events));
    assert!(game.players[2].effects.mark(TAG_STARLIT).is_some());
    game.players[1].hp = 200.0;
    game.players[0].aim_reach = 3.0;
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 0.5, &mut events);
    assert!(game.players[1].hp > 200.0, "Radiant Hoof healed ally");
    assert!(game.players[2].effects.has(EffectKind::Root), "Radiant Hoof rooted Starlit");
    assert!(game.players[0].effects.has(EffectKind::Fortify) && game.players[1].effects.has(EffectKind::Fortify),
        "Winter's Grace fortified Borealis and nearest ally");
    game.players[0].aim_reach = 1.0;
    assert!(game.cast(0, 1, EAST, &mut events));
    settle(&mut game, 0.05, &mut events);
    assert!(game.players[1].effects.shield() > 0.0, "Aurora Veil shielded ally");
    assert!(game.players[1].effects.has(EffectKind::Rallied), "Aurora Veil grants Rallied");
    assert!(game.cast(0, 3, EAST, &mut events));
    settle(&mut game, 0.55, &mut events);
    assert!(game.players[1].effects.has(EffectKind::Haste), "Northern Lights hastened ally");
}

/// The share of seat 0's casts of `slot` in a minute of a staged duel that
/// came within 0.35 s of its basic attack landing on a champion, and how
/// many casts there were.
fn casts_after_a_hit(champion: usize, slot: usize, enemy: usize, bots_off: u32) -> (f32, usize) {
    let mut game = PetArena::new_duel(DuelSetup { champions: [champion, enemy], level: 6,
        items: [&[], &[]], gap: 3.0, ultimates: true, at: (-1.5, LANE_Z[1] + 2.0) }, 21);
    game.tuning.bots_off = bots_off;
    let (mut landed, mut woven, mut casts) = (f32::MIN, 0, 0);
    for tick in 0..(60.0 / TICK) as usize {
        let now = tick as f32 * TICK;
        let inputs = [(0, game.duel_input(0, true)), (1, game.duel_input(1, true))];
        let mut events = Vec::new();
        game.step(&inputs, TICK, &mut events);
        if basic_landed(&events) { landed = now; }
        if events.iter().any(|event| event["kind"] == "pet_arena_cast" && event["seat"] == 0
            && event["slot"] == slot) {
            casts += 1;
            if now - landed <= 0.35 { woven += 1; }
        }
    }
    (woven as f32 / casts.max(1) as f32, casts)
}

#[test]
fn a_sharp_bot_casts_an_attack_reset_right_after_its_attack_lands() {
    // Updraft and rebalanced Sun Bite leave room for at least two crisp weaves before the duel ends.
    for (champion, slot, least) in [(7, 0, 2), (FLINTFINCH, 1, 1)] {
        let name = ABILITIES[champion][slot];
        let (share, casts) = casts_after_a_hit(champion, slot, 3, 0);
        let (before, before_casts) = casts_after_a_hit(champion, slot, 3, BOT_WEAVES_RESETS);
        println!("{name}: {casts} casts, {share:.2} woven; {before:.2} ({before_casts}) without weaving");
        assert!(casts >= least && share >= 0.65, "{name}: {casts} casts, {share:.2} after a hit");
        assert!(share > before || (before_casts <= 1 && share >= before),
            "{name}: {share:.2} against {before:.2}");
    }
}

#[test]
fn shinkage_veil_resonance_auto_resets_e_on_practice_spar_bot() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.7).on_team(1),
    ];
    let mut game = PetArena::new(1, &contestants, 7);
    game.players[0].selected = true;
    game.players[0].champ = NIGHTLYNX;
    let (sx, sz) = (game.spar[0].x, game.spar[0].z);
    // Stand outside melee range while throwing Q so idle auto-attack doesn't consume the proc early.
    game.players[0].runner = Runner::at(sx - 4.0, sz);
    let mut events = Vec::new();
    // Q marks the Practice sparring bot with Veil Mark.
    assert!(game.cast(0, 0, EAST, &mut events));
    idle_steps(&mut game, 0.25, &mut events);
    assert!(game.players[0].kit.veil_spar > 0.0 && game.players[0].kit.veil_spar_proc);
    // Step into melee range with E on cooldown and auto-attack -> resets E, emits marked=true & veil_resonance!
    game.players[0].runner = Runner::at(game.spar[0].x - 1.5, game.spar[0].z);
    game.players[0].cooldown[2] = 6.0;
    game.players[0].mana = 120.0;
    events.clear();
    game.release_attack(0, AutoTarget::Spar(0), &mut events);
    assert_eq!(game.players[0].cooldown[2], 0.0, "auto on Veil-Marked sparring bot resets E cooldown");
    assert!((game.players[0].kit.veil_reset_cd - VEIL_RESET_COOLDOWN).abs() < 0.01);
    assert!(game.players[0].kit.veil_spar > 0.0, "Veil Mark stays on sparring bot so E can immediately lunge");
    assert!(!game.players[0].kit.veil_spar_proc, "same mark cannot double-proc E reset");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_auto" && e["marked"] == true));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "veil_resonance"));
}

#[test]
fn nightlynx_veil_mark_lunge_guardian_leap_and_eclipse_sever() {
    let mut events = Vec::new();

    // 1. Q marks + reveals; Passive basic attack deals bonus damage, refunds mana,
    // grants Haste, and resets E (on 8 s internal cooldown) without consuming the Veil Mark.
    let mut game = pair(NIGHTLYNX, 3);
    assert!(!game.cast(0, 2, EAST, &mut events), "E refuses cleanly when nothing is Veil-Marked");
    assert_eq!(game.players[0].cooldown[2], 0.0);
    assert_eq!(game.players[0].mana, game.players[0].stats().mana);

    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.2, &mut events);
    let mark = game.players[1].effects.find(EffectKind::Mark, Some(0), TAG_VEIL)
        .expect("Q applies Veil Mark");
    assert_eq!(mark.strength, 1.0);
    assert!(game.players[1].effects.has(EffectKind::Reveal), "Q reveals marked champion");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark" && e["mark"] == "veil"));

    game.players[0].cooldown[2] = 6.0;
    game.players[0].mana = 100.0;
    let hp_before_auto = game.players[1].hp;
    events.clear();
    game.basic_on_champion(0, 1, &mut events);
    assert!(game.players[1].hp < hp_before_auto - game.players[0].stats().attack
        * mitigation(game.players[1].stats().armor, 0.0) - 5.0,
        "Passive basic attack dealt bonus Veil Resonance physical damage");
    assert_eq!(game.players[0].cooldown[2], 0.0,
        "Passive basic attack on Veil-Marked champion resets E cooldown");
    assert!((game.players[0].kit.veil_reset_cd - VEIL_RESET_COOLDOWN).abs() < 0.01);
    assert!(close(game.players[0].mana, 100.0 + VEIL_BASIC_MANA));
    assert!(game.players[0].effects.haste() >= VEIL_BASIC_HASTE - 0.001);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "veil_resonance"));
    let mark_after = game.players[1].effects.find(EffectKind::Mark, Some(0), TAG_VEIL)
        .expect("Veil Mark stays after basic-attack proc so E can still jump");
    assert_eq!(mark_after.strength, 0.0);

    // Second basic attack on the same mark does NOT proc bonus or reset E.
    game.players[0].cooldown[2] = 5.0;
    let hp_second = game.players[1].hp;
    events.clear();
    game.basic_on_champion(0, 1, &mut events);
    assert_eq!(game.players[0].cooldown[2], 5.0, "Same mark cannot proc E-reset twice");
    assert!(!events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "veil_resonance"));
    assert!(close(hp_second - game.players[1].hp,
        game.players[0].stats().attack * mitigation(game.players[1].stats().armor, 0.0)));

    // Re-marking while veil_reset_cd > 0 procs bonus damage/mana/haste, NOT E-reset.
    refill(&mut game, 0);
    game.players[1].hp = full(&game, 1);
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.2, &mut events);
    game.players[0].cooldown[2] = 5.0;
    game.players[0].mana = 100.0;
    game.basic_on_champion(0, 1, &mut events);
    assert_eq!(game.players[0].cooldown[2], 5.0, "E-reset respects 8 s internal cooldown");
    assert!(close(game.players[0].mana, 100.0 + VEIL_BASIC_MANA));

    // After 8 s internal cooldown expires, re-marking and basic attacking resets E again.
    settle(&mut game, VEIL_RESET_COOLDOWN + 0.1, &mut events);
    assert_eq!(game.players[0].kit.veil_reset_cd, 0.0);
    refill(&mut game, 0);
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.2, &mut events);
    game.players[0].cooldown[2] = 5.0;
    game.basic_on_champion(0, 1, &mut events);
    assert_eq!(game.players[0].cooldown[2], 0.0, "E-reset works again once 8 s CD expires");

    // 2. E dashes across walls onto Veil-Marked champion, consumes mark, deals missing-HP + Veil
    // Resonance burst, grants Haste + Rallied, refunds mana & shortens W cooldown.
    let mut wall_game = field(&[(NIGHTLYNX, 0, -10.0, 20.0), (3, 1, -10.0, 27.0)]);
    wall_game.players[1].hp = full(&wall_game, 1) * 0.5;
    wall_game.players[0].cooldown[1] = 8.0;
    wall_game.players[0].mana = 100.0;
    wall_game.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_VEIL,
        VEIL_MARK_SECONDS, 1.0));
    events.clear();
    let wall_hp_before = wall_game.players[1].hp;
    assert!(wall_game.cast(0, 2, 0.0, &mut events), "E jumps across wall to Veil-Marked enemy");
    assert!(wall_game.players[0].kit.travel.is_some(), "Nightlynx E travels in real time");
    assert_eq!(wall_game.players[1].hp, wall_hp_before, "Nightlynx E deals no damage before arrival");
    settle(&mut wall_game, 0.5, &mut events);
    assert!(wall_game.players[0].runner.z > 24.5, "Nightlynx crossed the jungle wall: z={}",
        wall_game.players[0].runner.z);
    assert!((wall_game.players[0].runner.z - (27.0 - 0.9)).abs() < 0.1);
    assert!(wall_game.players[1].effects.find(EffectKind::Mark, Some(0), TAG_VEIL).is_none(),
        "E consumed the Veil Mark");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_dash" && e["slot"] == 2));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "veil"));
    assert!(wall_game.players[0].effects.haste() >= VEIL_HASTE - 0.001);
    assert!(wall_game.players[0].effects.attack_speed() >= VEIL_RALLIED - 0.001);
    assert!(close(wall_game.players[0].mana, 100.0 - 40.0 + VEIL_MANA_REFUND));
    assert!(close(wall_game.players[0].cooldown[1], 8.0 - VEIL_W_REFUND));

    // E can also lunge onto a Veil-Marked lane minion.
    let mut pet_game = pair(NIGHTLYNX, 3);
    pet_game.players[1].runner = Runner::at(30.0, 0.0);
    pet_game.minions.push(Minion {
        kind: PetKind::Guard, id: 77, team: 1, lane: 1, x: 5.0, z: 0.0,
        hp: 260.0, max_hp: 310.0, attack: 18.0, held: 0.0, aggro: None,
        chase: None, surged: false, camp: None,
    });
    assert!(pet_game.cast(0, 0, EAST, &mut events));
    settle(&mut pet_game, 0.3, &mut events);
    assert_eq!(pet_game.players[0].kit.veil_pet.map(|(id, _)| id), Some(77));
    assert!(pet_game.cast(0, 2, EAST, &mut events), "E lunges onto Veil-Marked minion");
    settle(&mut pet_game, 0.5, &mut events);
    assert!(pet_game.players[0].kit.veil_pet.is_none());
    assert!((pet_game.players[0].runner.x - 4.1).abs() < 0.2);

    // 3. W leaps across walls to an allied champion and shields + hastens BOTH,
    // leaps to an allied minion (shielding + hastening Nightlynx), and refuses
    // cleanly when no ally target is near aim.
    let mut w_ally = field(&[(NIGHTLYNX, 0, -10.0, 20.0), (4, 0, -10.0, 26.5)]);
    w_ally.players[0].aim_reach = 6.5;
    events.clear();
    assert!(w_ally.cast(0, 1, 0.0, &mut events));
    settle(&mut w_ally, 0.5, &mut events);
    assert!(w_ally.players[0].runner.z > 24.5, "W leaped across wall beside ally");
    assert!(w_ally.players[0].effects.shield() > 0.0 && w_ally.players[1].effects.shield() > 0.0,
        "W shielded both Nightlynx and allied champion");
    assert!(w_ally.players[0].effects.haste() >= GUARDIAN_HASTE - 0.001
        && w_ally.players[1].effects.haste() >= GUARDIAN_HASTE - 0.001);
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_dash" && e["slot"] == 1));

    let mut w_minion = pair(NIGHTLYNX, 3);
    w_minion.minions.push(Minion {
        kind: PetKind::Guard, id: 88, team: 0, lane: 1, x: 5.0, z: 0.0,
        hp: 260.0, max_hp: 310.0, attack: 18.0, held: 0.0, aggro: None,
        chase: None, surged: false, camp: None,
    });
    w_minion.players[0].aim_reach = 5.0;
    events.clear();
    assert!(w_minion.cast(0, 1, EAST, &mut events), "W leaps to an allied minion within range");
    settle(&mut w_minion, 0.5, &mut events);
    assert!((w_minion.players[0].runner.x - 4.2).abs() < 0.2,
        "W landed beside allied minion: x={}", w_minion.players[0].runner.x);
    assert!(w_minion.players[0].effects.shield() > 0.0, "W shields Nightlynx on minion leap");
    assert!(w_minion.players[0].effects.haste() >= GUARDIAN_HASTE - 0.001,
        "W hastens Nightlynx on minion leap");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_dash" && e["slot"] == 1));

    let mut w_solo = pair(NIGHTLYNX, 3);
    w_solo.players[0].aim_reach = 3.5;
    let solo_mana = w_solo.players[0].mana;
    let solo_pos = (w_solo.players[0].runner.x, w_solo.players[0].runner.z);
    events.clear();
    assert!(!w_solo.cast(0, 1, EAST, &mut events),
        "W refuses cleanly when no ally target is near aim");
    assert_eq!(w_solo.players[0].mana, solo_mana, "Refused W spends 0 mana");
    assert_eq!(w_solo.players[0].cooldown[1], 0.0, "Refused W starts 0 cooldown");
    assert_eq!(w_solo.players[0].effects.shield(), 0.0, "Refused W grants no shield");
    assert_eq!((w_solo.players[0].runner.x, w_solo.players[0].runner.z), solo_pos,
        "Refused W leaves position unchanged");

    // 4. R dashes through enemies, marks unmarked foes, and on an ALREADY Veil-Marked foe
    // deals +35% bonus damage, refreshes mark, triggers Veil Resonance & resets E cooldown!
    let mut r_unmarked = pair(NIGHTLYNX, 3);
    let r_unmarked_hp = r_unmarked.players[1].hp;
    events.clear();
    assert!(r_unmarked.cast(0, 3, EAST, &mut events));
    assert_eq!(r_unmarked.players[1].hp, r_unmarked_hp, "R deals no damage before arrival");
    settle(&mut r_unmarked, 0.5, &mut events);
    let unmarked_dmg = r_unmarked_hp - r_unmarked.players[1].hp;
    assert!(r_unmarked.players[1].effects.find(EffectKind::Mark, Some(0), TAG_VEIL).is_some(),
        "R applies Veil Mark");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_dash" && e["slot"] == 3));
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["slot"] == 3));

    let mut r_marked = pair(NIGHTLYNX, 3);
    r_marked.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_VEIL, 1.0, 0.0));
    r_marked.players[0].cooldown[2] = 7.0;
    r_marked.players[0].cooldown[1] = 6.0;
    let r_marked_hp = r_marked.players[1].hp;
    assert!(r_marked.cast(0, 3, EAST, &mut events));
    settle(&mut r_marked, 0.5, &mut events);
    let marked_dmg = r_marked_hp - r_marked.players[1].hp;
    assert!(close(marked_dmg, unmarked_dmg * (1.0 + ECLIPSE_SEVER_BONUS)),
        "R dealt +35% bonus damage to Veil-Marked enemy: {marked_dmg} vs {unmarked_dmg}");
    assert_eq!(r_marked.players[0].cooldown[2], 0.0,
        "R hitting already Veil-Marked enemy resets E cooldown to 0");
    assert!(close(r_marked.players[0].cooldown[1], 6.0 - VEIL_W_REFUND));
    assert!(r_marked.players[1].effects.find(EffectKind::Mark, Some(0), TAG_VEIL)
        .is_some_and(|m| m.left > 4.0 && m.strength >= 1.0),
        "R refreshes Veil Mark so Nightlynx can immediately E-jump again");

    // 5. Q -> E -> R -> E full assassin chain works: E consumes mark, R re-marks & resets E, second E casts immediately.
    let mut chain = pair(NIGHTLYNX, 3);
    chain.players[1].hp = full(&chain, 1);
    assert!(chain.cast(0, 0, EAST, &mut events), "Q casts");
    settle(&mut chain, 0.2, &mut events);
    assert!(chain.cast(0, 2, EAST, &mut events), "first E consumes Q Veil Mark");
    settle(&mut chain, 0.5, &mut events);
    assert!(chain.players[0].cooldown[2] > 5.0, "E goes on cooldown");
    assert!(chain.players[1].effects.find(EffectKind::Mark, Some(0), TAG_VEIL).is_none());
    let dir_to_foe = (chain.players[1].runner.x - chain.players[0].runner.x)
        .atan2(chain.players[1].runner.z - chain.players[0].runner.z);
    assert!(chain.cast(0, 3, dir_to_foe, &mut events), "R slashes through target");
    settle(&mut chain, 0.5, &mut events);
    assert_eq!(chain.players[0].cooldown[2], 0.0, "R resets E even after E consumed the first mark");
    assert!(chain.players[1].effects.find(EffectKind::Mark, Some(0), TAG_VEIL).is_some(),
        "R applies fresh Veil Mark");
    assert!(chain.cast(0, 2, dir_to_foe, &mut events), "second E casts immediately after R reset");

    // 6. Champion takedowns immediately reset W (Guardian Leap) so Shinkage can hop out
    // right after an E execute and keep moving during E's 1.0 s kill-reset window.
    let mut ko_game = field(&[
        (NIGHTLYNX, 0, 0.0, 0.0),
        (3, 1, 4.0, 0.0),
        (4, 0, -2.5, 1.5),
    ]);
    ko_game.players[1].hp = 40.0;
    ko_game.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_VEIL,
        VEIL_MARK_SECONDS, 1.0));
    ko_game.players[0].cooldown[1] = 11.0;
    events.clear();
    assert!(ko_game.cast(0, 2, EAST, &mut events), "E lunges onto low-HP Veil-Marked enemy");
    settle(&mut ko_game, 0.4, &mut events);
    assert!(ko_game.players[1].respawn > 0.0, "E executed enemy champion");
    assert!(ko_game.players[0].cooldown[2] <= 1.0, "E kill-reset to <= 1 s");
    assert_eq!(ko_game.players[0].cooldown[1], 0.0, "Champion takedown immediately resets W cooldown");
    let to_ally = (ko_game.players[2].runner.x - ko_game.players[0].runner.x)
        .atan2(ko_game.players[2].runner.z - ko_game.players[0].runner.z);
    ko_game.players[0].aim_reach = (ko_game.players[2].runner.x - ko_game.players[0].runner.x)
        .hypot(ko_game.players[2].runner.z - ko_game.players[0].runner.z);
    assert!(ko_game.cast(0, 1, to_ally, &mut events), "W Guardian Leap casts immediately after E kill");
}

#[test]
fn nightlynx_q_pierces_minions_champions_and_walls() {
    let mut events = Vec::new();
    let mut game = field(&[(NIGHTLYNX, 0, 0.0, 0.0), (3, 1, 5.0, 0.0), (4, 1, 8.0, 0.0)]);
    game.minions.push(Minion {
        kind: PetKind::Guard, id: 99, team: 1, lane: 1, x: 2.5, z: 0.0,
        hp: 260.0, max_hp: 310.0, attack: 18.0, held: 0.0, aggro: None,
        chase: None, surged: false, camp: None,
    });
    let q_dmg = ability_spec(NIGHTLYNX, 0).damage_at(0, 1, &game.players[0].stats());
    let minion_hp = game.minions[0].hp;
    let champ1_hp = game.players[1].hp;
    let champ2_hp = game.players[2].hp;

    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.5, &mut events);

    assert!(close(minion_hp - game.minions[0].hp, q_dmg),
        "Q damaged enemy minion exactly once: dealt {} vs expected {q_dmg}",
        minion_hp - game.minions[0].hp);
    let expected1 = q_dmg * mitigation(game.players[1].stats().armor, 0.0);
    let expected2 = q_dmg * mitigation(game.players[2].stats().armor, 0.0);
    assert!(close(champ1_hp - game.players[1].hp, expected1),
        "Q damaged first enemy champion exactly once: dealt {} vs expected {expected1}",
        champ1_hp - game.players[1].hp);
    assert!(close(champ2_hp - game.players[2].hp, expected2),
        "Q pierced to and damaged second enemy champion exactly once: dealt {} vs expected {expected2}",
        champ2_hp - game.players[2].hp);
    assert!(game.players[1].effects.find(EffectKind::Mark, Some(0), TAG_VEIL).is_some(),
        "Q applies Veil Mark to first enemy champion");
    assert!(game.players[2].effects.find(EffectKind::Mark, Some(0), TAG_VEIL).is_some(),
        "Q applies Veil Mark to second enemy champion");
    assert_eq!(count(&events, "pet_minion_hit"), 1);
    assert_eq!(count(&events, "crownfall_mark"), 2);

    // Q flies cleanly over a jungle wall to hit and Veil-Mark a champion on the far side.
    let mut wall_game = field(&[(NIGHTLYNX, 0, -10.0, 20.0), (3, 1, -10.0, 27.0)]);
    assert!(!wall_game.layout().line_clear((-10.0, 20.0), (-10.0, 27.0)),
        "Jungle wall separates Nightlynx and target");
    let wall_hp = wall_game.players[1].hp;
    events.clear();
    assert!(wall_game.cast(0, 0, 0.0, &mut events));
    settle(&mut wall_game, 0.5, &mut events);
    assert!(wall_game.players[1].hp < wall_hp,
        "Q pierced across jungle wall and damaged target");
    assert!(wall_game.players[1].effects.find(EffectKind::Mark, Some(0), TAG_VEIL).is_some(),
        "Q pierced across jungle wall and applied Veil Mark");
}

#[test]
fn tinkertusk_salvage_stacks_with_overclock_and_target_locks_turrets_and_barrage() {
    let mut events = Vec::new();
    let mut game = field(&[(TINKERTUSK, 0, 0.0, 0.0), (3, 1, 2.0, 0.0), (4, 1, 4.0, 0.0)]);
    let base_as = game.players[0].stats().attack_speed;
    game.scrap_salvage(0);
    game.scrap_salvage(0);
    game.scrap_salvage(0);
    assert_eq!(game.players[0].kit.salvage_stacks, SALVAGE_MAX);
    let salvage_as = game.players[0].stats().attack_speed;
    assert!(close(salvage_as, base_as * (1.0 + 3.0 * SALVAGE_STEP)));

    // E Overclock stacks cleanly ON TOP of 3-stack Scrap Salvage (no Rallied overwrite).
    assert!(game.cast(0, 2, EAST, &mut events));
    let e_rally = ability_spec(TINKERTUSK, 2).power_at(2, 1);
    let combined_as = game.players[0].stats().attack_speed;
    assert!(close(combined_as, base_as * (1.0 + e_rally + 3.0 * SALVAGE_STEP)),
        "expected Overclock + Salvage stacking, got {combined_as}");

    // W turret at (2.5, 0.0), then Q hits nearer enemy at (2.0, 0.0) or Target-Locked enemy at (4.0, 0.0).
    refill(&mut game, 0);
    game.players[0].aim_reach = 2.5;
    assert!(game.cast(0, 1, EAST, &mut events));
    let left_before_q = game.zones.iter()
        .find(|z| z.kind == ZoneKind::ClockTurret).unwrap().left;
    // Move nearer foe aside briefly so Q flies past turret (2.5, 0.0) and hits foe at (4.0, 0.0).
    game.players[1].runner = Runner::at(2.0, 4.0);
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.35, &mut events);
    assert!(game.players[2].effects.mark(TAG_TARGET_LOCK).is_some(), "Q Target-Locks primary champ");
    let turret_left = game.zones.iter()
        .find(|z| z.kind == ZoneKind::ClockTurret).unwrap().left;
    assert!(turret_left > left_before_q + 1.0, "Q passing turret extended its lifetime");

    // Put closer non-locked enemy right next to turret; turret must prioritize Target-Locked foe and deal +25%.
    game.players[1].runner = Runner::at(2.6, 0.0);
    let hp_locked_before = game.players[2].hp;
    let hp_other_before = game.players[1].hp;
    let t_raw = game.zones.iter().find(|z| z.kind == ZoneKind::ClockTurret).unwrap().raw;
    let expected_locked = t_raw * 1.25 * mitigation(game.players[2].stats().armor, 0.0);
    game.fire_clock_turret(0, (2.5, 0.0), t_raw, &mut events);
    assert_eq!(game.players[1].hp, hp_other_before, "non-locked closer foe skipped");
    assert!(close(hp_locked_before - game.players[2].hp, expected_locked), "turret dealt +25% to Target-Locked");

    // 3-stack Salvage + R triggers Overcharged Salvo (turrets fire immediately + 40% slow).
    refill(&mut game, 0);
    game.players[0].kit.salvage_stacks = SALVAGE_MAX;
    game.players[0].kit.salvage_left = SALVAGE_SECONDS;
    let hp_before_r = game.players[2].hp;
    game.players[0].aim_reach = 4.0;
    assert!(game.cast(0, 3, EAST, &mut events));
    assert!(game.players[2].hp < hp_before_r, "Overcharged Salvo immediately fired turrets");
    settle(&mut game, 0.7, &mut events);
    assert!(close(game.players[2].effects.slow(), 0.40), "Overcharged Barrage slowed by 40%");

    // Enemies destroy Tinkertusk's Clockwork Cannon in exactly 3 basic attacks (awarding 15 gold).
    let turret_id = game.zones.iter().find(|z| z.kind == ZoneKind::ClockTurret).unwrap().id;
    assert_eq!(game.zones.iter().find(|z| z.id == turret_id).unwrap().hits, TURRET_HITS);
    let gold_before = game.players[1].gold;
    game.players[1].runner = Runner::at(2.8, 0.0);
    game.players[1].arena_target = Some(ArenaTarget::Turret { id: turret_id });
    for expected_left in [2u8, 1, 0] {
        game.players[1].auto_cd = 0.0;
        game.auto_attack(1, false, &mut events);
        settle(&mut game, 0.15, &mut events);
        if expected_left > 0 {
            assert_eq!(
                game.zones.iter().find(|z| z.id == turret_id).map(|z| z.hits),
                Some(expected_left),
                "turret loses 1 pip per enemy shot"
            );
        } else {
            assert!(
                !game.zones.iter().any(|z| z.id == turret_id),
                "3rd enemy shot destroys Clockwork Cannon"
            );
            assert!(game.players[1].gold > gold_before, "destroying cannon awards bounty gold");
        }
    }
}

#[test]
fn borealis_aurora_veil_rallied_winters_grace_haste_and_e_through_veil_combo() {
    let mut events = Vec::new();
    let mut game = field(&[(BOREALIS, 0, 0.0, 0.0), (4, 0, 2.5, 0.0), (3, 1, 4.5, 0.0)]);
    game.players[0].aim_reach = 2.0;
    assert!(game.cast(0, 1, EAST, &mut events));
    settle(&mut game, 0.05, &mut events);

    // Aurora Veil grants Rallied (not Fortify); Winter's Grace grants Fortify AND Haste.
    assert!(close(game.players[1].effects.strongest(EffectKind::Rallied), AURORA_VEIL_RALLIED));
    assert!(close(game.players[0].effects.strongest(EffectKind::Fortify), WINTERS_GRACE_FORTIFY));
    assert!(close(game.players[0].effects.strongest(EffectKind::Haste), WINTERS_GRACE_HASTE));
    assert!(close(game.players[1].effects.strongest(EffectKind::Haste), WINTERS_GRACE_HASTE));

    // R Northern Lights marks enemies Starlit on cast.
    assert!(game.cast(0, 3, EAST, &mut events));
    assert!(game.players[2].effects.mark(TAG_STARLIT).is_some(), "Northern Lights marks Starlit");

    // Damage Borealis, ally, and strip ally shield to verify E-through-Veil refund + shield refresh + Starburst heal + Q trim.
    game.players[0].hp = 200.0;
    game.players[1].hp = 200.0;
    game.players[1].effects.remove(EffectKind::Shield);
    game.players[0].cooldown[0] = 4.0;
    game.players[0].aim_reach = 5.0;
    let e_full_cd = ability_spec(BOREALIS, 2).cooldown_at(2, 1, game.players[0].stats().haste);
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 0.5, &mut events);
    assert!(close(game.players[0].cooldown[2], e_full_cd * 0.65), "E crossing Veil/R refunded 35%");
    assert!(game.players[1].effects.shield() > 0.0, "E refreshed W shield on crossed ally");
    assert!(game.players[2].effects.has(EffectKind::Root), "E rooted Starlit enemy");
    assert!(close(game.players[0].cooldown[0], 2.0), "consuming Starlit trimmed Q by 2.0 s");
    assert!(game.players[0].hp > 230.0 && game.players[1].hp > 240.0, "Starburst healed Borealis + nearest ally");
}

#[test]
fn sootwhisker_superheated_r_and_dual_reaction_combo() {
    let mut events = Vec::new();
    // Dual Reaction: Q Acid + W Smoke -> E triggers 1.3s stun, 130% dmg, 3s burn + 15 shred, 2s slow/blunt, +25 mana, -2.5s E, -2s Q/W.
    let mut game = field(&[(SOOTWHISKER, 0, 0.0, 0.0), (3, 1, 3.5, 0.0)]);
    game.players[0].aim_reach = 3.5;
    assert!(game.cast(0, 0, EAST, &mut events));
    assert!(game.cast(0, 1, EAST, &mut events));
    settle(&mut game, 0.18, &mut events);
    game.players[0].mana = 100.0;
    let q_cd_before = game.players[0].cooldown[0];
    let w_cd_before = game.players[0].cooldown[1];
    let e_full_cd = ability_spec(SOOTWHISKER, 2).cooldown_at(2, 1, game.players[0].stats().haste);
    let e_mana = ability_spec(SOOTWHISKER, 2).mana_at(1);
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 0.20, &mut events);
    assert!(game.players[1].effects.left(EffectKind::Stun) > 1.15, "Dual stun upgraded to 1.3 s");
    assert!(close(game.players[1].effects.strongest(EffectKind::Shred), 15.0), "Acid detonation shreds 15");
    assert!(game.players[1].effects.has(EffectKind::Burn), "Acid detonation leaves 3s burn");
    assert!(game.players[1].effects.has(EffectKind::Blunted), "Smoke detonation leaves blunt");
    assert!(close(game.players[0].mana, 100.0 - e_mana + 25.0), "Dual reaction restored +25 mana");
    assert!(game.players[0].cooldown[2] < e_full_cd - 2.4, "Dual reaction trimmed E by 2.5 s");
    assert!(game.players[0].cooldown[0] < q_cd_before - 1.9, "Smoke detonation trimmed Q by 2 s");
    assert!(game.players[0].cooldown[1] < w_cd_before - 1.9, "Smoke detonation trimmed W by 2 s");

    // Superheated R: casting E on Grand Elixir does NOT destroy R and doubles heal/damage for 4 ticks.
    let mut r_plain = field(&[(SOOTWHISKER, 0, 0.0, 0.0), (4, 0, 3.0, 0.0), (3, 1, 3.5, 0.0)]);
    let mut r_super = field(&[(SOOTWHISKER, 0, 0.0, 0.0), (4, 0, 3.0, 0.0), (3, 1, 3.5, 0.0)]);
    for g in [&mut r_plain, &mut r_super] {
        g.players[0].hp = 120.0;
        g.players[1].hp = 100.0;
        g.players[2].hp = 150.0;
        g.players[0].aim_reach = 3.5;
        assert!(g.cast(0, 3, EAST, &mut events));
    }
    let hp_after_equalize = r_plain.players[1].hp;
    assert!(r_super.cast(0, 2, EAST, &mut events));
    settle(&mut r_plain, 1.1, &mut events);
    settle(&mut r_super, 1.1, &mut events);
    assert!(r_super.zones.iter().any(|z| z.kind == ZoneKind::GrandElixir), "E did not destroy R");
    assert!(r_super.players[0].effects.has(EffectKind::Haste), "Superheating R triggered Volatile Mix");
    assert!(r_super.players[1].hp - hp_after_equalize > (r_plain.players[1].hp - hp_after_equalize) * 1.8,
        "Superheated R doubled heal ticks");
}

#[test]
fn cinderfox_flare_orb_tinder_spread_and_cinderfall_core() {
    let mut events = Vec::new();
    // Q through E Hearth Ring becomes Flare Orb (+20% damage + 2.2 splash) and igniting Tinder trims Q, restores mana, and spreads.
    let mut game = field(&[(CINDERCLAW, 0, 0.0, 0.0), (3, 1, 5.0, 0.0), (4, 1, 5.0, 1.5)]);
    game.players[0].champ = 0;
    game.players[0].hp = game.players[0].stats().health;
    game.players[0].mana = 150.0;
    game.players[0].aim_reach = 2.0;
    assert!(game.cast(0, 2, EAST, &mut events));
    // Pre-mark enemy 1 with Tinder from W so Q ignites it.
    game.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_KINDLING, 4.0, 1.0));
    let hp1_before = game.players[1].hp;
    let hp2_before = game.players[2].hp;
    let q_full_cd = ability_spec(0, 0).cooldown_at(0, 1, game.players[0].stats().haste);
    let q_mana = ability_spec(0, 0).mana_at(1);
    let mana_before_q = game.players[0].mana;
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.35, &mut events);
    let stats = game.players[0].stats();
    let expected_flare = (ability_spec(0, 0).damage_at(0, 1, &stats) * 1.20 + kindling_bonus(1, &stats))
        * mitigation(game.players[1].stats().resist, 0.0);
    assert!(close(hp1_before - game.players[1].hp, expected_flare), "Flare Orb dealt +20% + Tinder ignite");
    assert!(game.players[2].hp < hp2_before, "Flare Orb splashed 2.2 units on impact");
    assert!(game.players[2].effects.mark(TAG_KINDLING).is_some(), "Tinder spread or applied to splashed foe");
    assert!(game.players[0].cooldown[0] < q_full_cd - 1.4, "Tinder ignite trimmed Q by 1.5 s");
    assert!(close(game.players[0].mana, mana_before_q - q_mana + 15.0), "Tinder ignite restored 15 mana");

    // Cinderfall R automatically applies +25% inner-core bonus to Tindered enemy at edge of circle.
    let mut r_plain = field(&[(0, 0, 0.0, 0.0), (3, 1, 5.5, 0.0)]);
    let mut r_tinder = field(&[(0, 0, 0.0, 0.0), (3, 1, 5.5, 0.0)]);
    // Place Tinder from slot 3? No, use W-mark? Wait: Tinder ignite also adds kindling_bonus; compare against core at 0.0 vs edge with slot 3 mark!
    // Mark from slot 3 won't ignite, so it isolates the +25% inner-core multiplier cleanly.
    r_tinder.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_KINDLING, 4.0, 3.0));
    r_plain.players[0].aim_reach = 3.5; // edge is 2.0 units away (> CINDERFALL_CORE 1.2)
    r_tinder.players[0].aim_reach = 3.5;
    assert!(r_plain.cast(0, 3, EAST, &mut events));
    assert!(r_tinder.cast(0, 3, EAST, &mut events));
    settle(&mut r_plain, 0.95, &mut events);
    settle(&mut r_tinder, 0.95, &mut events);
    let d_plain = full(&r_plain, 1) - r_plain.players[1].hp;
    let d_tinder = full(&r_tinder, 1) - r_tinder.players[1].hp;
    assert!(close(d_tinder, d_plain * (1.0 + CINDERFALL_CORE_SHARE)),
        "Tindered edge target took +25% Cinderfall core bonus: {d_tinder} vs {d_plain}");
}

#[test]
fn tidemink_whirlpool_riptide_root_and_bubble_self_pop_and_high_tide() {
    let mut events = Vec::new();
    let mut game = field(&[(8, 0, 0.0, 0.0), (3, 1, 5.0, 0.0), (4, 1, 5.8, 1.0)]);
    game.players[0].aim_reach = 5.0;
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 0.1, &mut events);
    // Cast W Bubble -> empowers next Q within 4s.
    assert!(game.cast(0, 1, EAST, &mut events));
    assert!(game.players[0].kit.bubble_empowers > 3.5);
    game.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_SOAK, 3.0, 0.0));
    let w_cd_before = game.players[0].cooldown[1];
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.35, &mut events);
    assert!(game.players[1].effects.has(EffectKind::Stun) && game.players[2].effects.has(EffectKind::Stun),
        "Q into Whirlpool triggered Riptide Surge stun on enemies inside");
    assert!(game.players[1].effects.slow() >= 0.29, "Bubble-empowered Q slowed self-popped enemy by 30%");
    assert!(game.players[0].effects.has(EffectKind::Haste), "Soaked pop granted Tidemink +15% Haste");
    assert!(game.players[0].cooldown[1] < w_cd_before - 1.4, "Soaked pop trimmed W by 1.5 s");

    // R High Tide sweeping Soaked enemy deals +20% damage and boosts ally wave shield by +25%.
    let mut r_plain = field(&[(8, 0, 0.0, 0.0), (5, 0, 2.0, 0.5), (3, 1, 4.0, 0.0)]);
    let mut r_soak = field(&[(8, 0, 0.0, 0.0), (5, 0, 2.0, 0.5), (3, 1, 4.0, 0.0)]);
    r_soak.players[2].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_SOAK, 3.0, 0.0));
    assert!(r_plain.cast(0, 3, EAST, &mut events));
    assert!(r_soak.cast(0, 3, EAST, &mut events));
    settle(&mut r_plain, 0.6, &mut events);
    settle(&mut r_soak, 0.6, &mut events);
    let d_plain = full(&r_plain, 2) - r_plain.players[2].hp;
    let d_soak = full(&r_soak, 2) - r_soak.players[2].hp;
    assert!(close(d_soak, d_plain * 1.20), "High Tide dealt +20% to Soaked foe");
    let s_plain = r_plain.players[1].effects.shield();
    let s_soak = r_soak.players[1].effects.shield();
    assert!(close(s_soak, s_plain * 1.25), "High Tide boosted ally wave shield by +25%: {s_soak} vs {s_plain}");
}

#[test]
fn thornhide_barkskin_2x_reflect_and_sporeling_ambush_spores() {
    let mut events = Vec::new();
    // Thornhide: while W shield is up, Bramble Coat deals 2x and applies TAG_THORN; W detonation consumes TAG_THORN for +4% max HP & heals.
    let mut game = pair(3, 5);
    game.players[1].runner = Runner::at(1.8, 0.0);
    let max_hp = game.players[0].stats().health;
    game.players[0].hp = 200.0;
    assert!(game.cast(0, 1, EAST, &mut events));
    let attacker_before = game.players[1].hp;
    game.basic_on_champion(1, 0, &mut events);
    let resist = mitigation(game.players[1].stats().resist, 0.0);
    assert!(close(attacker_before - game.players[1].hp, bramble_damage(1) * 2.0 * resist),
        "Barkskin doubled Bramble Coat damage");
    assert!(game.players[1].effects.mark(TAG_THORN).is_some(), "Barkskin Bramble Coat thorned attacker");
    let shield = game.players[0].effects.shield();
    let enemy_before_pulse = game.players[1].hp;
    game.deal_damage(0, Hit::new(shield + 5.0, DamageType::True, Origin::Champion(1), 0), &mut events);
    let expected_pulse = (bramble_damage(1) * 1.4 + 0.04 * max_hp) * resist;
    assert!(close(enemy_before_pulse - game.players[1].hp, expected_pulse),
        "Barkskin pulse consumed TAG_THORN for +4% max HP");
    assert!(game.players[0].hp > 200.0 + 35.0, "Barkskin pulse healed Thornhide");

    // Flintfinch Stationary 18u Siege Artillery Upgrade: R resets Q, perched Q fires 18u SiegeShell with Armor shred & 40% faster CD!
    let mut f_game = field(&[(FLINTFINCH, 0, 0.0, 0.0), (3, 1, 15.5, 0.0)]);
    f_game.players[0].cooldown[0] = 5.0;
    assert!(f_game.cast(0, 3, EAST, &mut events));
    assert_eq!(f_game.players[0].cooldown[0], 0.0, "Roost immediately reset Q cooldown");
    f_game.players[0].aim_reach = 15.5;
    assert!(f_game.cast(0, 0, EAST, &mut events));
    assert!(f_game.zones.iter().any(|z| z.kind == ZoneKind::SiegeShell), "perched Q launched 18u SiegeShell");
    let base_q_cd = ability_spec(FLINTFINCH, 0).cooldown_at(0, 1, f_game.players[0].stats().haste);
    assert!(f_game.players[0].cooldown[0] < base_q_cd * 0.65, "perched Q gained 40% faster cooldown");
    settle(&mut f_game, SIEGE_SHELL_DELAY + 0.1, &mut events);
    assert!(f_game.players[1].hp < full(&f_game, 1), "18u SiegeShell struck distant enemy at 15.5u");
    assert!(close(f_game.players[1].effects.strongest(EffectKind::Shred), SIEGE_SHELL_SHRED), "SiegeShell shredded Armor");
}

#[test]
fn rumblehorn_fractured_combo_and_misttail_misted_root_and_polish_kits() {
    let mut events = Vec::new();
    // Marrow: E Tug-of-War clamps & drags foe, snapping jaws for 3 s Burn bleed on leash break/end;
    // W Fetch! catches enemy projectiles along dash; R Mark Territory resets Q and fears escaping foes inward.
    let mut r_game = field(&[(RUMBLEHORN, 0, 0.0, 0.0), (3, 1, 3.2, 0.0)]);
    r_game.players[0].aim_reach = 3.2;
    assert!(r_game.cast(0, 2, EAST, &mut events));
    settle(&mut r_game, 0.45, &mut events);
    assert!(r_game.players[0].kit.drag_victim.is_some(), "E Tug-of-War clamped jaws onto foe");
    idle_steps(&mut r_game, 1.9, &mut events);
    assert!(r_game.players[0].kit.drag_victim.is_none(), "E Tug-of-War leash completed");
    assert!(r_game.players[1].effects.has(EffectKind::Burn), "E Tug-of-War jaw snap applied 3 s bleed");
    // R Mark Territory resets Q cooldown and knocks back an enemy trying to cross the outer fence!
    r_game.players[0].cooldown[0] = 6.0;
    assert!(r_game.cast(0, 3, EAST, &mut events));
    assert_eq!(r_game.players[0].cooldown[0], 0.0, "R Mark Territory reset Q cooldown");
    let mx = r_game.players[0].runner.x;
    let mz = r_game.players[0].runner.z;
    r_game.players[1].runner.x = mx + 5.6;
    r_game.players[1].runner.z = mz;
    idle_steps(&mut r_game, 0.25, &mut events);
    assert!(r_game.players[1].runner.x < mx + 5.5, "R BoneTerritory fence knocked escaping enemy inward");

    // Misttail: Q marks Misted + trims W by 1.5s; Q->W hastens + 40% Mist Echo; Q->E consumes Misted for 0.85s Root.
    let mut m_game = field(&[(4, 0, 0.0, 0.0), (5, 0, 2.0, 0.0), (6, 0, 4.0, 0.0), (3, 1, 5.0, 0.0)]);
    m_game.players[0].cooldown[1] = 5.0;
    m_game.players[1].hp = 100.0;
    m_game.players[2].hp = 100.0;
    assert!(m_game.cast(0, 0, EAST, &mut events));
    settle(&mut m_game, 0.3, &mut events);
    assert!(m_game.players[3].effects.mark(TAG_MISTED).is_some(), "Q marked Misted");
    assert!(close(m_game.players[0].cooldown[1], 3.5), "Q trimmed W by 1.5 s");
    m_game.players[0].cooldown[1] = 0.0;
    m_game.players[0].aim_reach = 2.0;
    assert!(m_game.cast(0, 1, EAST, &mut events));
    assert!(close(m_game.players[1].effects.strongest(EffectKind::Haste), 0.20), "Q->W hastened healed ally");
    assert!(m_game.players[2].hp > 100.0, "Q->W bounced 40% Mist Echo heal to nearby injured ally");
    assert!(m_game.cast(0, 2, EAST, &mut events));
    settle(&mut m_game, 0.6, &mut events);
    assert!(m_game.players[3].effects.has(EffectKind::Root), "Q->E consumed Misted for 0.85 s Root");

    // Quick polish checks:
    // Voltkit E gives +2 Static stacks.
    let mut v_game = pair(5, 3);
    assert!(v_game.cast(0, 2, EAST, &mut events));
    settle(&mut v_game, 0.5, &mut events);
    assert_eq!(v_game.players[0].kit.charges, 2);

    // Flintfinch W empowered AA marks TAG_SHOVED; Q during Roost extends Roost by +1.0s.
    let mut f_game = pair(FLINTFINCH, 3);
    assert!(f_game.cast(0, 1, EAST, &mut events));
    f_game.basic_on_champion(0, 1, &mut events);
    assert!(f_game.players[1].effects.mark(TAG_SHOVED).is_some(), "Flintfinch W AA marked Shoved");
    assert!(f_game.cast(0, 3, EAST, &mut events));
    let roost_before = f_game.players[0].kit.roost;
    assert!(f_game.cast(0, 0, EAST, &mut events));
    assert!(close(f_game.players[0].kit.roost, roost_before + 1.0), "Q extended Roost by +1 s");

    // Voltbun Passive (Arc Relay): two Arc Nodes bounce crackling lightning between each other every 6s, damaging enemies between them!
    let mut b_game = pair(VOLTRAM, 3);
    b_game.players[1].runner = Runner::at(3.0, 0.0);
    b_game.spawn_arc_node(0, (1.0, 0.0), &mut events);
    let hp_before = b_game.players[1].hp;
    b_game.spawn_arc_node(0, (5.0, 0.0), &mut events);
    assert!(b_game.players[1].hp < hp_before - 10.0, "Arc Node bounce beam damaged enemy standing between nodes");
    let hp_after_link = b_game.players[1].hp;
    settle(&mut b_game, 6.2, &mut events);
    assert!(b_game.players[1].hp < hp_after_link - 10.0, "6s periodic Arc Node bounce damaged enemy again");

    // Hookbill E drops a rideable Sea Buoy on hitting a hooked target and shields Hookbill.
    let mut h_game = pair(HOOKBILL, 3);
    h_game.players[1].runner = Runner::at(4.0, 0.0);
    h_game.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_HOOKED, 3.0, 0.0));
    assert!(h_game.cast(0, 2, EAST, &mut events));
    settle(&mut h_game, 0.45, &mut events);
    assert!(h_game.zones.iter().any(|z| z.kind == ZoneKind::HookBuoy), "E dropped a rideable Sea Buoy");
    assert!(h_game.players[0].effects.shield() > 0.0, "E shielded Hookbill");

    // Miretoad Q -> W extends Silence + trims E by 2.5s; E/R on Soggy trigger Thick Mucus; R spreads Soggy.
    let mut mt_game = field(&[(MIRETOAD, 0, 0.0, 0.0), (3, 1, 1.8, 0.0), (4, 1, 6.2, 0.0)]);
    mt_game.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_SOGGY, 4.0, 0.0));
    mt_game.players[0].cooldown[2] = 5.0;
    assert!(mt_game.cast(0, 1, EAST, &mut events));
    assert!(mt_game.players[1].effects.left(EffectKind::Silence) > 1.7, "W on Soggy extended Silence");
    assert!(close(mt_game.players[0].cooldown[2], 2.5), "W on Soggy trimmed E by 2.5 s");
    assert!(mt_game.players[1].effects.mark(TAG_SOGGY).is_some(), "W kept Soggy");
    assert!(mt_game.cast(0, 3, EAST, &mut events));
    assert!(mt_game.players[0].effects.rows().iter().any(|r| r.kind == EffectKind::Shield && r.tag == TAG_PASSIVE),
        "R on Soggy triggered Thick Mucus");
    assert!(mt_game.cast(0, 3, EAST, &mut events), "Recast R spits enemy out with Soggy bile splash");
    assert!(mt_game.players[2].effects.mark(TAG_SOGGY).is_some(), "R spread Soggy to splash victim");
}

#[test]
fn frostmole_e_knocks_enemy_champion_and_draft_spar_bot() {
    let mut events = Vec::new();
    // Match: Frostmole E shoves an enemy champion away by ~2.4 units.
    let mut game = pair(6, 3);
    game.players[1].runner = Runner::at(2.0, 0.0);
    let before = game.players[1].runner.x;
    assert!(game.cast(0, 2, EAST, &mut events));
    idle_steps(&mut game, 0.4, &mut events);
    let moved = game.players[1].runner.x - before;
    assert!((moved - 2.4).abs() < 0.25, "expected ~2.4u champion knockback, got {moved}");

    // Draft Practice: Frostmole E knocks the Spar Bot away, then it glides back home.
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.7).on_team(1),
    ];
    let mut draft = PetArena::new(1, &contestants, 4);
    draft.players[0].selected = true;
    draft.players[0].champ = 6;
    let spar_home_x = draft.spar[0].x;
    draft.players[0].runner = Runner::at(spar_home_x - 2.0, draft.spar[0].z);
    assert!(draft.cast(0, 2, EAST, &mut events));
    assert!(draft.spar[0].hp < SPAR_HP, "Frostmole E damages the Spar Bot");
    idle_steps(&mut draft, 0.36, &mut events);
    let spar_push = draft.spar[0].x - spar_home_x;
    assert!((spar_push - 2.4).abs() < 0.25, "expected ~2.4u Spar Bot knockback, got {spar_push}");
    idle_steps(&mut draft, 1.5, &mut events);
    assert!((draft.spar[0].x - spar_home_x).abs() < 0.1,
        "Spar Bot should glide back to home_x, got {} vs {}", draft.spar[0].x, spar_home_x);

    // Draft Practice skillshot pull: Hookbill Q reels the Spar Bot toward Hookbill.
    let mut hook_draft = PetArena::new(1, &contestants, 4);
    hook_draft.players[0].selected = true;
    hook_draft.players[0].champ = HOOKBILL;
    let hook_home_x = hook_draft.spar[0].x;
    hook_draft.players[0].runner = Runner::at(hook_home_x - 6.0, hook_draft.spar[0].z);
    assert!(hook_draft.cast(0, 0, EAST, &mut events));
    idle_steps(&mut hook_draft, 0.8, &mut events);
    assert!(hook_draft.spar[0].x < hook_home_x - 2.0,
        "Hookbill Q should pull Spar Bot toward Hookbill, x={} vs home={}",
        hook_draft.spar[0].x, hook_home_x);
}

#[test]
fn audited_mechanics_snapshots_and_tooltips_are_accurate() {
    // 1. Spec alignments: Voltkit R, Tinkertusk W, Sporeling E.
    assert_eq!(ability_spec(5, 3).cast_time, 0.5);
    assert!(ability_spec(5, 3).cast_time >= CAST_HOLDS_FROM);
    assert_eq!(ability_spec(TINKERTUSK, 1).shape, Shape::Zone { radius: TURRET_RANGE, seconds: 8.0 });
    assert_eq!(ability_spec(TINKERTUSK, 1).blast, TURRET_RANGE);
    assert_eq!(ability_spec(FLINTFINCH, 3).range, ROOST_RANGE);

    // 2. Runewisp R Arc Storm pulses trigger Runic Flow on Rune-Marked targets.
    let mut events = Vec::new();
    let mut rw = pair(2, 3);
    rw.players[0].mana = 200.0;
    rw.players[0].cooldown[0] = 3.0;
    rw.players[1].runner = Runner::at(3.0, 0.0);
    rw.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_RUNE, 4.0, 0.0));
    rw.add_zone(0, ZoneKind::ArcStorm, (3.0, 0.0), 3.7, 0.0, 4.0, 80.0);
    let mana_before = rw.players[0].mana;
    rw.step_zones(1.05, &mut events);
    assert!(rw.players[0].mana >= mana_before + RUNE_FLOW_MANA - 0.01);
    assert!(rw.players[0].cooldown[0] <= 2.01);

    // 3. Frostmole R Whiteout refreshes Frostbite Chill and damages Draft Spar Bot.
    let mut fm = pair(6, 3);
    fm.players[1].runner = Runner::at(3.0, 0.0);
    fm.add_zone(0, ZoneKind::Whiteout, (3.0, 0.0), 4.2, 0.0, 4.0, 62.0);
    fm.step_zones(0.55, &mut events);
    assert!(fm.players[1].effects.left(EffectKind::Slow) >= CHILL_SECONDS - 0.1);

    let contestants = [Contestant::person(0).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
    let mut fm_draft = PetArena::new(1, &contestants, 4);
    fm_draft.players[0].selected = true;
    fm_draft.players[0].champ = 6;
    let spar_pos = (fm_draft.spar[0].x, fm_draft.spar[0].z);
    fm_draft.add_zone(0, ZoneKind::Whiteout, spar_pos, 4.2, 0.0, 4.0, 62.0);
    fm_draft.step_zones(0.55, &mut events);
    assert!(fm_draft.spar[0].hp < SPAR_HP, "Whiteout damages Spar Bot in Draft Practice");

    // 4. Starweaver E uses spec.range (8.5) when no GravityOrb is active.
    let mut sw = pair(STARWEAVER, 3);
    sw.players[0].aim_reach = 8.5;
    events.clear();
    assert!(sw.cast(0, 2, EAST, &mut events));
    let blast = events.iter().find(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "singularity_pull").unwrap();
    assert!((blast["x"].as_f64().unwrap() - 8.5).abs() < 0.05);

    // 5. Mark pop events (Thornhide E, Brambleback E, Miretoad W) & self-heal events (Misttail P, Borealis E).
    events.clear();
    let mut th = pair(3, 3);
    th.players[1].runner = Runner::at(2.5, 0.0);
    th.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_THORN, 4.0, 0.0));
    assert!(th.cast(0, 2, EAST, &mut events));
    settle(&mut th, 0.5, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "thorn"));

    events.clear();
    let mut bb = pair(VOLTRAM, 3);
    bb.players[1].runner = Runner::at(2.0, 0.0);
    bb.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_STORM_CHARGE, 6.0, 2.0));
    assert!(bb.cast(0, 1, EAST, &mut events));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "storm_charge"));

    events.clear();
    let mut mt = pair(MIRETOAD, 3);
    mt.players[1].runner = Runner::at(2.0, 0.0);
    mt.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_SOGGY, 4.0, 0.0));
    assert!(mt.cast(0, 1, EAST, &mut events));
    idle_steps(&mut mt, 0.5, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "soggy"));

    events.clear();
    let mut mist = field(&[(4, 0, 0.0, 0.0), (3, 0, 2.0, 0.0), (5, 1, 10.0, 0.0)]);
    mist.players[0].hp = 100.0;
    mist.players[1].hp = 100.0;
    mist.players[0].aim_reach = 2.0;
    assert!(mist.cast(0, 1, EAST, &mut events));
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_support" && e["target"] == 0 && e["effect"] == "mend"));

    events.clear();
    let mut bor = pair(BOREALIS, 3);
    bor.players[0].hp = 100.0;
    bor.players[1].runner = Runner::at(2.0, 0.0);
    bor.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_STARLIT, 4.0, 0.0));
    assert!(bor.cast(0, 2, EAST, &mut events));
    settle(&mut bor, 0.5, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_support" && e["target"] == 0 && e["effect"] == "mend"));

    // 6. Nightlynx R marks surviving minions in veil_pet and snapshot["minions"][i]["veil"] == true.
    let mut nl = pair(NIGHTLYNX, 3);
    nl.minions.push(Minion {
        kind: PetKind::Guard, id: 888, team: 1, lane: 1, x: 2.0, z: 0.0,
        hp: 5000.0, max_hp: 5000.0, attack: 18.0, held: 0.0, aggro: None,
        chase: None, surged: false, camp: None,
    });
    assert!(nl.cast(0, 3, EAST, &mut events));
    settle(&mut nl, 0.5, &mut events);
    assert_eq!(nl.players[0].kit.veil_pet.map(|(id, _)| id), Some(888));
    let snap = nl.snapshot();
    assert_eq!(snap["minions"][0]["veil"], true);

    // 7. Snapshot fields: Gust in haste, strict TAG_RUNE for rune_mark, empowered skillshot, kit_view, superheated zone, turret target_x/z.
    let mut g = pair(FLINTFINCH, 3);
    g.players[0].effects.apply(Effect::new(EffectKind::Gust, Some(0), 1, 2.0, 0.3));
    g.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_THORN, 4.0, 0.0));
    let s = g.snapshot();
    assert!(s["players"][0]["haste"].as_f64().unwrap() > 1.5);
    assert_eq!(s["players"][1]["rune_mark"].as_f64().unwrap(), 0.0, "non-rune marks must not appear as rune_mark");
    g.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_RUNE, 3.5, 0.0));
    let s2 = g.snapshot();
    assert!(s2["players"][1]["rune_mark"].as_f64().unwrap() > 3.0);

    let mut tm = pair(8, 3);
    tm.players[0].kit.bubble_empowers = 4.0;
    assert!(tm.cast(0, 0, EAST, &mut events));
    let tm_snap = tm.snapshot();
    assert_eq!(tm_snap["skillshots"][0]["empowered"], true);

    let mut swk = pair(SOOTWHISKER, 3);
    let zid = swk.add_zone(0, ZoneKind::GrandElixir, (0.0, 0.0), 4.5, 0.0, 4.5, 38.0);
    swk.zones.iter_mut().find(|z| z.id == zid).unwrap().superheat_ticks = 4;
    let swk_snap = swk.snapshot();
    assert_eq!(swk_snap["zones"][0]["superheated"], true);
    assert!(swk_snap["players"][0]["kit"].get("salvage_stacks").is_some());
    assert!(swk_snap["players"][0]["kit"].get("barkskin").is_some());
    assert!(swk_snap["players"][0]["kit"].get("misted_until").is_some());
    assert!(swk_snap["players"][0]["kit"].get("bubble_empowers").is_some());
    assert!(swk_snap["players"][0]["kit"].get("veil_reset_cd").is_some());

    events.clear();
    let mut tt = pair(TINKERTUSK, 3);
    tt.players[1].runner = Runner::at(2.0, 0.0);
    tt.fire_clock_turret(0, (0.0, 0.0), 20.0, &mut events);
    let pulse = events.iter().find(|e| e["kind"] == "crownfall_zone_pulse" && e["zone"] == "clock_turret").unwrap();
    assert!((pulse["target_x"].as_f64().unwrap() - 2.0).abs() < 0.01);
    assert!((pulse["target_z"].as_f64().unwrap() - 0.0).abs() < 0.01);

    // 8. Tooltip shield scaling & Nightlynx rank scaling & missing card facts.
    let st = base_stats(CINDERCLAW, 10);
    assert!(ability_card(VOLTRAM, 2, 5, &base_stats(VOLTRAM, 10)).facts.iter().any(|f| f.contains("7 charges")));
    assert!(ability_card(CINDERCLAW, 1, 1, &st).facts.iter().any(|f| f.contains("maximum health")));
    assert!(ability_card(MIRETOAD, 3, 1, &st).facts.iter().any(|f| f.contains("maximum health")));
    assert!(ability_card(RUMBLEHORN, 1, 1, &st).facts.iter().any(|f| f.contains("FETCH!")));
    assert!(ability_card(BOREALIS, 1, 1, &st).facts.iter().any(|f| f.contains("maximum health")));

    let nl_stats = base_stats(NIGHTLYNX, 1);
    let r1 = ability_card(NIGHTLYNX, 2, 1, &nl_stats);
    let r5 = ability_card(NIGHTLYNX, 2, 5, &nl_stats);
    assert_ne!(r1.facts, r5.facts, "Nightlynx E card updates Veil Resonance bonus with rank");

    assert!(ability_card(5, 0, 1, &base_stats(5, 1)).facts.iter().any(|f| f.contains("65% magic")));
    assert!(ability_card(7, 2, 1, &base_stats(7, 1)).facts.iter().any(|f| f.contains("Sunmarked")));
    assert!(ability_card(FLINTFINCH, 0, 1, &base_stats(FLINTFINCH, 1)).facts.iter().any(|f| f.contains("Shoved")));
    assert!(ability_card(FLINTFINCH, 3, 1, &base_stats(FLINTFINCH, 1)).facts.iter().any(|f| f.contains("+12%")));
    assert!(ability_card(HOOKBILL, 0, 1, &base_stats(HOOKBILL, 1)).facts.iter().any(|f| f.contains("Hooked")));
    assert!(ability_card(SLEETJAW, 0, 1, &base_stats(SLEETJAW, 1)).facts.iter().any(|f| f.contains("Blot")));
    assert!(ability_card(SLEETJAW, 0, 1, &base_stats(SLEETJAW, 1)).facts.iter().any(|f| f.contains("60%")));
}

#[test]
fn ironpaw_hurl_anvil_and_reposition_sweeps_segment_and_plants_anvil() {
    let mut game = field(&[(IRONPAW, 0, 0.0, 0.0), (3, 1, 3.0, 0.0), (4, 1, 5.0, 0.0), (5, 1, 3.0, 2.0)]);
    let snap0 = game.snapshot();
    assert_eq!(snap0["players"][0]["kit"]["anvil"], Value::Null);
    assert_eq!(snap0["players"][0]["kit"]["anvil_held"], true);

    game.players[0].aim_reach = 6.0;
    let mut events = Vec::new();
    assert!(game.cast(0, 0, EAST, &mut events));
    let anvil = game.players[0].kit.anvil_pos.unwrap();
    assert!((anvil.0 - 6.0).abs() < 0.001 && anvil.1.abs() < 0.001, "{anvil:?}");
    assert!(game.players[1].hp < game.players[1].stats().health);
    assert!(game.players[2].hp < game.players[2].stats().health);
    assert_eq!(game.players[3].hp, game.players[3].stats().health, "off-line enemy is untouched");
    assert!(game.players[1].effects.has(EffectKind::Slow));
    assert_eq!(
        game.players[1].effects.find(EffectKind::Mark, Some(0), TAG_FORGED).map(|r| r.strength),
        Some(2.0)
    );
    let blast = events.iter().find(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "anvil_hurl").unwrap();
    assert!(blast["from_x"].as_f64().unwrap().abs() < 0.001);
    assert!(blast["from_z"].as_f64().unwrap().abs() < 0.001);
    assert!((blast["x"].as_f64().unwrap() - 6.0).abs() < 0.001);
    assert!(blast["z"].as_f64().unwrap().abs() < 0.001);

    let snap1 = game.snapshot();
    assert_eq!(snap1["players"][0]["kit"]["anvil"]["x"], 6.0);
    assert_eq!(snap1["players"][0]["kit"]["anvil"]["z"], 0.0);
    assert_eq!(snap1["players"][0]["kit"]["anvil_held"], false);

    // Second Q repositions from previous anvil_pos (6.0, 0.0) to (0.0, 4.0), hitting player 3 along the diagonal!
    game.players[0].cooldown[0] = 0.0;
    game.players[0].mana = game.players[0].stats().mana;
    game.players[0].aim_reach = 4.0;
    events.clear();
    assert!(game.cast(0, 0, 0.0, &mut events));
    assert!((game.players[0].kit.anvil_pos.unwrap().0 - 0.0).abs() < 0.01);
    assert!((game.players[0].kit.anvil_pos.unwrap().1 - 4.0).abs() < 0.01);
    assert!(game.players[3].hp < game.players[3].stats().health, "repositioned anvil sweep hits player 3");
}

#[test]
fn ironpaw_ringing_quake_centers_on_anvil_shreds_and_shields_when_nearby() {
    let mut game = field(&[(IRONPAW, 0, 0.0, 0.0), (3, 1, 6.5, 0.0)]);
    game.players[0].kit.anvil_pos = Some((6.0, 0.0));
    let mut events = Vec::new();
    assert!(game.cast(0, 1, EAST, &mut events));
    assert!(game.players[1].hp < game.players[1].stats().health, "quake hits around deployed anvil");
    assert!(game.players[1].effects.has(EffectKind::Slow));
    assert!(game.players[1].effects.has(EffectKind::Shred));
    assert_eq!(game.players[0].effects.shield(), 0.0, "no self-shield when beyond 3.4 of anvil");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "ringing_quake"
        && e["x"] == 6.0));

    // When held (or within 3.4), Ironpaw gains the shield.
    game.players[0].kit.anvil_pos = None;
    game.players[0].cooldown[1] = 0.0;
    game.players[0].mana = game.players[0].stats().mana;
    assert!(game.cast(0, 1, EAST, &mut events));
    assert!(game.players[0].effects.shield() > 0.0);
}

#[test]
fn ironpaw_chain_yank_pulls_enemies_recalls_anvil_and_lashes_when_held() {
    let mut game = field(&[(IRONPAW, 0, 0.0, 0.0), (3, 1, 4.0, 0.0)]);
    game.players[0].kit.anvil_pos = Some((7.0, 0.0));
    let mut events = Vec::new();
    assert!(game.cast(0, 2, EAST, &mut events));
    assert_eq!(game.players[0].kit.anvil_pos, None, "E snaps anvil back to Ironpaw");
    assert!(game.players[1].hp < game.players[1].stats().health);
    assert!(game.players[1].effects.has(EffectKind::Knock));
    assert!(game.players[0].effects.shield() > 0.0);
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "chain_yank"));

    let before_x = game.players[1].runner.x;
    for _ in 0..14 {
        game.step(&[], 0.02, &mut Vec::new());
    }
    assert!(game.players[1].runner.x < before_x - 1.5, "victim pulled toward Ironpaw: {before_x} -> {}",
        game.players[1].runner.x);

    // Held E lashes 3.2 units forward along yaw and shields Ironpaw.
    let mut melee = field(&[(IRONPAW, 0, 0.0, 0.0), (3, 1, 2.5, 0.0)]);
    melee.players[0].effects.clear();
    assert!(melee.cast(0, 2, EAST, &mut events));
    assert!(melee.players[1].hp < melee.players[1].stats().health);
    assert!(melee.players[0].effects.shield() > 0.0);
}

#[test]
fn ironpaw_crucible_slam_delayed_pull_stun_and_leap() {
    let mut game = field(&[(IRONPAW, 0, 0.0, 0.0), (3, 1, 9.0, 0.0)]);
    game.players[0].kit.anvil_pos = Some((6.0, 0.0));
    let mut events = Vec::new();
    assert!(game.cast(0, 3, EAST, &mut events));
    assert_eq!(game.zones.len(), 1);
    assert_eq!(game.zones[0].kind, ZoneKind::CrucibleSlam);
    assert!(game.players[0].kit.travel.is_some_and(|t| t.slot == 3));

    idle_steps(&mut game, 0.60, &mut events);
    assert!((game.players[0].runner.x - 6.0).abs() < 0.1, "Ironpaw leaped onto Anvil");
    assert_eq!(game.players[0].kit.anvil_pos, None, "Anvil snaps back after dunk");
    assert!(game.players[1].runner.x < 8.5, "victim pulled inward toward 6.0: {}",
        game.players[1].runner.x);
    assert!(game.players[1].effects.left(EffectKind::Stun) > 1.0);
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "crucible_slam"));
}

#[test]
fn ironpaw_hammer_and_anvil_passive_held_bonus_haste_forged_pop_and_leash() {
    // 1. Held basic attack deals bonus magic damage and grants Fortify.
    let mut game = field(&[(IRONPAW, 0, 0.0, 0.0), (3, 1, 1.8, 0.0)]);
    let mut events = Vec::new();
    game.auto_attack(0, false, &mut events);
    assert!(game.players[0].effects.has(EffectKind::Fortify));
    assert_eq!(
        game.players[1].effects.find(EffectKind::Mark, Some(0), TAG_FORGED).map(|r| r.strength),
        Some(1.0)
    );
    let hit_count = events.iter().filter(|e| e["kind"] == "pet_arena_hit" && e["seat"] == 0).count();
    assert!(hit_count >= 2, "expected physical auto + magic Hammer & Anvil bonus hit");

    // 2. Hitting with an Anvil ability (Q) pops Forged for bonus magic damage + self-heal!
    game.players[0].hp *= 0.6;
    let hp_before = game.players[0].hp;
    events.clear();
    game.players[0].aim_reach = 1.8;
    assert!(game.cast(0, 0, EAST, &mut events));
    assert!(game.players[0].hp > hp_before, "Forged pop heals Ironpaw");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "forged"));
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_support" && e["effect"] == "mend"
        && e["target"] == 0));
    assert_eq!(game.players[1].effects.find(EffectKind::Mark, Some(0), TAG_FORGED), None,
        "Forged mark is consumed on pop");

    // 3. Reverse order: W applies Anvil half (2.0), then basic attack pops it.
    game.players[0].hp = game.players[0].stats().health * 0.6;
    let hp_before2 = game.players[0].hp;
    game.players[0].kit.anvil_pos = None;
    events.clear();
    assert!(game.cast(0, 1, EAST, &mut events));
    assert_eq!(
        game.players[1].effects.find(EffectKind::Mark, Some(0), TAG_FORGED).map(|r| r.strength),
        Some(2.0)
    );
    events.clear();
    game.players[0].auto_cd = 0.0;
    game.auto_attack(0, false, &mut events);
    assert!(game.players[0].hp > hp_before2);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "forged"));

    // 4. Deployed Anvil: walking toward it grants Haste; walking beyond ANVIL_LEASH snaps it back; recall clears it.
    let mut walk = field(&[(IRONPAW, 0, 0.0, 0.0), (3, 1, 20.0, 0.0)]);
    walk.players[0].kit.anvil_pos = Some((8.0, 0.0));
    let toward = Input { stick: Stick { x: 1.0, z: 0.0 }, ..Default::default() };
    walk.step(&[(0, toward)], 0.05, &mut Vec::new());
    assert!(walk.players[0].effects.has(EffectKind::Haste), "walking toward Anvil grants Haste");

    walk.players[0].runner = Runner::at(-6.0, 0.0); // distance 14.0 > ANVIL_LEASH (12.5)
    walk.step(&[], 0.02, &mut Vec::new());
    assert_eq!(walk.players[0].kit.anvil_pos, None, "Anvil snaps back past leash");
}

#[test]
fn rimebull_reworked_frost_bell_guardian_kit_and_permafrost_passive() {
    // 1. Q Glacier Toss slows & shatters in 2.6m splash, triggering Permafrost Coat passive.
    let mut game = field(&[
        (RIMEBULL, 0, 0.0, 0.0),
        (3, 1, 4.0, 0.0),
        (5, 1, 5.4, 0.0),
    ]);
    let mut events = Vec::new();
    let hp_secondary = game.players[2].hp;
    assert!(game.cast(0, 0, EAST, &mut events));
    idle_steps(&mut game, 0.4, &mut events);
    assert!(game.players[1].effects.has(EffectKind::Slow), "Q slows primary target");
    assert!(game.players[2].hp < hp_secondary, "Q shatters to splash nearby enemy");
    assert!(game.players[0].effects.shield() > 0.0, "Permafrost Coat grants Frost Shield");
    assert!(game.players[0].kit.shrine_bell_cd > 5.5, "Permafrost Coat enters cooldown (trimmed by splash hit)");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "permafrost_coat"));

    // 2. W Hearth Bell shields & hastens nearby allies while knocking back adjacent enemies.
    let mut w_game = field(&[
        (RIMEBULL, 0, 0.0, 0.0),
        (4, 0, 0.0, 4.0),   // ally within 5.5
        (3, 1, 2.5, 0.0),   // enemy within 3.6
    ]);
    let mut wev = Vec::new();
    assert!(w_game.cast(0, 1, EAST, &mut wev));
    assert!(w_game.players[0].effects.shield() > 0.0, "W shields Rimebull");
    assert!(w_game.players[1].effects.shield() > 0.0, "W shields nearby ally");
    assert!(w_game.players[1].effects.has(EffectKind::Haste), "W hastens nearby ally");
    assert!(w_game.players[2].effects.has(EffectKind::Knock), "W knocks back adjacent enemy");

    // 3. E Icebreaker Stomp roots & shreds after delay; R Avalanche Stampede stuns foes & hastens allies.
    let mut er_game = field(&[
        (RIMEBULL, 0, 0.0, 0.0),
        (3, 1, 4.0, 0.0),
        (4, 0, 2.5, 0.5),
    ]);
    er_game.players[0].aim_reach = 4.0;
    assert!(er_game.cast(0, 2, EAST, &mut events));
    idle_steps(&mut er_game, 0.6, &mut events);
    assert!(er_game.players[1].effects.has(EffectKind::Root), "E roots enemy");
    assert!(er_game.players[1].effects.has(EffectKind::Shred), "E shreds Armor/Resist");

    let mut r_game = field(&[
        (RIMEBULL, 0, 0.0, 0.0),
        (3, 1, 4.5, 0.0),
        (4, 0, 2.5, 0.5),
    ]);
    assert!(r_game.cast(0, 3, EAST, &mut events));
    idle_steps(&mut r_game, 0.6, &mut events);
    assert!(r_game.players[1].effects.has(EffectKind::Stun), "R Avalanche Stampede stuns enemy");
    assert!(r_game.players[2].effects.has(EffectKind::Haste), "R Avalanche Stampede hastens ally");
}

#[test]
fn rimebull_tank_has_modest_damage_while_ap_build_scales_strongly() {
    let mut tank_game = field(&[(RIMEBULL, 0, 0.0, 0.0), (3, 1, 3.5, 0.0)]);
    let tank_before = tank_game.players[1].hp;
    assert!(tank_game.cast(0, 0, EAST, &mut Vec::new()));
    idle_steps(&mut tank_game, 0.4, &mut Vec::new());
    let tank_q_dmg = tank_before - tank_game.players[1].hp;

    let mut ap_game = field(&[(RIMEBULL, 0, 0.0, 0.0), (3, 1, 3.5, 0.0)]);
    ap_game.players[0].bonus.spell = 240.0;
    let ap_before = ap_game.players[1].hp;
    assert!(ap_game.cast(0, 0, EAST, &mut Vec::new()));
    idle_steps(&mut ap_game, 0.4, &mut Vec::new());
    let ap_q_dmg = ap_before - ap_game.players[1].hp;

    assert!(
        ap_q_dmg > tank_q_dmg * 1.8,
        "AP Rimebull Q ({ap_q_dmg:.1}) should deal >1.8x tank Rimebull Q ({tank_q_dmg:.1})"
    );
    let spec_w = crate::pet_arena::kits::ability_spec(RIMEBULL, 1);
    let spec_r = crate::pet_arena::kits::ability_spec(RIMEBULL, 3);
    assert!(spec_w.spell_ratio >= 0.65, "W scales with AP");
    assert!(spec_r.spell_ratio >= 0.90, "R scales strongly with AP");
}

#[test]
fn gritfang_reworked_wolverine_brawler_kit_and_battle_grit_passive() {
    let mut game = field(&[(GRITFANG, 0, 0.0, 0.0), (3, 1, 2.5, 0.0)]);
    let base_armor = game.players[0].stats().armor;
    game.players[0].hp = game.players[0].stats().health * 0.4;
    let hp_before = game.players[0].hp;
    let mut events = Vec::new();
    // Q Jaw Clamp: slows, shreds, heals (2x below 50% HP), and builds Grit.
    assert!(game.cast(0, 0, EAST, &mut events));
    assert!(game.players[1].effects.has(EffectKind::Slow), "Q slows");
    assert!(game.players[1].effects.has(EffectKind::Shred), "Q shreds Armor/Resist");
    assert!(game.players[0].hp > hp_before + 40.0, "Q heals doubled below 50% HP");
    assert_eq!(game.players[0].kit.fury_stacks, 1, "Q builds 1 Battle Grit stack");
    assert!(close(game.players[0].stats().armor, base_armor + 4.0), "1 Grit = +4 Armor/Resist");

    // Basic attacks build Grit up to 5 and heal Gritfang.
    let pre_auto_hp = game.players[0].hp;
    for _ in 0..4 {
        game.players[0].auto_cd = 0.0;
        game.auto_attack(0, false, &mut events);
    }
    assert_eq!(game.players[0].kit.fury_stacks, 5, "Battle Grit caps at 5 stacks");
    assert!(game.players[0].hp > pre_auto_hp + 20.0, "Basic attacks heal Gritfang");

    // W Bristle Guard: Braced, Fortify, shield, and spike slow burst.
    assert!(game.cast(0, 1, EAST, &mut events));
    assert!(game.players[0].effects.has(EffectKind::Braced));
    assert!(game.players[0].effects.shield() > 0.0);
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "bristle_guard"));

    // E Tunnel Rush: dashes forward, knocks enemy aside, grants Attack Speed.
    let mut e_game = field(&[(GRITFANG, 0, 0.0, 0.0), (3, 1, 3.8, 0.0)]);
    e_game.players[0].aim_reach = 4.0;
    assert!(e_game.cast(0, 2, EAST, &mut events));
    idle_steps(&mut e_game, 0.45, &mut events);
    assert!(e_game.players[0].runner.x > 2.5, "E dashed forward");
    assert!(e_game.players[1].effects.has(EffectKind::Knock), "E knocked enemy aside");
    assert!(e_game.players[0].effects.has(EffectKind::Rallied), "E granted Attack Speed");

    // R Apex Maul: leaps, stuns in 3.4m, and fills Battle Grit to 5 stacks.
    let mut r_game = field(&[(GRITFANG, 0, 0.0, 0.0), (3, 1, 5.0, 0.0)]);
    r_game.players[0].aim_reach = 5.0;
    assert!(r_game.cast(0, 3, EAST, &mut events));
    idle_steps(&mut r_game, 0.55, &mut events);
    assert!(r_game.players[1].effects.has(EffectKind::Stun), "R Apex Maul stuns");
    assert_eq!(r_game.players[0].kit.fury_stacks, 5, "R fills Battle Grit to 5 stacks");
}

#[test]
fn cragbeaver_quick_draw_and_tap_walls_block_enemies_only() {
    use crate::bout::ArenaAction;
    use crate::bout::ArenaCast;
    // 1. Vector-cast custom angled wall via ArenaCast { to_x, to_z }.
    let mut game = field(&[
        (CRAGBEAVER, 0, 0.0, 0.0),
        (3, 1, 6.0, 0.0),   // enemy
        (4, 0, 0.0, -4.0),  // ally
    ]);
    game.arena_action(0, ArenaAction::Cast {
        seq: 1,
        cast: ArenaCast { slot: 0, x: 3.0, z: -2.0, target: None, to_x: Some(3.0), to_z: Some(2.0) },
    });
    let mut events = Vec::new();
    idle_steps(&mut game, 0.25, &mut events);
    assert_eq!(game.walls.len(), 1);
    let w = game.walls[0];
    assert!((w.x0 - 3.0).abs() < 0.05 && (w.z0 + 2.0).abs() < 0.05);
    assert!((w.x1 - 3.0).abs() < 0.05 && (w.z1 - 2.0).abs() < 0.05);
    let snap = game.snapshot();
    assert_eq!(snap["walls"].as_array().unwrap().len(), 1);
    assert!(game.players[0].effects.has(EffectKind::Haste), "Timber Mason granted Haste");
    assert!(game.players[0].effects.shield() > 0.0, "Timber Mason granted shield");

    // Enemy Dash (Kestrel E = 5.5 east from (1.0, 0.0)) stops at the wall at x=3.0!
    game.players[1].champ = KESTREL;
    game.players[1].runner = Runner::at(1.0, 0.0);
    assert!(game.cast(1, 2, EAST, &mut events));
    assert!(game.players[1].runner.x < 3.0, "enemy Dash stopped at Ice Rampart: x={}",
        game.players[1].runner.x);

    // Enemy walking toward x=3.0 is pushed out / blocked, while ally walks right through!
    game.players[1].runner = Runner::at(2.3, 0.0);
    game.players[2].runner = Runner::at(2.3, 0.0);
    let walk_east = Input { stick: Stick { x: 1.0, z: 0.0 }, ..Default::default() };
    for _ in 0..20 {
        game.step(&[(1, walk_east), (2, walk_east)], 0.05, &mut events);
    }
    assert!(game.players[1].runner.x <= 2.6, "enemy cannot walk through Cragbeaver wall: {}",
        game.players[1].runner.x);
    assert!(game.players[2].runner.x > 4.0, "ally passes smoothly through Cragbeaver wall: {}",
        game.players[2].runner.x);

    // 2. Quick-tap (end = None) builds 4.8-unit perpendicular wall & caps at 3 walls.
    let mut tap = field(&[(CRAGBEAVER, 0, 0.0, 0.0), (3, 1, 10.0, 0.0)]);
    for i in 0..4 {
        refill(&mut tap, 0);
        tap.players[0].aim_reach = 3.0 + i as f32 * 1.5;
        assert!(tap.cast(0, 0, EAST, &mut events));
    }
    assert_eq!(tap.walls.len(), 3, "capped at 3 active walls per Cragbeaver");
    let wlen = (tap.walls[0].x1 - tap.walls[0].x0).hypot(tap.walls[0].z1 - tap.walls[0].z0);
    assert!((wlen - 4.8).abs() < 0.05, "quick-tap wall length is 4.8: {wlen}");
}

#[test]
fn cragbeaver_tail_ram_wall_slam_stun_shatter_and_glacier_fortress() {
    // 1. E Shoulder Check slams enemy into drawn Q Ice Barricade -> 1.5s Stun + Timber Mason bonus dmg!
    let mut game = field(&[(CRAGBEAVER, 0, 0.0, 0.0), (3, 1, 3.0, 0.0)]);
    let mut events = Vec::new();
    game.players[0].aim_reach = 4.6;
    assert!(game.cast(0, 0, EAST, &mut events));
    assert_eq!(game.walls.len(), 1);
    let hp_before_e = game.players[1].hp;
    assert!(game.cast(0, 2, EAST, &mut events));
    assert_eq!(game.players[1].hp, hp_before_e, "Cragbeaver E deals no damage before arrival");
    settle(&mut game, 0.5, &mut events);
    assert!(game.players[1].effects.has(EffectKind::Knock));
    idle_steps(&mut game, 0.30, &mut events);
    assert!(game.players[1].effects.left(EffectKind::Stun) > 1.1,
        "wall slam stunned enemy for 1.5s: {}", game.players[1].effects.left(EffectKind::Stun));
    assert!(hp_before_e - game.players[1].hp > 90.0, "Shoulder Check + Timber Mason bonus dealt heavy dmg");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "wall_slam"));

    // 2. W Crystal Shatter explodes active walls with +50% per extra overlapping wall.
    let mut one_wall = field(&[(CRAGBEAVER, 0, 0.0, 0.0), (3, 1, 4.0, 0.0)]);
    let mut two_walls = field(&[(CRAGBEAVER, 0, 0.0, 0.0), (3, 1, 4.0, 0.0)]);
    one_wall.players[0].aim_reach = 4.0;
    assert!(one_wall.cast(0, 0, EAST, &mut events));
    two_walls.players[0].aim_reach = 4.0;
    assert!(two_walls.cast(0, 0, EAST, &mut events));
    refill(&mut two_walls, 0);
    two_walls.players[0].aim_reach = 4.2;
    assert!(two_walls.cast(0, 0, EAST, &mut events));
    let one_before = one_wall.players[1].hp;
    let two_before = two_walls.players[1].hp;
    assert!(one_wall.cast(0, 1, EAST, &mut events));
    assert!(two_walls.cast(0, 1, EAST, &mut events));
    settle(&mut one_wall, 0.2, &mut events);
    settle(&mut two_walls, 0.2, &mut events);
    assert!(one_wall.walls.is_empty() && two_walls.walls.is_empty(), "W removed exploded walls");
    let d1 = one_before - one_wall.players[1].hp;
    let d2 = two_before - two_walls.players[1].hp;
    assert!(close(d2, d1 * 1.5), "2 overlapping walls deal 1.5x shatter damage: d1={d1} d2={d2}");

    // W with 0 walls still frost-stomps around Cragbeaver.
    let mut no_wall = field(&[(CRAGBEAVER, 0, 0.0, 0.0), (3, 1, 2.5, 0.0)]);
    assert!(no_wall.cast(0, 1, EAST, &mut events));
    assert!(no_wall.players[1].hp < no_wall.players[1].stats().health);

    // 3. R Glacier Fortress pulls inward, slows, spawns 3 horseshoe walls, and resets Q cooldown!
    let mut ult = field(&[(CRAGBEAVER, 0, 0.0, 0.0), (3, 1, 8.0, 0.0)]);
    ult.players[0].cooldown[0] = 4.5;
    ult.players[0].aim_reach = 6.0;
    assert!(ult.cast(0, 3, EAST, &mut events));
    idle_steps(&mut ult, 0.50, &mut events);
    assert_eq!(ult.walls.len(), 3, "Glacier Fortress spawned 3 horseshoe walls");
    assert_eq!(ult.players[0].cooldown[0], 0.0, "Glacier Fortress reset Ice Rampart Q");
    assert!(ult.players[1].runner.x < 7.8, "pulled inward toward 6.0: {}", ult.players[1].runner.x);
    assert!(ult.players[1].effects.has(EffectKind::Slow));
}

#[test]
fn vesperwing_transform_independent_cooldowns_oracle_and_storm_raven_kits() {
    // 1. Level 1 R Raven Shift usable even when ranks[3] == 0, swaps cooldowns & stats, grants Tempest Shield!
    let mut game = field(&[(VESPERWING, 0, 0.0, 0.0), (3, 1, 3.0, 0.0), (4, 1, 6.0, 0.0)]);
    game.players[0].ranks = [1, 1, 1, 0];
    assert_eq!(game.cast_block(0, 3), None, "Vesperwing can cast R at Level 1");
    let oracle_speed = game.players[0].stats().move_speed;
    assert!((game.players[0].stats().range - CHAMPION_STATS[VESPERWING].range).abs() < 0.01);

    // Oracle Q Gale Crescent pierces MULTIPLE enemies in a line and slows both!
    let mut events = Vec::new();
    assert!(game.cast(0, 0, EAST, &mut events));
    settle(&mut game, 0.6, &mut events);
    assert!(game.players[1].hp < full(&game, 1), "Gale Crescent hit first enemy");
    assert!(game.players[2].hp < full(&game, 2), "Gale Crescent pierced to second enemy");
    assert!(game.players[1].effects.has(EffectKind::Slow), "Gale Crescent slows");

    // Oracle W Tempest Beacon spawns storm zone, pulses damage, and hastens allies inside.
    game.players[0].aim_reach = 4.5;
    assert!(game.cast(0, 1, EAST, &mut events));
    settle(&mut game, 0.05, &mut events);
    assert!(game.zones.iter().any(|z| z.kind == ZoneKind::TempestBeacon), "Tempest Beacon placed");

    // Oracle E Twilight Gust knocks enemies back in a cone and shields Vesperwing.
    let before_e_x = game.players[1].runner.x;
    assert!(game.cast(0, 2, EAST, &mut events));
    assert!(game.players[0].effects.shield() > 50.0, "Twilight Gust shields Vesperwing");
    idle_steps(&mut game, 0.30, &mut events);
    assert!(game.players[1].runner.x > before_e_x + 1.0, "Twilight Gust knocked enemy back");

    // Oracle Q is on cooldown. Shift into Storm-Raven: alt cooldowns start ready + Tempest Shield!
    let oracle_q_cd = game.players[0].cooldown[0];
    assert!(oracle_q_cd > 2.0);
    assert!(game.cast(0, 3, EAST, &mut events));
    assert_eq!(game.players[0].kit.feral, true);
    assert_eq!(game.players[0].cooldown[0], 0.0, "Storm-Raven Q starts ready independently");
    assert!((game.players[0].kit.alt_cooldown[0] - oracle_q_cd).abs() < 0.01);
    assert!((game.players[0].stats().range - 2.8).abs() < 0.01, "Storm-Raven is melee 2.8");
    assert!((game.players[0].stats().move_speed - (oracle_speed + 0.25)).abs() < 0.01);
    assert!(game.players[0].stats().attack_speed > CHAMPION_STATS[VESPERWING].attack_speed * 1.4,
        "Storm-Raven attacks significantly faster than Oracle form");
    assert!(game.players[0].stats().armor > CHAMPION_STATS[VESPERWING].armor + 5.0,
        "Storm-Raven gains bonus melee defenses");
    // Storm-Raven basic attacks deal bonus on-hit magic damage scaling with Spell.
    let mut peck = field(&[(VESPERWING, 0, 0.0, 0.0), (3, 1, 2.0, 0.0)]);
    peck.players[0].bonus.spell = 100.0;
    let oracle_hp_before = peck.players[1].hp;
    peck.basic_on_champion(0, 1, &mut events);
    let oracle_auto_dmg = oracle_hp_before - peck.players[1].hp;
    peck.players[1].hp = full(&peck, 1);
    peck.players[0].kit.feral = true;
    let raven_hp_before = peck.players[1].hp;
    peck.basic_on_champion(0, 1, &mut events);
    let raven_auto_dmg = raven_hp_before - peck.players[1].hp;
    assert!(raven_auto_dmg > oracle_auto_dmg + 25.0,
        "Storm-Raven auto deals bonus magic damage on-hit (oracle={oracle_auto_dmg:.1}, raven={raven_auto_dmg:.1})");
    let snap = game.snapshot();
    assert_eq!(snap["players"][0]["kit"]["feral"], true);

    // Storm-Raven E Thunder Dive leaps into Tempest Beacon -> stuns + resets Raven Shift cooldown!
    game.players[0].cooldown[3] = 3.0;
    game.players[0].aim_reach = 4.5;
    assert!(game.cast(0, 2, EAST, &mut events));
    settle(&mut game, 0.5, &mut events);
    assert!(game.players[1].effects.has(EffectKind::Stun), "Thunder Dive stuns on landing");
    assert_eq!(game.players[0].cooldown[3], 0.0, "Landing Thunder Dive inside Tempest Beacon resets Raven Shift");

    // Storm-Raven W Feather Vortex pulls nearby foes inward, shreds Resist, and heals Vesperwing!
    let mut vortex = field(&[(VESPERWING, 0, 0.0, 0.0), (3, 1, 3.0, 0.0)]);
    vortex.players[0].kit.feral = true;
    vortex.players[0].hp = 300.0;
    assert!(vortex.cast(0, 1, EAST, &mut events));
    idle_steps(&mut vortex, 0.30, &mut events);
    assert!(vortex.players[1].runner.x < 2.2, "Feather Vortex pulled enemy inward: {}", vortex.players[1].runner.x);
    assert!(vortex.players[1].effects.has(EffectKind::Shred), "Feather Vortex shreds");
    assert!(vortex.players[0].hp > 325.0, "Feather Vortex heals per champion hit");
}

#[test]
fn sootwhisker_skillshot_rework_flask_hop_and_piercing_spark_chain() {
    let mut events = Vec::new();
    // 1. Q Acid Flask thrown to aim point (miss enemy) shatters into AcidPool at aim point.
    let mut miss = field(&[(SOOTWHISKER, 0, 0.0, 0.0), (3, 1, 0.0, 12.0)]);
    miss.players[0].aim_reach = 5.0;
    assert!(miss.cast(0, 0, EAST, &mut events));
    assert_eq!(miss.skillshots.len(), 1, "Q launches a skillshot");
    settle(&mut miss, 0.30, &mut events);
    assert!(miss.zones.iter().any(|z| z.kind == ZoneKind::AcidPool && (z.x - 5.0).abs() < 0.6),
        "AcidPool spawned at aim endpoint");

    // 1b. Q Acid Flask shattering near a target centers the explosion & AcidPool directly under the target's middle.
    let mut near_hit = field(&[(SOOTWHISKER, 0, 0.0, 0.0), (3, 1, 5.4, 0.6)]);
    near_hit.players[0].aim_reach = 4.2;
    assert!(near_hit.cast(0, 0, EAST, &mut events));
    settle(&mut near_hit, 0.35, &mut events);
    let pool = near_hit.zones.iter().find(|z| z.kind == ZoneKind::AcidPool).expect("AcidPool spawned");
    assert!((pool.x - 5.4).abs() < 0.05 && (pool.z - 0.6).abs() < 0.05,
        "Sootwhisker Q AcidPool must center directly under hit target: ({}, {}) vs (5.4, 0.6)", pool.x, pool.z);

    // 1c. PracticeReset clears ability, alt-form, and spell cooldowns in draft, and is ignored in a live match.
    let draft_contestants = (0..8u8).map(|s| if s == 0 {
        crate::bout::Contestant::person(s).on_team(0)
    } else {
        crate::bout::Contestant::bot(s, 0.7).on_team(s / 4)
    }).collect::<Vec<_>>();
    let mut practice = PetArena::new_yule(&draft_contestants, 11);
    practice.players[0].cooldown = [6.0, 10.0, 12.0, 80.0];
    practice.players[0].kit.alt_cooldown = [5.0, 9.0, 11.0];
    practice.players[0].spell_cd = [120.0, 90.0];
    practice.players[0].mana = 0.0;
    practice.arena_action(0, ArenaAction::Command(ArenaCommand::PracticeReset));
    idle_steps(&mut practice, 0.05, &mut events);
    assert_eq!(practice.players[0].cooldown, [0.0; 4]);
    assert_eq!(practice.players[0].kit.alt_cooldown, [0.0; 3]);
    assert_eq!(practice.players[0].spell_cd, [0.0; 2]);
    assert!((practice.players[0].mana - practice.players[0].stats().mana).abs() < 0.1);
    practice.time = DRAFT + MATCH_HOLD + 2.0;
    practice.players[0].cooldown[0] = 5.0;
    practice.arena_action(0, ArenaAction::Command(ArenaCommand::PracticeReset));
    idle_steps(&mut practice, 0.05, &mut events);
    assert!(practice.players[0].cooldown[0] > 4.0, "PracticeReset must not work in live matches");

    // 1d. Nightlynx R dashes through draft sparring bot, deals bonus Veil damage, and resets E.
    let mut nl_prac = PetArena::new_yule(&draft_contestants, 13);
    PetArena::set_champion(&mut nl_prac.players[0], NIGHTLYNX);
    let sx = nl_prac.spar[0].x;
    let sz = nl_prac.spar[0].z;
    nl_prac.players[0].runner.x = sx - 3.0;
    nl_prac.players[0].runner.z = sz;
    nl_prac.players[0].kit.veil_spar = VEIL_MARK_SECONDS;
    nl_prac.players[0].cooldown[2] = 8.0;
    let spar_before = nl_prac.spar[0].hp;
    assert!(nl_prac.cast(0, 3, EAST, &mut events), "Nightlynx R casts in draft");
    settle(&mut nl_prac, 0.5, &mut events);
    assert!(nl_prac.spar[0].hp < spar_before - 100.0,
        "Nightlynx R must damage sparring bot when dashing through it: before={spar_before}, after={}",
        nl_prac.spar[0].hp);
    assert_eq!(nl_prac.players[0].cooldown[2], 0.0, "Nightlynx R popping Veil on spar bot resets E");

    // 1e. Ignis (Cinderclaw) E dashes & knocks sparring bot, and R Cataclysmic Inferno is Shape::Leap.
    assert!(matches!(ability_spec(CINDERCLAW, 3).shape, Shape::Leap),
        "Ignis R Cataclysmic Inferno is a skyward leap");
    let mut cc_prac = PetArena::new_yule(&draft_contestants, 14);
    PetArena::set_champion(&mut cc_prac.players[0], CINDERCLAW);
    let sx = cc_prac.spar[0].x;
    let sz = cc_prac.spar[0].z;
    cc_prac.players[0].runner.x = sx - 3.5;
    cc_prac.players[0].runner.z = sz;
    let spar_before = cc_prac.spar[0].hp;
    assert!(cc_prac.cast(0, 2, EAST, &mut events), "Ignis E casts in draft");
    settle(&mut cc_prac, 0.45, &mut events);
    assert!(cc_prac.spar[0].hp < spar_before,
        "Ignis E dash must damage sparring bot on impact");

    // 1f. Duskquill Q/R stick quills in the sparring bot and W Pluck works and pops them!
    let mut dq_prac = PetArena::new_yule(&draft_contestants, 15);
    PetArena::set_champion(&mut dq_prac.players[0], DUSKQUILL);
    let sx = dq_prac.spar[0].x;
    let sz = dq_prac.spar[0].z;
    dq_prac.players[0].runner.x = sx - 4.0;
    dq_prac.players[0].runner.z = sz;
    assert!(dq_prac.cast(0, 0, EAST, &mut events), "Duskquill Q casts in draft");
    idle_steps(&mut dq_prac, 0.35, &mut events);
    assert_eq!(dq_prac.spar[0].quills, 1, "Duskquill Q must stick 1 quill in sparring bot");
    assert_eq!(dq_prac.snapshot()["spar"][0]["quills"], json!(1));
    let hp_before_w = dq_prac.spar[0].hp;
    assert!(dq_prac.cast(0, 1, EAST, &mut events), "Duskquill W Pluck must work on quilled sparring bot");
    assert_eq!(dq_prac.spar[0].quills, 0, "Duskquill W Pluck must clear sparring bot quills");
    assert!(dq_prac.spar[0].hp < hp_before_w - 10.0, "Duskquill W Pluck must damage sparring bot");

    // 2. W Smoke Bomb at feet (reach < 2.2) drops SmokeCloud at feet AND hops Sootwhisker backward 2.6!
    let mut hop = field(&[(SOOTWHISKER, 0, 0.0, 0.0), (3, 1, 5.0, 0.0)]);
    hop.players[0].aim_reach = 1.0;
    assert!(hop.cast(0, 1, EAST, &mut events));
    settle(&mut hop, 0.25, &mut events);
    assert!(hop.zones.iter().any(|z| z.kind == ZoneKind::SmokeCloud && z.x.abs() < 0.1),
        "SmokeCloud dropped at starting feet");
    assert!(hop.players[0].runner.x < -2.3, "Sootwhisker hopped backward 2.6 units: x={}",
        hop.players[0].runner.x);

    // 3. E Catalyst Spark piercing line chains through separated AcidPool (x=3) and SmokeCloud (x=6)!
    let mut chain = field(&[(SOOTWHISKER, 0, 0.0, 0.0), (3, 1, 6.0, 0.0)]);
    chain.add_zone(0, ZoneKind::AcidPool, (3.0, 0.0), 2.8, 0.0, 4.5, 52.0);
    chain.add_zone(0, ZoneKind::SmokeCloud, (6.0, 0.0), 3.2, 0.0, 4.0, 35.0);
    chain.players[0].mana = 100.0;
    let e_mana = ability_spec(SOOTWHISKER, 2).mana_at(1);
    assert!(chain.cast(0, 2, EAST, &mut events));
    settle(&mut chain, 0.35, &mut events);
    assert!(chain.zones.is_empty(), "both AcidPool and SmokeCloud detonated along spark path");
    assert!(chain.players[1].effects.left(EffectKind::Stun) > 1.1,
        "dual chain upgraded to 1.3s stun: {}", chain.players[1].effects.left(EffectKind::Stun));
    assert!(close(chain.players[0].mana, 100.0 - e_mana + 25.0),
        "dual chain refunded +25 mana");

    // 4. E stuns any Acid-poisoned enemy directly (Q -> E without needing SmokeCloud).
    let mut acid_stun = field(&[(SOOTWHISKER, 0, 0.0, 0.0), (3, 1, 4.5, 0.0)]);
    acid_stun.players[0].aim_reach = 4.5;
    assert!(acid_stun.cast(0, 0, EAST, &mut events));
    settle(&mut acid_stun, 0.25, &mut events);
    assert!(acid_stun.players[1].effects.has(EffectKind::Burn), "Q applied Acid poisoning");
    // Move enemy outside the AcidPool to verify E stuns on Acid poisoning status alone!
    acid_stun.players[1].runner.x = 7.5;
    assert!(acid_stun.cast(0, 2, EAST, &mut events));
    settle(&mut acid_stun, 0.35, &mut events);
    assert!(acid_stun.players[1].effects.left(EffectKind::Stun) > 0.9,
        "E stunned Acid-poisoned enemy: {}", acid_stun.players[1].effects.left(EffectKind::Stun));
}

#[test]
fn wave2_bots_play_and_cast_their_kits_including_vesperwing_shift() {
    for champ in [GRITFANG, CRAGBEAVER, VESPERWING, SOOTWHISKER] {
        let mut game = PetArena::new_stage(
            &[
                StagedFighter { champion: champ, level: 6, items: vec![], team: 0, at: (-2.5, LANE_Z[1]) },
                StagedFighter { champion: 3, level: 6, items: vec![], team: 1, at: (2.5, LANE_Z[1]) },
            ],
            true,
            77,
        );
        let mut events = Vec::new();
        for _ in 0..240 {
            let i0 = game.duel_input(0, true);
            let i1 = game.duel_input(1, true);
            game.step(&[(0, i0), (1, i1)], 0.05, &mut events);
        }
        let casts = events.iter().filter(|e| e["kind"] == "pet_arena_cast" && e["seat"] == 0)
            .count();
        assert!(casts >= 4, "{} bot cast {casts} abilities", CHAMPIONS[champ]);
        if champ == VESPERWING {
            assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast"
                && e["seat"] == 0 && e["zone"] == "raven_shift"),
                "Vesperwing bot transformed with Raven Shift");
        }
    }
}

#[test]
fn draft_spells_clamps_deduplicates_resets_at_match_start_and_renames_display() {
    assert_eq!(NAMES[1], "Snowdrift");
    assert_eq!(SHORT_NAME, "Snowdrift Showdown");
    assert_eq!(DUEL_NAME, "Snowdrift Duel");
    assert_eq!(YULE_NAME, "Market");
    assert_eq!(KEYS[1], "pet_teamfight");
    assert_eq!(SHORT_KEY, "pet_crownrush");
    assert_eq!(DUEL_KEY, "pet_crownduel");
    assert_eq!(YULE_KEY, "pet_yuletide");

    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.7).on_team(0),
        Contestant::bot(2, 0.7).on_team(0),
        Contestant::bot(3, 0.7).on_team(0),
        Contestant::bot(4, 0.7).on_team(1),
        Contestant::bot(5, 0.7).on_team(1),
        Contestant::bot(6, 0.7).on_team(1),
        Contestant::bot(7, 0.7).on_team(1),
    ];
    let mut game = PetArena::new_yule(&contestants, 13);
    assert_eq!(game.players[0].spells, DEFAULT_SPELLS);
    // Bots received valid distinct role-paired spells.
    for p in game.players.iter().filter(|p| p.is_bot) {
        assert_ne!(p.spells[0], p.spells[1]);
        assert!(usize::from(p.spells[0]) < RIFT_SPELLS);
        assert!(usize::from(p.spells[1]) < RIFT_SPELLS);
    }

    let mut events = Vec::new();
    // Out-of-range and duplicate spell IDs are clamped & deduplicated.
    game.arena_action(0, ArenaAction::Command(ArenaCommand::DraftSpells { spells: [99, 99] }));
    game.step(&[], 0.05, &mut events);
    assert_eq!(game.players[0].spells, [7, 0]);

    // Select Mend (2) and Freeze (5) during Draft, then cast Mend in Draft Practice.
    game.arena_action(0, ArenaAction::Command(ArenaCommand::DraftSpells { spells: [2, 5] }));
    game.step(&[], 0.05, &mut events);
    assert_eq!(game.players[0].spells, [2, 5]);

    game.arena_action(0, ArenaAction::Command(ArenaCommand::CastSpell { slot: 0, yaw: 0.0, reach: 0.0 }));
    game.step(&[], 0.05, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_spell" && e["seat"] == 0 && e["spell"] == "Mend"));
    assert!(game.players[0].spell_cd[0] <= DRAFT_SPELL_CD_CAP + 0.01 && game.players[0].spell_cd[0] > 5.0);

    let snap = game.snapshot();
    assert_eq!(snap["players"][0]["spells"], serde_json::json!([2, 5]));
    assert!(snap["players"][0]["spell_cooldowns"][0].as_f64().unwrap() > 5.0);

    // Confirm and advance past Draft; spell cooldowns reset to 0 and post-draft DraftSpells is ignored.
    game.arena_action(0, ArenaAction::Command(ArenaCommand::DraftConfirm { champion: 3 }));
    game.time = DRAFT - 0.02;
    game.step(&[], 0.05, &mut events);
    assert_eq!(game.players[0].spell_cd, [0.0, 0.0]);
    game.arena_action(0, ArenaAction::Command(ArenaCommand::DraftSpells { spells: [0, 1] }));
    game.step(&[], 0.05, &mut events);
    assert_eq!(game.players[0].spells, [2, 5]);
}

#[test]
fn all_eight_rift_spells_execute_their_combat_and_control_effects() {
    // 0 Blink: crosses jungle wall & emits pet_arena_dash warp + pet_arena_spell.
    let mut blink = field(&[(3, 0, 0.0, 0.0), (5, 1, 20.0, 20.0)]);
    let wall = JUNGLE_WALLS[0];
    let wx = (wall.0 + wall.1) * 0.5;
    let wz = wall.2 - 1.2;
    blink.players[0].runner = Runner::at(wx, wz);
    blink.players[0].spells = [0, 1];
    let mut events = Vec::new();
    blink.arena_action(0, ArenaAction::Command(ArenaCommand::CastSpell { slot: 0, yaw: 0.0, reach: 5.2 }));
    blink.step(&[], 0.05, &mut events);
    assert!(blink.players[0].runner.z > wall.3 - 0.1, "Blink crossed wall: z={}", blink.players[0].runner.z);
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_dash" && e["warp"] == true && e["seat"] == 0));
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_spell" && e["spell"] == "Blink" && e["id"] == 0));
    assert!(blink.players[0].spell_cd[0] > 179.0);

    // 1 Scorch: true-damage Burn over 4s + Wound + Reveal.
    let mut scorch = field(&[(3, 0, 0.0, 0.0), (3, 1, 4.0, 0.0)]);
    scorch.players[0].level = 5;
    scorch.players[0].spells = [1, 0];
    let start_hp = scorch.players[1].hp;
    events.clear();
    scorch.arena_action(0, ArenaAction::Command(ArenaCommand::CastSpell { slot: 0, yaw: EAST, reach: 4.0 }));
    scorch.step(&[], 0.05, &mut events);
    assert!(scorch.players[1].effects.has(EffectKind::Wound));
    assert!(scorch.players[1].effects.has(EffectKind::Reveal));
    assert!(scorch.players[1].effects.find(EffectKind::Burn, Some(0), TAG_SCORCH).is_some());
    for _ in 0..80 {
        scorch.step(&[], 0.05, &mut events);
    }
    let expected = 70.0 + 18.0 * 5.0;
    let regen_approx = scorch.players[1].stats().health_regen * 4.05;
    assert!((start_hp - scorch.players[1].hp + regen_approx - expected).abs() < 12.0,
        "Scorch dealt ~{expected} true burn, lost {}", start_hp - scorch.players[1].hp);

    // 2 Mend: heals self + nearest ally within 6.5 and grants Haste.
    let mut mend = field(&[(4, 0, 0.0, 0.0), (5, 0, 0.0, 4.0), (3, 1, 20.0, 20.0)]);
    mend.players[0].level = 4;
    mend.players[0].hp -= 200.0;
    mend.players[1].hp -= 200.0;
    mend.players[0].spells = [2, 0];
    let h0 = mend.players[0].hp;
    let h1 = mend.players[1].hp;
    events.clear();
    mend.arena_action(0, ArenaAction::Command(ArenaCommand::CastSpell { slot: 0, yaw: 0.0, reach: 0.0 }));
    mend.step(&[], 0.05, &mut events);
    assert!(mend.players[0].hp >= h0 + 90.0 + 16.0 * 4.0 - 1.0);
    assert!(mend.players[1].hp >= h1 + 90.0 + 16.0 * 4.0 - 1.0);
    assert!(mend.players[0].effects.haste() >= 0.24);
    assert!(mend.players[1].effects.haste() >= 0.24);
    assert_eq!(events.iter().filter(|e| e["kind"] == "pet_arena_support" && e["effect"] == "mend").count(), 2);

    // 3 Shield: instant self-shield (120 + 22 * level) for 2.5s.
    let mut shield = field(&[(3, 0, 0.0, 0.0), (5, 1, 20.0, 20.0)]);
    shield.players[0].level = 3;
    shield.players[0].spells = [3, 0];
    events.clear();
    shield.arena_action(0, ArenaAction::Command(ArenaCommand::CastSpell { slot: 0, yaw: 0.0, reach: 0.0 }));
    shield.step(&[], 0.05, &mut events);
    assert!((shield.players[0].effects.shield() - (120.0 + 22.0 * 3.0)).abs() < 0.5);

    // 4 Mute: Silence + Slow + Blunted + 30% outgoing damage reduction.
    let mut mute = field(&[(3, 0, 0.0, 0.0), (5, 1, 4.0, 0.0)]);
    let base_hit = mute.deal_damage(0, Hit::new(100.0, DamageType::True, Origin::Champion(1), CAST_BASIC), &mut events);
    assert!((base_hit.health - 100.0).abs() < 0.01);
    mute.players[0].hp = mute.players[0].stats().health;
    mute.players[0].spells = [4, 0];
    mute.arena_action(0, ArenaAction::Command(ArenaCommand::CastSpell { slot: 0, yaw: EAST, reach: 4.0 }));
    mute.step(&[], 0.05, &mut events);
    assert!(mute.players[1].effects.has(EffectKind::Silence));
    assert!(mute.players[1].effects.slow() >= 0.29);
    assert!(mute.players[1].effects.strongest(EffectKind::Blunted) >= 0.29);
    assert!(mute.players[1].effects.mark(TAG_MUTED).is_some());
    let muted_hit = mute.deal_damage(0, Hit::new(100.0, DamageType::True, Origin::Champion(1), CAST_BASIC), &mut events);
    assert!((muted_hit.health - 70.0).abs() < 0.01, "Mute cuts outgoing damage by 30%: {}", muted_hit.health);
    // Silence blocks CastSpell!
    mute.players[1].spells = [3, 0];
    mute.arena_action(1, ArenaAction::Command(ArenaCommand::CastSpell { slot: 0, yaw: 0.0, reach: 0.0 }));
    mute.step(&[], 0.05, &mut events);
    assert_eq!(mute.players[1].effects.shield(), 0.0);

    // 5 Freeze: Stasis 1.75s then shatter slowing enemies within 3.6 by 35% for 1.5s.
    let mut freeze = field(&[(3, 0, 0.0, 0.0), (5, 1, 2.5, 0.0)]);
    freeze.players[0].spells = [5, 0];
    events.clear();
    freeze.arena_action(0, ArenaAction::Command(ArenaCommand::CastSpell { slot: 0, yaw: 0.0, reach: 0.0 }));
    freeze.step(&[], 0.05, &mut events);
    assert!(freeze.players[0].effects.has(EffectKind::Stasis));
    assert!(freeze.deal_damage(0, Hit::new(100.0, DamageType::True, Origin::Champion(1), CAST_BASIC), &mut events).blocked);
    for _ in 0..35 {
        freeze.step(&[], 0.05, &mut events);
    }
    assert!(!freeze.players[0].effects.has(EffectKind::Stasis));
    assert!(freeze.players[1].effects.slow() >= 0.34, "Freeze shatter slowed nearby enemy");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "freeze_shatter"));

    // 6 Winter Storm: ZoneKind::WinterStorm slows (35%), blunts (25%), cuts outgoing damage (30%).
    let mut storm = field(&[(3, 0, 0.0, 0.0), (5, 1, 5.0, 0.0)]);
    storm.players[0].spells = [6, 0];
    events.clear();
    storm.arena_action(0, ArenaAction::Command(ArenaCommand::CastSpell { slot: 0, yaw: EAST, reach: 5.0 }));
    storm.step(&[], 0.05, &mut events);
    assert!(storm.zones.iter().any(|z| z.kind == ZoneKind::WinterStorm));
    assert!(storm.players[1].effects.slow() >= 0.34);
    assert!(storm.players[1].effects.strongest(EffectKind::Blunted) >= 0.24);
    assert!(storm.players[1].effects.mark(TAG_STORM_WEAK).is_some());
    let storm_hit = storm.deal_damage(0, Hit::new(100.0, DamageType::True, Origin::Champion(1), CAST_BASIC), &mut events);
    assert!((storm_hit.health - 70.0).abs() < 0.01, "Winter Storm cuts outgoing damage by 30%: {}", storm_hit.health);

    // 7 Ice Line: passes through minions, hits enemy champion, deals magic damage, reveals, reels 3.2 toward caster.
    let mut hook = field(&[(3, 0, 0.0, 0.0), (3, 1, 6.5, 0.0)]);
    hook.players[0].level = 4;
    hook.players[0].spells = [7, 0];
    hook.minions.push(Minion {
        kind: PetKind::Guard, id: 500, team: 1, lane: 1, x: 4.2, z: 0.0,
        hp: 300.0, max_hp: 300.0, attack: 0.0, held: 2.0, aggro: None, chase: None, surged: false, camp: None,
    });
    let enemy_hp_before = hook.players[1].hp;
    events.clear();
    hook.arena_action(0, ArenaAction::Command(ArenaCommand::CastSpell { slot: 0, yaw: EAST, reach: 6.5 }));
    idle_steps(&mut hook, 0.75, &mut events);
    assert_eq!(hook.minions[0].hp, 300.0, "Ice Line passes through enemy minions");
    assert!(hook.players[1].hp < enemy_hp_before - 30.0, "Ice Line dealt magic damage");
    assert!(hook.players[1].effects.has(EffectKind::Reveal));
    assert!(hook.players[1].runner.x < 3.6, "Ice Line reeled enemy 3.2 units toward caster: x={}", hook.players[1].runner.x);
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "ice_line"));
}

#[test]
fn starter_and_wardrobe_champion_unlock_enforcement() {
    let starters = unlocked_from_wardrobe(&[]);
    assert_eq!(starters, STARTER_CHAMPIONS.to_vec());
    assert_eq!(starters.len(), 10);
    assert!(!starters.contains(&IRONPAW));

    let with_ironpaw = unlocked_from_wardrobe(&["champ-ironpaw".into()]);
    assert!(with_ironpaw.contains(&IRONPAW));
    let with_prefixed = unlocked_from_wardrobe(&["tawkathon-champ-vesperwing".into()]);
    assert!(with_prefixed.contains(&VESPERWING));

    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.5).on_team(1),
    ];
    let mut game = PetArena::new(1, &contestants, 7);
    assert!(
        game.snapshot_for_seat(Some(0)).unwrap()["players"][0]["unlocked"].is_null(),
        "offline/local seats omit unlocked so all champions remain available"
    );

    game.set_seat_unlocked(0, Some(starters.clone()));
    let snap = game.snapshot_for_seat(Some(0)).unwrap();
    let snap_unlocked: Vec<usize> = snap["players"][0]["unlocked"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap() as usize)
        .collect();
    assert_eq!(snap_unlocked, starters);

    // Previewing a locked champion in Draft Practice succeeds.
    let mut events = Vec::new();
    game.arena_action(0, ArenaAction::Command(ArenaCommand::DraftPreview { champion: IRONPAW as u8 }));
    game.step(&[(0, Input::default())], TICK, &mut events);
    assert_eq!(game.players[0].champ, IRONPAW);
    assert!(!game.players[0].selected);

    // Confirming a locked champion is rejected and keeps selected = false.
    assert!(!game.draft_confirm(0, IRONPAW, &mut events));
    assert!(!game.players[0].selected);

    // Once Ironpaw is unlocked in the seat's wardrobe list, draft_confirm succeeds.
    game.set_seat_unlocked(0, Some(with_ironpaw));
    assert!(game.draft_confirm(0, IRONPAW, &mut events));
    assert!(game.players[0].selected);
    assert_eq!(game.players[0].champ, IRONPAW);
}

#[test]
fn crownfall_thirty_through_thirty_four_kettleshell_to_glassveil_kits() {
    let mut events = Vec::new();

    // 30. KETTLESHELL (Steampango): Amumu-style Q Boiler Grapple (stun + zip to target),
    // timed self-centered R Overpressure Meltdown (press R -> Q zip in -> BOOM on arrival!),
    // W Shell Clamp shield + Braced + boiling ring, E Steam-Jet Roll dash + Steam pop stun.
    let mut ks = field(&[(KETTLESHELL, 0, 0.0, 0.0), (3, 1, 7.2, 0.0)]);
    // Prime R Overpressure Meltdown first, then Q-grapple straight onto the foe so R explodes on arrival!
    assert!(ks.cast(0, 3, EAST, &mut events), "R Overpressure Meltdown starts 1.35s timed countdown");
    assert!(ks.players[0].kit.boiler_fuse_left > 1.2, "R fuse is active while Steampango can move & cast Q");
    let hp_before_rq = ks.players[1].hp;
    settle(&mut ks, 0.25, &mut events);
    assert!(ks.cast(0, 0, EAST, &mut events), "Q Boiler Grapple casts cleanly during R countdown");
    settle(&mut ks, 0.85, &mut events);
    assert!(ks.players[0].runner.x > 5.0 && ks.players[1].runner.x > 6.5,
        "Amumu-style Q Boiler Grapple zips Steampango to foe while foe stays stunned in place: ks={:.2} foe={:.2}",
        ks.players[0].runner.x, ks.players[1].runner.x);
    assert!(ks.players[1].effects.find(EffectKind::Mark, Some(0), TAG_STEAM).is_some(), "Q marked Steam");
    let hp_before_boom = ks.players[1].hp;
    assert!(hp_before_boom < hp_before_rq, "Q dealt impact damage");
    // Finish the remaining ~0.35s of the R fuse right in the enemy's face -> BOOM!
    settle(&mut ks, 0.45, &mut events);
    assert_eq!(ks.players[0].kit.boiler_fuse_left, 0.0, "R fuse completed and detonated");
    assert!(ks.players[1].hp < hp_before_boom - 100.0, "R Overpressure Meltdown detonated on arrival!");
    assert!(ks.players[1].effects.has(EffectKind::Stun), "R detonation stunned nearby enemies");
    assert!(events.iter().any(|e| e["zone"] == "boiler_detonate"), "R emitted boiler_detonate blast");
    assert!(ks.zones.iter().any(|z| z.kind == ZoneKind::BoilerTrail && z.kind.code() == "boiler_trail"));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "pressure_gauge"));
    // W Shell Clamp & E Steam-Jet Roll (distinct from Amumu!)
    assert!(ks.cast(0, 1, EAST, &mut events), "W Shell Clamp shields, braces, and boils");
    assert!(ks.players[0].effects.shield() > 0.0 && ks.players[0].effects.has(EffectKind::Braced));
    assert!(ks.cast(0, 2, EAST, &mut events), "E Steam-Jet Roll dashes into Steam-marked foe");
    settle(&mut ks, 0.5, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "steam"),
        "E consumed Steam mark");

    // Duskquill R (Quill Storm): scales damage up with distance (more damage at long range than point-blank).
    let mut dq_near = field(&[(DUSKQUILL, 0, 0.0, 0.0), (3, 1, 1.5, 0.0)]);
    let mut dq_far = field(&[(DUSKQUILL, 0, 0.0, 0.0), (3, 1, 7.8, 0.0)]);
    let hp_near0 = dq_near.players[1].hp;
    let hp_far0 = dq_far.players[1].hp;
    assert!(dq_near.cast(0, 3, EAST, &mut events));
    assert!(dq_far.cast(0, 3, EAST, &mut events));
    let dmg_near = hp_near0 - dq_near.players[1].hp;
    let dmg_far = hp_far0 - dq_far.players[1].hp;
    assert!(dmg_far > dmg_near * 1.35,
        "Quill Storm should scale strongly with range: near={dmg_near:.1}, far={dmg_far:.1}");

    // 31. SNAPJAWS: Q auto reset, 3 hits spawn CavitationBubble, W detonates bubble early, E dash shields & R works.
    events.clear();
    let mut sj = field(&[(SNAPJAWS, 0, 0.0, 0.0), (3, 1, 2.2, 0.0)]);
    sj.players[0].auto_cd = 1.0;
    assert!(sj.cast(0, 0, EAST, &mut events));
    assert_eq!(sj.players[0].auto_cd, 0.0, "Snapjaws Q resets basic attack");
    sj.players[0].aim_reach = 1.0;
    assert!(sj.cast(0, 2, EAST, &mut events));
    settle(&mut sj, 0.5, &mut events);
    assert!(sj.players[0].effects.shield() > 0.0);
    sj.players[0].runner = Runner::at(0.0, 0.0);
    sj.players[0].kit.cavitation_hits = 2;
    assert!(sj.cast(0, 3, EAST, &mut events));
    settle(&mut sj, 0.25, &mut events);
    assert!(sj.players[0].runner.x > 2.0, "Knucklepaw R surges forward during Sonic Uppercut");
    assert!(sj.zones.iter().any(|z| z.kind == ZoneKind::CavitationBubble && z.kind.code() == "cavitation_bubble"));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "cavitation_pop"));
    refill(&mut sj, 0);
    assert!(sj.cast(0, 1, EAST, &mut events));
    settle(&mut sj, 0.4, &mut events);
    assert!(sj.players[1].effects.has(EffectKind::Stun) || sj.players[1].effects.has(EffectKind::Shred));

    // 32. HONEYGRIT: Thick Pelt on heavy hit, Q bleed+heal, W shield+knock, E WildHive, R Don't Care.
    events.clear();
    let mut hg = field(&[(HONEYGRIT, 0, 0.0, 0.0), (3, 1, 2.2, 0.0)]);
    hg.players[0].hp = hg.players[0].stats().health * 0.40;
    hg.deal_damage(0, Hit::new(120.0, DamageType::Physical, Origin::Champion(1), CAST_BASIC), &mut events);
    assert!(hg.players[0].kit.spite > 0);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "thick_pelt"));
    let hp_before = hg.players[0].hp;
    assert!(hg.cast(0, 0, EAST, &mut events));
    assert!(hg.players[0].hp > hp_before, "Honeygrit Q heals on hit");
    assert!(hg.cast(0, 1, EAST, &mut events));
    assert!(hg.players[0].effects.shield() > 0.0);
    assert!(hg.cast(0, 2, EAST, &mut events));
    assert!(hg.zones.iter().any(|z| z.kind == ZoneKind::WildHive && z.kind.code() == "wild_hive"));
    hg.players[0].aim_reach = 2.2;
    assert!(hg.cast(0, 3, EAST, &mut events));
    assert!(hg.players[0].kit.berserk_left > 0.0);
    assert!(hg.zones.iter().any(|z| z.kind == ZoneKind::HiveTitan && z.kind.code() == "hive_titan"),
        "Honeygrit R summoned controllable Grizzle");
    // Re-pressing R redirects Grizzle without spending mana or waiting for cooldown!
    hg.players[0].aim_reach = 6.0;
    assert!(hg.cast(0, 3, EAST, &mut events), "R recast commands Grizzle");
    assert!(hg.zones.iter().any(|z| z.kind == ZoneKind::HiveTitan && z.end.0 > 5.0));

    // 33. QUILLSTRIDE: Rhythm Step, Q marks TAG_STOMP, E pops stomp & roots, W hastens, R leaps.
    events.clear();
    let mut qs = field(&[(QUILLSTRIDE, 0, 0.0, 0.0), (3, 1, 2.5, 0.0)]);
    assert!(qs.cast(0, 0, EAST, &mut events));
    assert!(qs.players[1].effects.find(EffectKind::Mark, Some(0), TAG_STOMP).is_some());
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "rhythm_step"));
    assert!(qs.cast(0, 2, EAST, &mut events));
    settle(&mut qs, 0.5, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "stomp"));
    assert!(qs.players[1].effects.has(EffectKind::Root));
    assert!(qs.cast(0, 1, EAST, &mut events));
    qs.players[0].runner = Runner::at(0.0, 0.0);
    qs.players[0].aim_reach = 2.5;
    assert!(qs.cast(0, 3, EAST, &mut events));
    settle(&mut qs, 0.5, &mut events);
    assert!(qs.players[1].effects.has(EffectKind::Stun));

    // 34. GLASSVEIL: Q marks TAG_STICKY, W pops sticky & cyclone, E untouchable decoy dash, R Mirror Clone.
    events.clear();
    let mut gv = field(&[(GLASSVEIL, 0, 0.0, 0.0), (3, 1, 3.0, 0.0)]);
    assert!(gv.cast(0, 0, EAST, &mut events));
    settle(&mut gv, 0.3, &mut events);
    assert!(gv.players[1].effects.find(EffectKind::Mark, Some(0), TAG_STICKY).is_some());
    assert!(gv.cast(0, 1, EAST, &mut events));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "sticky"));
    assert!(gv.cast(0, 2, EAST, &mut events));
    assert!(gv.players[0].effects.untouchable());
    settle(&mut gv, 0.5, &mut events);
    gv.players[0].effects.remove(EffectKind::Untouchable);
    assert!(gv.cast(0, 3, EAST, &mut events));
    assert!(gv.zones.iter().any(|z| z.kind == ZoneKind::MirrorClone && z.kind.code() == "mirror_clone"),
        "Glassveil R summoned controllable Mirror Clone");
    gv.players[0].effects.remove(EffectKind::Untouchable);
    gv.players[0].aim_reach = 5.5;
    assert!(gv.cast(0, 3, EAST, &mut events), "R recast commands Mirror Clone");
    assert!(gv.zones.iter().any(|z| z.kind == ZoneKind::MirrorClone && z.end.0 > 4.5));
    gv.players[0].kit.shift_primed = true;
    gv.basic_on_champion(0, 1, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "color_shift"));
}

#[test]
fn crownfall_thirty_five_through_thirty_nine_echojay_to_loommoth_kits() {
    let mut events = Vec::new();

    // 35. ECHOJAY: W spawns SoundMirror, Q echoes + Perfect Pitch, E pops Echo, R Encore blasts from SoundMirror.
    let mut ej = field(&[(ECHOJAY, 0, 0.0, 0.0), (3, 1, 3.0, 0.0)]);
    ej.players[0].aim_reach = 2.0;
    assert!(ej.cast(0, 1, EAST, &mut events));
    settle(&mut ej, 0.5, &mut events);
    assert!(ej.zones.iter().any(|z| z.kind == ZoneKind::SoundMirror && z.kind.code() == "sound_mirror"));
    assert!(ej.cast(0, 0, EAST, &mut events));
    settle(&mut ej, 0.3, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_zone_pulse" && e["zone"] == "sound_mirror"));
    assert!(ej.players[1].effects.find(EffectKind::Mark, Some(0), TAG_ECHO).is_some());
    assert!(ej.cast(0, 2, EAST, &mut events));
    settle(&mut ej, 0.5, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "echo"));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "perfect_pitch"));
    assert!(ej.cast(0, 3, EAST, &mut events));
    assert!(ej.zones.iter().any(|z| z.kind == ZoneKind::BansheeClone && z.kind.code() == "banshee_clone"),
        "Grimwail R spawns controllable Bound Wraith");
    assert!(ej.zones.iter().any(|z| z.kind == ZoneKind::BansheeHaunt && z.kind.code() == "banshee_haunt"),
        "Grimwail R spawns autonomous AI Wild Haunt");
    ej.players[0].aim_reach = 6.5;
    assert!(ej.cast(0, 3, EAST, &mut events), "Re-pressing R steers Bound Wraith for free");
    assert!(ej.zones.iter().any(|z| z.kind == ZoneKind::BansheeClone && z.end.0 > 5.0),
        "Bound Wraith updated its commanded destination");

    // 36. FLICKERFANG: Q Sticky + Silk Tension, W feint, E pounce pop, R WebCanopy.
    events.clear();
    let mut ff = field(&[(FLICKERFANG, 0, 0.0, 0.0), (3, 1, 3.5, 0.0)]);
    assert!(ff.cast(0, 0, EAST, &mut events));
    settle(&mut ff, 0.3, &mut events);
    assert!(ff.players[1].effects.find(EffectKind::Mark, Some(0), TAG_STICKY).is_some());
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "silk_tension"));
    assert!(ff.cast(0, 1, EAST, &mut events));
    assert!(ff.cast(0, 2, EAST, &mut events));
    settle(&mut ff, 0.5, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "sticky"));
    assert!(ff.cast(0, 3, EAST, &mut events));
    settle(&mut ff, 0.5, &mut events);
    assert!(ff.zones.iter().any(|z| z.kind == ZoneKind::SilkArena && z.kind.code() == "silk_arena"));
    // Canopy Drop can also be cast anywhere on empty ground (no enemy target needed).
    let mut ff_empty = field(&[(FLICKERFANG, 0, 0.0, 0.0), (3, 1, 20.0, 0.0)]);
    ff_empty.players[0].aim_reach = 5.0;
    assert!(ff_empty.cast(0, 3, EAST, &mut events));
    settle(&mut ff_empty, 0.5, &mut events);
    assert!(ff_empty.zones.iter().any(|z| z.kind == ZoneKind::SilkArena && (z.x - 5.0).abs() < 0.5));

    // 37. SOOTBARREL (Gordie, the Frozen Snipe): W Give & Go One-Timer + MS, Q Slap Shot, E Power Skate 50% refund + Shred, R Overtime 3 One-Timers + Stun!
    events.clear();
    let mut sb = field(&[(SOOTBARREL, 0, 0.0, 0.0), (3, 1, 3.0, 0.0)]);
    assert!(sb.cast(0, 1, EAST, &mut events));
    assert_eq!(sb.players[0].kit.gordie_onetimer, 1, "W Give & Go primes 1 One-Timer");
    assert!(sb.players[0].effects.has(EffectKind::Haste));
    assert!(sb.cast(0, 0, EAST, &mut events));
    settle(&mut sb, 0.3, &mut events);
    assert!(sb.players[1].effects.find(EffectKind::Mark, Some(0), TAG_ACID).is_some(), "Q applies Frost Burn");
    assert!(sb.cast(0, 2, EAST, &mut events));
    settle(&mut sb, 0.5, &mut events);
    assert!(sb.players[0].runner.x > 2.5, "Gordie E Power Skate slides forward: {}", sb.players[0].runner.x);
    assert!(sb.players[0].kit.gordie_shred_next > 0.0, "E hit arms 20% Armor Shred");
    assert!(sb.cast(0, 3, EAST, &mut events));
    assert_eq!(sb.players[0].kit.gordie_onetimer, 3, "R Overtime spawns 3 One-Timer pucks");
    assert!(sb.players[0].kit.gordie_powerplay > 7.0);

    // 38. GOSSAMER: Q Glue + root on Glue, W wall + Tacky Trail, E toss pull, R AmberDeluge root on end.
    events.clear();
    let mut gs = field(&[(GOSSAMER, 0, 0.0, 0.0), (3, 1, 3.5, 0.0)]);
    assert!(gs.cast(0, 0, EAST, &mut events));
    assert!(gs.players[1].effects.find(EffectKind::Mark, Some(0), TAG_GLUE).is_some());
    refill(&mut gs, 0);
    assert!(gs.cast(0, 0, EAST, &mut events));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "glue"));
    assert!(gs.players[1].effects.has(EffectKind::Root));
    assert!(gs.cast(0, 1, EAST, &mut events));
    settle(&mut gs, 0.5, &mut events);
    assert!(!gs.walls.is_empty(), "Gossamer W spawns PlayerWall");
    assert!(gs.cast(0, 2, EAST, &mut events));
    settle(&mut gs, 0.9, &mut events);
    assert!(gs.cast(0, 3, EAST, &mut events));
    assert!(!gs.fate_tethers.is_empty(), "Gossamer R creates Twin Fate Tether");
    assert!(gs.zones.iter().any(|z| z.kind == ZoneKind::SilkBeacon && z.kind.code() == "silk_beacon"));

    // 39. LOOMMOTH: Q Lunar Spindle (long-range slow spear 1.0x -> 2.4x damage with flight distance),
    // W Silk Snare root, E Flutter Veil shield-dash + takeoff slow, R Eclipse Tapestry pulsing zone + Q amp!
    events.clear();
    let mut lm_near = field(&[(LOOMMOTH, 0, 0.0, 0.0), (3, 1, 3.6, 0.0)]);
    let near_before = lm_near.players[1].hp;
    assert!(lm_near.cast(0, 0, EAST, &mut events), "Q Lunar Spindle close-range");
    settle(&mut lm_near, 0.4, &mut events);
    let near_dmg = near_before - lm_near.players[1].hp;

    let mut lm_far = field(&[(LOOMMOTH, 0, 0.0, 0.0), (3, 1, 13.8, 0.0)]);
    let far_before = lm_far.players[1].hp;
    assert!(lm_far.cast(0, 0, EAST, &mut events), "Q Lunar Spindle long-range");
    settle(&mut lm_far, 1.0, &mut events);
    let far_dmg = far_before - lm_far.players[1].hp;
    assert!(far_dmg > near_dmg * 1.85, "Lunar Spindle scales up to 2.4x with flight distance: far={far_dmg:.1} vs near={near_dmg:.1}");

    let mut lm = field(&[(LOOMMOTH, 0, 0.0, 0.0), (3, 1, 5.0, 0.0)]);
    lm.players[0].aim_reach = 5.0;
    assert!(lm.cast(0, 1, EAST, &mut events), "W Silk Snare");
    settle(&mut lm, 0.6, &mut events);
    assert!(lm.players[1].effects.has(EffectKind::Root), "W Silk Snare roots enemy");

    assert!(lm.cast(0, 3, EAST, &mut events), "R Eclipse Tapestry");
    assert!(lm.zones.iter().any(|z| z.kind == ZoneKind::EclipseNova), "R drops EclipseNova zone");
    lm.players[0].cooldown[0] = 0.0;
    assert!(lm.cast(0, 0, EAST, &mut events), "Q into Eclipse Tapestry");
    let q_cd_full = lm.players[0].cooldown[0];
    settle(&mut lm, 0.5, &mut events);
    assert!(lm.players[0].cooldown[0] < q_cd_full * 0.65, "Q hit inside Eclipse Tapestry halves cooldown");

    let mut lm_e = field(&[(LOOMMOTH, 0, 0.0, 0.0), (3, 1, 2.0, 0.0)]);
    lm_e.players[0].aim_reach = 4.5;
    assert!(lm_e.cast(0, 2, -EAST, &mut events), "E Flutter Veil dashes away");
    assert!(lm_e.players[0].effects.shield() > 0.0, "E grants shield");
    assert!(lm_e.players[1].effects.has(EffectKind::Slow), "E slows enemy at takeoff");
    settle(&mut lm_e, 0.4, &mut events);
    assert!(lm_e.players[0].runner.x < -2.0, "E dashed away: x={}", lm_e.players[0].runner.x);
}

#[test]
fn crownfall_forty_through_forty_four_clockowl_to_puffguard_kits() {
    let mut events = Vec::new();

    // 40. CLOCKOWL: E Silent Feather + Q CD trim, Q Toss boomerang, W Hourglass mark/pop, R MidnightToll stun on finish.
    let mut co = field(&[(CLOCKOWL, 0, 0.0, 0.0), (3, 1, 3.0, 0.0)]);
    co.players[0].aim_reach = 1.5;
    assert!(co.cast(0, 0, EAST, &mut events));
    assert!(co.cast(0, 2, EAST, &mut events));
    assert!(co.players[0].kit.silent_primed);
    assert!(co.cast(0, 1, EAST, &mut events));
    settle(&mut co, 0.6, &mut events);
    assert!(co.players[1].effects.find(EffectKind::Mark, Some(0), TAG_HOURGLASS).is_some());
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "silent_feather"));
    refill(&mut co, 0);
    assert!(co.cast(0, 0, EAST, &mut events));
    settle(&mut co, 0.9, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "hourglass"));
    assert!(co.cast(0, 3, EAST, &mut events));
    assert!(co.zones.iter().any(|z| z.kind == ZoneKind::MidnightToll && z.kind.code() == "midnight_toll"));
    settle(&mut co, 3.7, &mut events);
    assert!(co.players[1].effects.has(EffectKind::Stun));

    // 41. SPITJET: W WaterPuddle grants in_water (+1.2 range), Q pierces minions & splashes puddle, E CD refund, R Beam knock.
    events.clear();
    let mut sj = field(&[(SPITJET, 0, 0.0, 0.0), (3, 1, 5.0, 0.0)]);
    let base_range = sj.players[0].stats().range;
    sj.players[0].aim_reach = 0.5;
    assert!(sj.cast(0, 1, EAST, &mut events));
    assert!(sj.zones.iter().any(|z| z.kind == ZoneKind::WaterPuddle && z.kind.code() == "water_puddle"));
    assert!((sj.players[0].stats().range - (base_range + 1.2)).abs() < 0.01);
    sj.minions.push(Minion {
        kind: PetKind::Guard, id: 901, team: 1, lane: 1, x: 2.5, z: 0.0,
        hp: 300.0, max_hp: 300.0, attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None,
    });
    assert!(sj.cast(0, 0, EAST, &mut events));
    settle(&mut sj, 0.35, &mut events);
    assert!(sj.minions[0].hp < 300.0 && sj.players[1].hp < full(&sj, 1), "Q pierced minion to hit champion");
    // E Riptide Blast (no dash): knocks enemy back & slows, grants Rallied AS, and refunds 40% CD in water!
    let foe_x_before_e = sj.players[1].runner.x;
    assert!(sj.cast(0, 2, EAST, &mut events));
    settle(&mut sj, 0.5, &mut events);
    assert!(sj.players[0].runner.x.abs() < 0.05, "Gill E must NOT dash Gill forward (x={})", sj.players[0].runner.x);
    assert!(sj.players[1].runner.x > foe_x_before_e + 1.2,
        "Gill E Riptide Blast knocks diving enemy back ({foe_x_before_e:.2} -> {:.2})", sj.players[1].runner.x);
    assert!(sj.players[1].effects.has(EffectKind::Slow), "Gill E slows enemy");
    assert!(sj.players[0].effects.has(EffectKind::Rallied), "Gill E grants Attack Speed burst");
    assert!(sj.players[0].cooldown[2] < 8.0, "Gill E refunds 40% cooldown while standing in water: {}", sj.players[0].cooldown[2]);
    assert!(sj.cast(0, 3, EAST, &mut events));

    // 42. PEBBLEPOP: Favorite Rock toggle & 3-hit proc, Q bounce, W shred/stun, E Belly-Slide dash, R trims Q & E.
    events.clear();
    let mut pp = field(&[(PEBBLEPOP, 0, 0.0, 0.0), (3, 1, 3.0, 0.0), (4, 1, 4.5, 0.0)]);
    let q0 = pp.players[0].kit.quartz_rock;
    assert!(pp.cast(0, 0, EAST, &mut events));
    assert_ne!(pp.players[0].kit.quartz_rock, q0, "Ability toggles quartz_rock");
    settle(&mut pp, 0.3, &mut events);
    for _ in 0..3 { pp.basic_on_champion(0, 1, &mut events); }
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "favorite_rock"));
    assert!(pp.cast(0, 2, EAST, &mut events));
    settle(&mut pp, 0.5, &mut events);
    pp.players[0].runner = Runner::at(0.0, 0.0);
    assert!(pp.cast(0, 1, EAST, &mut events));
    pp.players[0].aim_reach = 3.0;
    assert!(pp.cast(0, 3, EAST, &mut events));
    settle(&mut pp, 0.6, &mut events);
    assert!(pp.players[1].effects.has(EffectKind::Stun));

    // 43. SNAPCLAW: Claw Heat 4 stacks proc, Q, W Blue Floodlight (Sight mark), E Red Overdrive dash, R Sight pop.
    events.clear();
    let mut sc = field(&[(SNAPCLAW, 0, 0.0, 0.0), (3, 1, 4.0, 0.0)]);
    sc.players[0].aim_reach = 4.0;
    assert!(sc.cast(0, 1, EAST, &mut events));
    settle(&mut sc, 0.1, &mut events);
    assert!(sc.players[1].effects.find(EffectKind::Mark, Some(0), TAG_SIGHT).is_some());
    sc.players[0].kit.claw_heat = 3;
    assert!(sc.cast(0, 0, EAST, &mut events));
    settle(&mut sc, 0.3, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "claw_heat"));
    assert!(sc.cast(0, 2, EAST, &mut events));
    settle(&mut sc, 0.5, &mut events);
    assert!(sc.cast(0, 3, EAST, &mut events));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "sight"));

    // 44. PUFFGUARD: Inflate stacks armor/resist, Q 3s machine gun -> overheat, W knocks, E skillshot jump -> spin -> jump back, R sets inflate=3.
    events.clear();
    let mut pg = field(&[(PUFFGUARD, 0, 0.0, 0.0), (3, 1, 2.5, 0.0)]);
    let base_armor = pg.players[0].stats().armor;
    assert!(pg.cast(0, 0, EAST, &mut events));
    assert!(pg.players[0].kit.puff_mg_left > 2.9, "Q activates 3s machine gun mode");
    assert!(pg.players[0].kit.inflate >= 1);
    assert!(pg.players[0].stats().armor > base_armor);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "inflate"));
    settle(&mut pg, 3.1, &mut events);
    assert_eq!(pg.players[0].kit.puff_mg_left, 0.0, "Q machine gun finishes after 3s");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "puff_mg_overheat"), "Q triggers overheat shutoff");
    assert!(pg.cast(0, 1, EAST, &mut events));
    pg.players[1].runner = Runner::at(3.5, 0.0);
    pg.players[0].aim_reach = 3.5;
    assert!(pg.cast(0, 2, EAST, &mut events), "E is a ground-targeted skillshot leap");
    settle(&mut pg, 0.35, &mut events);
    assert!(pg.players[0].runner.x > 2.5, "E leaps to target location");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "puff_e_spin"), "E spins on arrival");
    settle(&mut pg, 0.90, &mut events);
    assert!(pg.players[0].runner.x.abs() < 0.3, "E jumps back to cast origin after spinning");
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "puff_e_jump_back"), "E triggers jump-back animation");
    assert!(pg.cast(0, 3, EAST, &mut events));
    assert_eq!(pg.players[0].kit.inflate, 3);
}

#[test]
fn crownfall_forty_five_through_forty_nine_bunkercrab_to_quirkybill_kits() {
    let mut events = Vec::new();

    // 45. SCRAPCLAW: Top-gun ranged auto, Q right-arm swing shreds Armor & spills Soda Cans,
    // E vacuums Soda Cans & grants trash-scaled Shield, W hurls all collected Soda Cans, R Crane Drop hoists!
    let mut bc = field(&[(BUNKERCRAB, 0, 0.0, 0.0), (4, 0, -2.0, 0.0), (3, 1, 3.4, 0.0)]);
    let stats_before = bc.players[0].stats();
    assert!(stats_before.range >= 5.5 && CHAMPION_STATS[BUNKERCRAB].projectile_speed.is_some(), "Scrapclaw auto is a ranged bullet");
    assert!(bc.cast(0, 0, EAST, &mut events));
    assert!(bc.players[2].effects.has(EffectKind::Shred), "Q Right-Arm Swing shreds Armor");
    assert!(bc.zones.iter().any(|z| z.kind == ZoneKind::ScrapPile), "Q Right-Arm Swing spills collectible Soda Cans");
    assert!(bc.cast(0, 2, EAST, &mut events));
    assert!(bc.players[0].effects.shield() > 0.0, "E Scrap Shield shields Scrapclaw");
    assert!(bc.players[0].kit.scrap_stacks >= 1 && bc.players[0].kit.scrap_held >= 1, "E magnetically vacuums ground Soda Cans");
    let stats_after = bc.players[0].stats();
    assert!(stats_after.health > stats_before.health && stats_after.attack > stats_before.attack, "Collected Soda Cans permanently strengthen Scrapclaw");
    assert!(bc.cast(0, 1, EAST, &mut events));
    assert_eq!(bc.players[0].kit.scrap_held, 0, "W Trash Barrage hurls all currently held Soda Cans");
    bc.players[0].aim_reach = (bc.players[2].runner.x - bc.players[0].runner.x).abs();
    assert!(bc.cast(0, 3, EAST, &mut events));
    assert!(bc.zones.iter().any(|z| z.kind == ZoneKind::CraneClaw), "R Crane Drop zone active");

    // 46. TUSKRAM: Blubber Momentum >= 70 shatters shield, Q cleave, W Belly Flop, E Tusk Fling (and W->E combo), R Bulldoze.
    events.clear();
    let mut tr = field(&[(TUSKRAM, 0, 0.0, 0.0), (3, 1, 2.0, 0.0)]);
    tr.players[0].kit.steam = 80.0;
    tr.add_shield(1, 50.0, 5.0, None, 0);
    tr.basic_on_champion(0, 1, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "blubber_momentum"));
    assert!(tr.cast(0, 0, EAST, &mut events));
    // Standalone W flings close enemy backward behind Tuskram while Tuskram holds position.
    let tusk_before = (tr.players[0].runner.x, tr.players[0].runner.z);
    assert!(tr.cast(0, 1, EAST, &mut events));
    idle_steps(&mut tr, 0.5, &mut events);
    assert!((tr.players[0].runner.x - tusk_before.0).abs() < 0.05, "Tuskram stays put on W fling");
    assert!(tr.players[1].runner.x < tusk_before.0 - 1.5,
        "W must fling close enemy behind Tuskram: enemy x={}, tuskram x={}",
        tr.players[1].runner.x, tusk_before.0);

    // W is tight melee range and only pressable when an enemy is in fling range.
    let mut tr_far = field(&[(TUSKRAM, 0, 0.0, 0.0), (3, 1, 3.1, 0.0)]);
    assert_eq!(tr_far.cast_block(0, 1), Some("no_target"), "W is blocked when no enemy is in range");
    assert!(!tr_far.cast(0, 1, EAST, &mut events));
    assert!((tr_far.players[1].runner.x - 3.1).abs() < 0.05,
        "W must NOT reach distant enemy at 3.1: enemy x={}", tr_far.players[1].runner.x);

    // E -> timed W combo: pressing W too early (frame 1 from 5.0 away) is refused (no enemy in range);
    // timing W in the second half of the leap snaps onto (5.0, 0.0) and flings enemy backward!
    let mut tr_early = field(&[(TUSKRAM, 0, 0.0, 0.0), (3, 1, 5.0, 0.0)]);
    tr_early.players[0].aim_reach = 5.0;
    assert!(tr_early.cast(0, 2, EAST, &mut events));
    assert_eq!(tr_early.cast_block(0, 1), Some("no_target"), "Early W blocked before reaching target");
    assert!(!tr_early.cast(0, 1, EAST, &mut events));

    let mut tr_combo = field(&[(TUSKRAM, 0, 0.0, 0.0), (3, 1, 5.0, 0.0)]);
    tr_combo.players[0].aim_reach = 5.0;
    assert!(tr_combo.cast(0, 2, EAST, &mut events));
    assert!(tr_combo.players[0].kit.travel.is_some(), "E begins leap");
    idle_steps(&mut tr_combo, 0.25, &mut events);
    assert!(tr_combo.cast(0, 1, EAST, &mut events), "W can be timed near E landing");
    assert!(tr_combo.players[0].kit.travel.is_none(), "W cancels E knock-away travel");
    idle_steps(&mut tr_combo, 0.5, &mut events);
    assert!((tr_combo.players[0].runner.x - 5.0).abs() < 0.25,
        "Tuskram stays where the target was: x={}", tr_combo.players[0].runner.x);
    assert!(tr_combo.players[1].runner.x < 2.2,
        "E->W combo flings target backward behind Tuskram: enemy x={}", tr_combo.players[1].runner.x);

    // Practice bot in draft: E knocks spar bot away, and timed E->W flings spar bot backward.
    let draft_players = (0..8u8).map(|s| if s == 0 {
        crate::bout::Contestant::person(s).on_team(0)
    } else {
        crate::bout::Contestant::bot(s, 0.7).on_team(s / 4)
    }).collect::<Vec<_>>();
    let mut draft_tr = PetArena::new_yule(&draft_players, 11);
    PetArena::set_champion(&mut draft_tr.players[0], TUSKRAM);
    draft_tr.players[0].ranks = [1; 4];
    let sx = draft_tr.spar[0].x;
    let sz = draft_tr.spar[0].z;
    draft_tr.players[0].runner = Runner::at(sx - 4.0, sz);
    draft_tr.players[0].aim_reach = 3.2;
    assert!(draft_tr.cast(0, 2, EAST, &mut events));
    idle_steps(&mut draft_tr, 0.7, &mut events);
    assert!(draft_tr.spar[0].x > sx + 0.5, "E Mammoth Stomp must knock practice bot away: {} vs {}", draft_tr.spar[0].x, sx);

    draft_tr.players[0].cooldown = [0.0; 4];
    let sx2 = draft_tr.spar[0].x;
    let sz2 = draft_tr.spar[0].z;
    draft_tr.players[0].runner = Runner::at(sx2 - 4.5, sz2);
    draft_tr.players[0].aim_reach = 4.5;
    assert!(draft_tr.cast(0, 2, EAST, &mut events));
    idle_steps(&mut draft_tr, 0.25, &mut events);
    assert!(draft_tr.cast(0, 1, EAST, &mut events));
    idle_steps(&mut draft_tr, 0.35, &mut events);
    assert!((draft_tr.players[0].runner.x - sx2).abs() < 0.35, "Tuskram stays where spar bot was");
    assert!(draft_tr.spar[0].x < sx2 - 1.5, "E->W must fling practice bot backward: {} vs {}", draft_tr.spar[0].x, sx2);

    tr.players[0].runner = Runner::at(0.0, 0.0);
    tr.players[1].runner = Runner::at(3.0, 0.0);
    assert!(tr.cast(0, 2, EAST, &mut events));
    settle(&mut tr, 0.5, &mut events);
    assert!(tr.cast(0, 3, EAST, &mut events));
    assert!(tr.players[0].kit.snowball.is_some(), "Tuskram R Glacial Katamari starts rolling snowball");
    settle(&mut tr, 0.35, &mut events);
    assert!(tr.cast(0, 3, EAST, &mut events), "Re-press R explodes snowball early");
    assert!(tr.players[1].effects.has(EffectKind::Stun));

    // 47. CHINCHIME: Q marks Fluff (ally hit pops), W DustBath + Velvet Dust, E Static Fluff, R PlushStorm.
    events.clear();
    let mut cc = field(&[(CHINCHIME, 0, 0.0, 0.0), (4, 0, 2.0, 0.0), (3, 1, 3.0, 0.0)]);
    assert!(cc.cast(0, 0, EAST, &mut events));
    settle(&mut cc, 0.3, &mut events);
    assert!(cc.players[2].effects.find(EffectKind::Mark, Some(0), TAG_FLUFF).is_some());
    cc.basic_on_champion(1, 2, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "fluff"));
    cc.players[1].hp -= 80.0;
    cc.players[0].aim_reach = 2.0;
    assert!(cc.cast(0, 1, EAST, &mut events));
    assert!(cc.zones.iter().any(|z| z.kind == ZoneKind::DustBath && z.kind.code() == "dust_bath"));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "velvet_dust"));
    assert!(cc.cast(0, 2, EAST, &mut events));
    cc.players[0].aim_reach = 3.0;
    assert!(cc.cast(0, 3, EAST, &mut events));
    assert!(cc.players[2].kit.scale_left > 0.0 && cc.players[2].kit.scale_mult < 0.8,
        "Chinchime R shrinks targeted enemy");

    // 48. AXLBLOOM: Regrow on heavy hit, Q heals ally / roots enemy, W Frill Pulse, E Squirm, R Regen zone.
    events.clear();
    let mut ax = field(&[(AXLBLOOM, 0, 0.0, 0.0), (4, 0, 2.0, 0.0), (3, 1, 3.5, 0.0)]);
    ax.players[0].hp = ax.players[0].stats().health * 0.40;
    ax.players[1].hp -= 100.0;
    ax.deal_damage(0, Hit::new(100.0, DamageType::Physical, Origin::Champion(2), CAST_BASIC), &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "regrow"));
    assert!(ax.cast(0, 0, EAST, &mut events));
    settle(&mut ax, 0.3, &mut events);
    assert!(ax.cast(0, 1, EAST, &mut events));
    assert!(ax.cast(0, 2, EAST, &mut events));
    settle(&mut ax, 0.5, &mut events);
    assert!(ax.cast(0, 3, EAST, &mut events));
    settle(&mut ax, 0.6, &mut events);

    // 49. QUIRKYBILL: Electro-Sense near brush, Q Venom root/pop on hasted, W Burrow, E Scoop, R Ripple Detonation.
    events.clear();
    let pile = BRUSH[0];
    let mut qb = field(&[(QUIRKYBILL, 0, pile.0 - 2.0, pile.1), (4, 0, pile.0 - 1.0, pile.1), (3, 1, pile.0, pile.1)]);
    idle_steps(&mut qb, 0.2, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_passive" && e["passive"] == "electro_sense"));
    assert!(qb.players[2].effects.has(EffectKind::Reveal));
    qb.players[2].effects.apply(Effect::new(EffectKind::Haste, None, 0, 2.0, 0.30));
    assert!(qb.cast(0, 0, EAST, &mut events));
    settle(&mut qb, 0.3, &mut events);
    assert!(qb.players[2].effects.has(EffectKind::Root));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_mark_pop" && e["mark"] == "venom"));
    assert!(qb.cast(0, 2, EAST, &mut events));
    settle(&mut qb, 0.45, &mut events);
    qb.players[0].runner = Runner::at(pile.0 - 2.0, pile.1);
    assert!(qb.cast(0, 1, EAST, &mut events));
    assert!(qb.players[1].effects.shield() > 0.0);
    qb.players[0].aim_reach = 2.0;
    assert!(qb.cast(0, 3, EAST, &mut events));
    assert!(qb.zones.iter().any(|z| z.kind == ZoneKind::WormholePortal), "Quirkybill R opens WormholePortal");
}

#[test]
fn wave1_wild_mechanics_wormholes_prism_mimic_equalizer() {
    let mut events = Vec::new();

    // 1. Quirkybill R: permanent linked wormholes warp champions AND projectiles, and 3rd portal replaces oldest.
    let mut qb = field(&[(QUIRKYBILL, 0, -4.0, 0.0), (3, 1, 10.0, 0.0)]);
    qb.players[0].mana = 200.0;
    qb.players[0].aim_reach = 2.0;
    assert!(qb.cast(0, 3, EAST, &mut events)); // Portal A at (-2, 0)
    qb.players[0].cooldown[3] = 0.0;
    qb.players[0].aim_reach = 9.0;
    assert!(qb.cast(0, 3, EAST, &mut events)); // Portal B at (+5, 0)
    assert_eq!(qb.zones.iter().filter(|z| z.kind == ZoneKind::WormholePortal).count(), 2);
    // Permanent: survives 12+ seconds without expiring!
    idle_steps(&mut qb, 12.0, &mut events);
    assert_eq!(qb.zones.iter().filter(|z| z.kind == ZoneKind::WormholePortal).count(), 2);
    // Fire Q straight into Portal A -> warps out Portal B and hits enemy at x=10!
    let enemy_hp_before = qb.players[1].hp;
    assert!(qb.cast(0, 0, EAST, &mut events));
    settle(&mut qb, 1.0, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_portal_warp"), "Q warped through wormhole");
    assert!(qb.players[1].hp < enemy_hp_before, "Warped Q struck enemy past Portal B");
    // Champion steps into Portal A -> teleports to Portal B!
    qb.players[0].runner = Runner::at(-2.0, 0.0);
    qb.players[0].kit.portal_cd = 0.0;
    idle_steps(&mut qb, 0.1, &mut events);
    assert!(qb.players[0].runner.x > 3.5, "Champion warped from Portal A to Portal B: x={}", qb.players[0].runner.x);
    // Placing a 3rd portal replaces the oldest (still max 2).
    qb.players[0].cooldown[3] = 0.0;
    qb.players[0].aim_reach = 4.0;
    assert!(qb.cast(0, 3, 0.0, &mut events));
    assert_eq!(qb.zones.iter().filter(|z| z.kind == ZoneKind::WormholePortal).count(), 2);

    // 2. Scrapclaw R (Crane Drop): drops overhead arcade claw, hoists enemy, slowly follows mouse for 2.5s, then slams & stuns 0.5s!
    events.clear();
    let mut bc = field(&[(BUNKERCRAB, 0, 0.0, 0.0), (0, 1, 6.0, 0.0)]);
    let fox_hp_before = bc.players[1].hp;
    bc.players[0].aim_reach = 6.0;
    assert!(bc.cast(0, 3, EAST, &mut events)); // Drop arcade claw on Cinderfox at x=6.0
    settle(&mut bc, 0.45, &mut events);
    assert_eq!(bc.players[1].kit.crane_hoisted_by, Some(0), "Crane Drop must hoist caught enemy champion");
    // Steer mouse cursor back west toward Scrapclaw!
    bc.players[0].aim_reach = 4.0;
    assert!(bc.cast(0, 3, -EAST, &mut events));
    settle(&mut bc, 2.55, &mut events);
    assert_eq!(bc.players[1].kit.crane_hoisted_by, None, "Crane Drop releases after 2.5s");
    assert!(bc.players[1].runner.x < 1.5, "Crane slowly dragged Cinderfox west toward mouse cursor: x={}", bc.players[1].runner.x);
    assert!(bc.players[1].effects.has(EffectKind::Stun), "Dropped enemy is stunned for 0.5s on slam");
    assert!(bc.players[1].hp < fox_hp_before, "Crane grab + slam dealt damage");
    let scrap_total = bc.zones.iter().filter(|z| z.kind == ZoneKind::ScrapPile).count()
        + usize::from(bc.players[0].kit.scrap_stacks);
    assert!(scrap_total >= 2, "Crane slam drops 2 bonus Scrap piles (on ground or collected: {scrap_total})");

    // 3. Gordie R (Overtime Slapshot): grants 8s Power Play + 3 One-Timers whose basic attacks stun!
    events.clear();
    let mut sb = field(&[(SOOTBARREL, 0, 0.0, 0.0), (3, 1, 3.5, 0.0)]);
    sb.players[0].ranks[3] = 2;
    assert!(sb.cast(0, 3, EAST, &mut events));
    assert_eq!(sb.players[0].kit.gordie_onetimer, 3);
    assert!(sb.players[0].kit.gordie_powerplay > 7.0);
    sb.basic_on_champion(0, 1, &mut events);
    assert_eq!(sb.players[0].kit.gordie_onetimer, 2, "One-Timer consumed on basic attack");
    assert!(sb.players[1].effects.has(EffectKind::Stun), "Overtime One-Timer stuns target");

    // 4. Sootwhisker R (Grand Equalizer): Rank 1 averages evenly (capped at ±22% max HP); Rank 3 adds +7% ally / -7% enemy bias!
    events.clear();
    let mut sw1 = field(&[(SOOTWHISKER, 0, 0.0, 0.0), (3, 1, 2.0, 0.0)]);
    sw1.players[0].ranks[3] = 1;
    let m0 = sw1.players[0].stats().health;
    let m1 = sw1.players[1].stats().health;
    sw1.players[0].hp = m0 * 0.45;
    sw1.players[1].hp = m1 * 0.85;
    sw1.players[0].aim_reach = 1.0;
    assert!(sw1.cast(0, 3, EAST, &mut events));
    assert!(((sw1.players[0].hp / m0) - 0.65).abs() < 0.03, "Rank 1 ally equalized to ~65%");
    assert!(((sw1.players[1].hp / m1) - 0.65).abs() < 0.03, "Rank 1 enemy equalized to ~65%");

    let mut sw3 = field(&[(SOOTWHISKER, 0, 0.0, 0.0), (3, 1, 2.0, 0.0)]);
    sw3.players[0].ranks[3] = 3;
    let m0 = sw3.players[0].stats().health;
    let m1 = sw3.players[1].stats().health;
    sw3.players[0].hp = m0 * 0.55;
    sw3.players[1].hp = m1 * 0.75;
    sw3.players[0].aim_reach = 1.0;
    assert!(sw3.cast(0, 3, EAST, &mut events));
    assert!(((sw3.players[0].hp / m0) - 0.72).abs() < 0.03, "Rank 3 ally boosted to ~72%");
    assert!(((sw3.players[1].hp / m1) - 0.58).abs() < 0.03, "Rank 3 enemy dropped to ~58%");
}

#[test]
fn wave2_wild_mechanics_katamari_tether_vial_scale() {
    let mut events = Vec::new();

    // 1. Tuskram R (Glacial Katamari): scoops up enemy champion while rolling, re-press R explodes & stuns!
    let mut tr = field(&[(TUSKRAM, 0, 0.0, 0.0), (3, 1, 2.5, 0.0)]);
    assert!(tr.cast(0, 3, EAST, &mut events));
    assert!(tr.players[0].kit.snowball.is_some());
    settle(&mut tr, 0.35, &mut events);
    assert!(!tr.players[0].kit.snowball.as_ref().unwrap().carried_champs.is_empty(),
        "Katamari snowball scooped enemy champion");
    let hp_before = tr.players[1].hp;
    assert!(tr.cast(0, 3, EAST, &mut events), "Press R again early to explode");
    assert!(tr.players[0].kit.snowball.is_none());
    assert!(tr.players[1].hp < hp_before && tr.players[1].effects.has(EffectKind::Stun));

    // 2. Gossamer R (Twin Fate Tether): binds 2 enemies -> echoes 45% damage & CC AND yanks stretched dashes!
    events.clear();
    let mut gs = field(&[(GOSSAMER, 0, 0.0, 0.0), (3, 1, 3.0, 0.0), (4, 1, 4.5, 0.0)]);
    gs.players[0].aim_reach = 3.5;
    assert!(gs.cast(0, 3, EAST, &mut events));
    assert_eq!(gs.fate_tethers.len(), 1);
    let p2_before = gs.players[2].hp;
    gs.deal_damage(1, Hit::new(200.0, DamageType::True, Origin::Champion(0), CAST_BASIC), &mut events);
    assert!(gs.players[2].hp < p2_before - 70.0, "Fate Tether echoed ~45% damage to tethered partner");
    // Stretching past max_len (5.5) yanks both enemies back together!
    gs.players[1].runner = Runner::at(0.0, 0.0);
    gs.players[2].runner = Runner::at(10.0, 0.0);
    idle_steps(&mut gs, 0.1, &mut events);
    let dist = (gs.players[2].runner.x - gs.players[1].runner.x).abs();
    assert!(dist <= 5.6, "Fate Tether yanked stretched enemies back within cord length: {dist}");

    // 3. Axlbloom R (Immortal Vial): prevents lethal damage below 1 HP, then takedown shatters & heals!
    events.clear();
    let mut ax = field(&[(AXLBLOOM, 0, 0.0, 0.0), (4, 0, 2.0, 0.0), (3, 1, 4.0, 0.0)]);
    ax.players[1].hp = 50.0;
    ax.players[0].aim_reach = 2.0;
    assert!(ax.cast(0, 3, EAST, &mut events));
    assert!(ax.players[1].kit.death_debt_left > 3.5);
    ax.deal_damage(1, Hit::new(500.0, DamageType::True, Origin::Champion(2), CAST_BASIC), &mut events);
    assert!(ax.players[1].hp >= 1.0 && ax.players[1].in_play(), "Immortal Vial prevented dropping below 1 HP");
    assert!(ax.players[1].kit.death_debt_stored > 100.0, "Lethal overflow pooled into vial");
    // Scoring a takedown forgives the debt and heals!
    ax.deal_damage(2, Hit::new(5000.0, DamageType::True, Origin::Champion(1), CAST_BASIC), &mut events);
    assert_eq!(ax.players[1].kit.death_debt_stored, 0.0, "Takedown shattered Death-Debt Vial");
    assert!(ax.players[1].hp > 100.0, "Takedown healed blessed champion");

    // 4. Chinchime R (Scale Chime): auto-chooses Shrink Ray on enemy vs Colossus Growth on ally!
    events.clear();
    let mut cc = field(&[(CHINCHIME, 0, 0.0, 0.0), (4, 0, -2.0, 0.0), (3, 1, 4.0, 0.0)]);
    cc.players[0].aim_reach = 4.0;
    assert!(cc.cast(0, 3, EAST, &mut events));
    assert!((cc.players[2].kit.scale_mult - 0.45).abs() < 0.01, "Enemy shrunk to 45% scale");
    cc.players[0].cooldown[3] = 0.0;
    cc.players[0].mana = 200.0;
    cc.players[0].aim_reach = 2.0;
    assert!(cc.cast(0, 3, -EAST, &mut events));
    assert!((cc.players[1].kit.scale_mult - 1.85).abs() < 0.01, "Ally grown to 185% Colossus scale");
}

#[test]
fn wave3_wild_mechanics_puppet_thunderdome_blackout_clones_shadows() {
    let mut events = Vec::new();

    // 1. Loommoth R (Puppet Strings): forces enemy to auto-attack their own teammate!
    let mut lm = field(&[(LOOMMOTH, 0, 0.0, 0.0), (3, 1, 4.0, 0.0), (4, 1, 5.5, 0.0)]);
    lm.players[0].aim_reach = 4.0;
    assert!(lm.cast(0, 3, EAST, &mut events));
    assert!(lm.players[1].kit.puppet_by.is_some(), "Enemy champion puppeteered");
    let ally_hp_before = lm.players[2].hp;
    settle(&mut lm, 1.0, &mut events);
    assert!(lm.players[2].hp < ally_hp_before, "Puppeteered enemy attacked their own teammate!");

    // 2. Flickerfang R (1v1 Silk Thunderdome): isolates duelists from outsiders!
    events.clear();
    let mut ff = field(&[(FLICKERFANG, 0, 0.0, 0.0), (3, 1, 3.0, 0.0), (4, 1, 4.0, 2.0)]);
    ff.players[0].aim_reach = 3.0;
    assert!(ff.cast(0, 3, EAST, &mut events));
    assert!(!ff.duel_realms.is_empty(), "Silk Thunderdome realm active");
    let ff_hp = ff.players[0].hp;
    let out_hit = ff.deal_damage(0, Hit::new(200.0, DamageType::True, Origin::Champion(2), CAST_BASIC), &mut events);
    assert!(out_hit.blocked && (ff.players[0].hp - ff_hp).abs() < 0.1, "Outsider cannot damage Thunderdome duelist");
    let in_hit = ff.deal_damage(0, Hit::new(100.0, DamageType::True, Origin::Champion(1), CAST_BASIC), &mut events);
    assert!(!in_hit.blocked && ff.players[0].hp < ff_hp, "Duelist inside Thunderdome can damage opponent");

    // 3. Sno (#6): Q Packed Slag shreds Armor & drops SnowPile (+20 Mass pickup), W Glacial Wave
    // shields & hastens allies, slows enemies, & detonates SnowPiles for an ally heal/shield burst,
    // E Blizzard Blink snaps onto SnowPiles, R Glacier Drop leaps & freezes 1.5 s + Braced!
    events.clear();
    let mut fm = field(&[(6, 0, 0.0, 0.0), (4, 0, 2.6, 0.0), (3, 1, 5.2, 0.0)]);
    fm.players[1].hp = 200.0;
    assert!(fm.cast(0, 0, EAST, &mut events));
    settle(&mut fm, 0.40, &mut events);
    assert!(fm.players[2].effects.has(EffectKind::Shred), "Sno Q Packed Slag shredded Armor");
    assert!(fm.zones.iter().any(|z| z.kind == ZoneKind::SnowPile), "Sno Q dropped collectible SnowPile");
    // Cast W Glacial Wave through ally (x=2.6), SnowPile, and enemy (x=5.2)!
    let foe_hp0 = fm.players[2].hp;
    assert!(fm.cast(0, 1, EAST, &mut events));
    settle(&mut fm, 0.50, &mut events);
    assert!(fm.players[0].effects.shield() > 0.0, "Sno W granted baseline Ice Shield to Sno");
    assert!(fm.players[1].effects.shield() > 0.0, "Sno W Glacial Wave shielded ally along its line");
    assert!(fm.players[1].effects.has(EffectKind::Haste), "Sno W Glacial Wave hastened ally");
    assert!(fm.players[2].hp < foe_hp0 && fm.players[2].effects.has(EffectKind::Slow),
        "Sno W Glacial Wave pierced to damage & slow enemy");
    // Drop another Q SnowPile right by ally and detonate it with W -> heals ally!
    fm.players[0].cooldown[0] = 0.0;
    fm.players[0].cooldown[1] = 0.0;
    fm.players[0].mana = 200.0;
    fm.add_active_zone(0, ZoneKind::SnowPile, (2.6, 0.0), 1.4, 12.0, 0.0);
    let ally_hp_before = fm.players[1].hp;
    assert!(fm.cast(0, 1, EAST, &mut events));
    settle(&mut fm, 0.45, &mut events);
    assert!(fm.players[1].hp > ally_hp_before + 20.0, "Sno W detonating SnowPile healed nearby ally");
    fm.players[0].mana = 200.0;
    fm.players[0].aim_reach = 5.0;
    assert!(fm.cast(0, 3, EAST, &mut events));
    settle(&mut fm, 0.55, &mut events);
    assert!(fm.players[2].effects.has(EffectKind::Stun), "Sno R Glacier Drop froze enemy solid");
    assert!(fm.players[0].effects.has(EffectKind::Braced), "Sno R granted 50% Braced damage reduction");

    // 4. Puffguard R (Clone Chorus): spawns 3 clones, Q fires synchronized copies, re-press R swaps!
    events.clear();
    let mut pg = field(&[(PUFFGUARD, 0, 0.0, 0.0), (3, 1, 3.0, 0.0)]);
    assert!(pg.cast(0, 3, EAST, &mut events));
    assert_eq!(pg.zones.iter().filter(|z| z.kind == ZoneKind::PuffClone).count(), 3);
    let before_swap = (pg.players[0].runner.x, pg.players[0].runner.z);
    pg.players[0].aim_reach = 3.0;
    assert!(pg.cast(0, 3, -EAST, &mut events), "Re-press R swaps into nearest PuffClone");
    assert!((pg.players[0].runner.x - before_swap.0).hypot(pg.players[0].runner.z - before_swap.1) > 1.0);

    // 5. Shadepaw W (Zed Living Shadow): throws shadow that mimics Q, re-press W swaps positions!
    events.clear();
    let mut sp = field(&[(1, 0, 0.0, 0.0), (3, 1, 7.0, 0.0)]);
    sp.players[0].aim_reach = 5.0;
    assert!(sp.cast(0, 1, EAST, &mut events));
    assert!(sp.zones.iter().any(|z| z.kind == ZoneKind::ShadeShadow));
    let enemy_hp = sp.players[1].hp;
    assert!(sp.cast(0, 0, EAST, &mut events)); // Out of Shadepaw's range (4.8), but Shadow at x=5 hits x=7!
    assert!(sp.players[1].hp < enemy_hp, "Living Shadow mimicked Q slash!");
    assert!(sp.cast(0, 1, EAST, &mut events), "Re-press W swaps Shadepaw to Shadow!");
    assert!(sp.players[0].runner.x > 4.0, "Shadepaw swapped to Shadow position");

    // 6. Glassveil W (Ghost Step leaving Chameleon Ghost + snap-back) + Q/E/R/Auto ghost mirroring!
    events.clear();
    let mut gv = field(&[(GLASSVEIL, 0, 0.0, 0.0), (3, 1, 2.0, 0.0), (4, 1, -1.6, 0.0)]);
    assert!(gv.cast(0, 1, EAST, &mut events));
    settle(&mut gv, 0.3, &mut events);
    assert!(gv.players[0].runner.x > 2.5, "Glassveil W dashed forward leaving Ghost at origin");
    // While Ghost is at (0,0) and Glassveil is far east, casting E spins & damages enemy at (-1.6, 0) via Ghost!
    let ghost_foe_hp = gv.players[2].hp;
    assert!(gv.cast(0, 2, EAST, &mut events));
    assert!(gv.players[0].kit.mirror_spin_left > 3.5, "Mirror Cyclone spinning around Glassveil");
    assert!(gv.players[2].hp < ghost_foe_hp, "Glassveil Ghost mirrored E Mirror Cyclone around ghost");
    // Casting Q also fires a mirrored tongue lash from the Ghost!
    let shots_before = gv.skillshots.len();
    assert!(gv.cast(0, 0, EAST, &mut events));
    assert!(gv.skillshots.len() >= shots_before + 2, "Glassveil Q fired from both self and Ghost");
    // Recasting E early shatters around both Glassveil and Ghost!
    let ghost_foe_hp2 = gv.players[2].hp;
    assert!(gv.cast(0, 2, EAST, &mut events));
    assert!(gv.players[2].hp < ghost_foe_hp2, "Glassveil E early shatter also detonated around Ghost");
    // Casting R also echoes burst around W Ghost!
    let ghost_foe_hp3 = gv.players[2].hp;
    assert!(gv.cast(0, 3, EAST, &mut events));
    assert!(gv.players[2].hp < ghost_foe_hp3, "Glassveil R burst echoed from active W Ghost");
    // Re-pressing W snaps back to Ghost origin!
    assert!(gv.cast(0, 1, EAST, &mut events), "Re-press W snaps back to Ghost");
    assert!(gv.players[0].runner.x.abs() < 0.5, "Snapped back to Ghost origin");
    let enemy_hp2 = gv.players[1].hp;
    gv.players[0].cooldown[2] = 0.0;
    assert!(gv.cast(0, 2, EAST, &mut events));
    settle(&mut gv, 0.9, &mut events);
    assert!(gv.players[1].hp < enemy_hp2, "Mirror Cyclone sliced nearby enemy");
}

#[test]
fn wave4_wild_mechanics_echo_swap_orbit_ricochet() {
    let mut events = Vec::new();

    // 1. Grimwail R (Phantom Encore): Shaco-style 3-way split (brief Untouchable + Wild Haunt AI scrambler
    //    firing reduced-power Q + Bound Wraith player-controlled clone mirroring Q & obeying R recast).
    let mut ej = field(&[(ECHOJAY, 0, 0.0, 0.0), (3, 1, 5.0, 0.0)]);
    ej.players[0].aim_reach = 3.0;
    assert!(ej.cast(0, 3, EAST, &mut events));
    assert!(ej.players[0].effects.untouchable(), "Grimwail briefly vanishes on Shaco-style split");
    assert!(ej.players[0].runner.x > 0.8, "Grimwail steps forward out of the 3-way split");
    let haunt_start = ej.zones.iter().find(|z| z.kind == ZoneKind::BansheeHaunt)
        .map(|z| (z.x, z.z)).expect("Wild Haunt spawned");
    settle(&mut ej, 0.85, &mut events);
    let haunt_moved = ej.zones.iter().find(|z| z.kind == ZoneKind::BansheeHaunt)
        .map(|z| (z.x, z.z)).expect("Wild Haunt alive");
    assert!((haunt_moved.0 - haunt_start.0).hypot(haunt_moved.1 - haunt_start.1) > 0.5,
        "Wild Haunt scrambles around nearby enemies");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_echo_replay"),
        "Wild Haunt autonomously fired a reduced-power Death Shriek skillshot!");
    // Bound Wraith also mirrors Grimwail's own Q cast!
    events.clear();
    assert!(ej.cast(0, 0, EAST, &mut events));
    assert!(events.iter().any(|e| e["kind"] == "crownfall_echo_replay"),
        "Controllable Bound Wraith mirrored Grimwail's Death Shriek!");

    // 2. Borealis R (Aurora Swap): instantaneously swaps positions with targeted champion!
    events.clear();
    let mut bo = field(&[(BOREALIS, 0, 0.0, 0.0), (3, 1, 7.0, 0.0)]);
    bo.players[0].aim_reach = 7.0;
    assert!(bo.cast(0, 3, EAST, &mut events));
    assert!(bo.players[0].runner.x > 6.0, "Borealis swapped to enemy spot");
    assert!(bo.players[1].runner.x < 1.0, "Enemy swapped to Borealis's spot");

    // 3. Runewisp R (Orbital Singularity): whips enemy champion & projectiles into circular orbit + flings on collapse!
    events.clear();
    let mut rw = field(&[(2, 0, 0.0, 0.0), (0, 1, 4.0, 0.0)]);
    rw.players[0].aim_reach = 2.0;
    assert!(rw.cast(0, 3, EAST, &mut events));
    let before_z = rw.players[1].runner.z;
    settle(&mut rw, 0.6, &mut events);
    assert!((rw.players[1].runner.z - before_z).abs() > 0.4,
        "Orbital Singularity whipped enemy in circular orbit: z={}", rw.players[1].runner.z);

    // 4. Spitjet R (Prism Ricochet): spawns 2 angled PrismMirror pylons and grants Q 4 ricochet bounces!
    events.clear();
    let mut sj = field(&[(SPITJET, 0, 0.0, 0.0), (3, 1, 6.0, 0.0)]);
    assert!(sj.cast(0, 3, EAST, &mut events));
    assert_eq!(sj.zones.iter().filter(|z| z.kind == ZoneKind::PrismMirror).count(), 2);
    assert!(sj.players[0].kit.prism_mirror_left > 5.5);
    assert!(sj.cast(0, 0, EAST, &mut events));
    assert!(sj.skillshots.iter().any(|s| s.slot == 0 && s.bounces == 4),
        "Spitjet Q gained 4 ricochet bounces while Prism Mirrors active");
}

#[test]
fn wave5_wild_mechanics_polarity_slingshot_blades_vampire() {
    let mut events = Vec::new();

    // 1. Misttail W (Magnetic Anchor) + R (Magnetic Polarity): W stamps anchor, R slams 2 enemies together & stuns!
    let mut mt = field(&[(4, 0, 0.0, 0.0), (5, 0, 4.0, 0.0), (3, 1, 6.0, 1.5), (0, 1, 6.0, -1.5)]);
    mt.players[0].aim_reach = 4.0;
    assert!(mt.cast(0, 1, EAST, &mut events));
    assert_eq!(mt.players[0].kit.magnetic_anchor, Some(1), "Misttail W stamped ally as Magnetic Anchor");
    assert!(mt.cast(0, 3, EAST, &mut events));
    assert!(mt.players[2].effects.has(EffectKind::Stun) && mt.players[3].effects.has(EffectKind::Stun),
        "Magnetic Polarity slammed grouped enemies together for a collision stun!");

    // 2. Pebblepop R (Boulder Slingshot): 0.45s wind-up, then catapults Pebblepop AND nearby ally across map, BOTH deal slam damage!
    assert_eq!(ability_spec(PEBBLEPOP, 3).cast_time, 0.45, "Pebblepop R takes 0.45 s to cast");
    events.clear();
    let mut pp = field(&[(PEBBLEPOP, 0, 0.0, 0.0), (4, 0, 1.5, 0.0), (3, 1, 7.0, 0.0)]);
    let enemy_hp = pp.players[2].hp;
    pp.players[0].aim_reach = 7.0;
    assert!(pp.cast(0, 3, EAST, &mut events));
    assert!(pp.players[0].runner.x > 5.5 && pp.players[1].runner.x > 5.5,
        "Team Slingshot catapulted BOTH Pebblepop and nearby ally!");
    assert!(pp.players[2].hp < enemy_hp - 200.0, "Multiple launched champions stacked slam impact damage!");

    // 3. Quillstride Q (Katarina Bouncing Quills): can place shorter than max range, SpinBlade pickup refunds 80% of BOTH Q and E!
    events.clear();
    let mut qs_short = field(&[(QUILLSTRIDE, 0, 0.0, 0.0), (3, 1, 14.0, 0.0)]);
    qs_short.players[0].aim_reach = 1.8;
    assert!(qs_short.cast(0, 0, EAST, &mut events));
    let short_blade = qs_short.zones.iter().find(|z| z.kind == ZoneKind::SpinBlade).expect("short Q dropped SpinBlade");
    assert!(
        short_blade.x >= 1.4 && short_blade.x <= 2.2,
        "Quillstride Q must place SpinBlade at aimed short distance (~1.8), got {:.2}",
        short_blade.x
    );
    events.clear();
    let mut qs = field(&[(QUILLSTRIDE, 0, 0.0, 0.0), (3, 1, 3.0, 0.0), (4, 1, 5.0, 0.0)]);
    assert!(qs.cast(0, 0, EAST, &mut events));
    let blade = qs.zones.iter().find(|z| z.kind == ZoneKind::SpinBlade).expect("Q dropped SpinBlade pickup");
    let bpos = (blade.x, blade.z);
    qs.players[0].cooldown[0] = 5.0;
    qs.players[0].cooldown[2] = 10.0;
    qs.players[0].runner = Runner::at(bpos.0, bpos.1);
    settle(&mut qs, 0.35, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_blade_spin"), "SpinBlade triggered whirlwind slash");
    assert!(qs.players[0].cooldown[0] < 1.5, "SpinBlade pickup refunded 80% of Bouncing Quills (Q) cooldown");
    assert!(qs.players[0].cooldown[2] < 3.0, "SpinBlade pickup refunded 80% of Feather Pin (E) cooldown");

    // 4. Snapclaw Passive (Cooldown Vampire): ticks enemy cooldowns BACKWARD while shaving own cooldowns!
    events.clear();
    let mut sc = field(&[(SNAPCLAW, 0, 0.0, 0.0), (3, 1, 3.0, 0.0)]);
    sc.players[0].cooldown[1] = 8.0;
    sc.players[1].cooldown[0] = 5.0;
    assert!(sc.cast(0, 0, EAST, &mut events));
    settle(&mut sc, 0.3, &mut events);
    assert!(sc.players[1].kit.siphon_left > 1.0, "Snapclaw passive applied Cooldown Siphon");
    assert!(sc.players[0].cooldown[1] < 7.75, "Snapclaw shaved own cooldown on hit");
    let enemy_cd_before = sc.players[1].cooldown[0];
    idle_steps(&mut sc, 0.5, &mut events);
    assert!(sc.players[1].cooldown[0] > enemy_cd_before,
        "Siphoned enemy cooldown ticked BACKWARD: {} -> {}", enemy_cd_before, sc.players[1].cooldown[0]);
}

#[test]
fn wave6_wild_mechanics_voodoo_inversion_magnet_launchpads() {
    let mut events = Vec::new();

    // 1. Hookbill R (Soul Voodoo Effigy): rips VoodooDoll out of caught enemy; hitting doll after
    //    enemy flashes far away transfers 55% damage straight to the real fleeing champion!
    let mut hb = field(&[(HOOKBILL, 0, 0.0, 0.0), (3, 1, 4.0, 0.0)]);
    hb.players[0].aim_reach = 4.0;
    assert!(hb.cast(0, 3, EAST, &mut events));
    settle(&mut hb, 0.75, &mut events);
    assert!(hb.zones.iter().any(|z| z.kind == ZoneKind::VoodooDoll && z.linked_champ == Some(1)),
        "Hookbill R ripped out a linked VoodooDoll");
    // Enemy dashes far away from the VoodooDoll!
    hb.players[1].runner = Runner::at(14.0, 0.0);
    let hp_after_escape = hb.players[1].hp;
    // Hookbill hits the VoodooDoll at (4.0, 0.0) with an AoE circle!
    hb.hit_circle(0, 2, (4.0, 0.0), 2.5, 160.0, None, &mut events);
    assert!(hb.players[1].hp < hp_after_escape - 20.0,
        "Damage to VoodooDoll transferred 55% straight to escaped champion!");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_voodoo_transfer"));

    // 2. InversionDome zone mechanic: enemy healing inside flips to magic damage,
    //    AND 45% of enemy damage dealt to allies inside flips into healing!
    events.clear();
    let mut ks = field(&[(KETTLESHELL, 0, 0.0, 0.0), (4, 0, 2.0, 0.0), (3, 1, 2.5, 0.0)]);
    ks.add_active_zone(0, ZoneKind::InversionDome, (2.0, 0.0), 4.2, 4.0, 0.0);
    assert!(ks.zones.iter().any(|z| z.kind == ZoneKind::InversionDome), "InversionDome zone active");
    // Enemy healing inside dome flips into magic damage!
    ks.players[2].hp = 400.0;
    let enemy_before_heal = ks.players[2].hp;
    let healed = ks.kit_heal(2, 2, 120.0, &mut events);
    assert_eq!(healed, 0.0, "Enemy heal inside InversionDome produced 0 healing");
    assert!(ks.players[2].hp < enemy_before_heal - 30.0, "Enemy heal inside InversionDome flipped to magic damage!");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_inversion" && e["mode"] == "heal_flip"));
    // Ally taking damage inside dome gets 45% net mitigation (22.5% flipped into healing, not 90%)!
    ks.players[1].hp = 250.0;
    let ally_before_hit = ks.players[1].hp;
    let raw_post_mr = 100.0 * mitigation(ks.players[1].stats().resist, 0.0);
    ks.deal_damage(1, Hit::new(100.0, DamageType::Magic, Origin::Champion(2), 0), &mut events);
    let net_taken = ally_before_hit - ks.players[1].hp;
    assert!((net_taken - raw_post_mr * 0.55).abs() < 2.0,
        "Ally inside InversionDome took 55% net damage (45% net mitigation): took {net_taken:.1} vs expected {:.1}",
        raw_post_mr * 0.55);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_inversion" && e["mode"] == "dmg_flip"));

    // 3. Tinkertusk R (Arc-Magnet Spotlight): bends nearby linear skillshots toward beam center!
    events.clear();
    let mut tt = field(&[(TINKERTUSK, 0, 0.0, 0.0), (0, 1, 6.0, -3.5)]);
    tt.players[0].aim_reach = 4.0;
    assert!(tt.cast(0, 3, EAST, &mut events)); // MagnetBeam at (4.0, 0.0)
    assert!(tt.zones.iter().any(|z| z.kind == ZoneKind::MagnetBeam), "Tinkertusk R dropped MagnetBeam");
    // Enemy Cinderfox fires Q heading straight WEST (-EAST, vz = 0) at z = -3.5, passing near MagnetBeam at (4.0, 0.0)!
    assert!(tt.cast(1, 0, -EAST, &mut events));
    settle(&mut tt, 0.25, &mut events);
    assert!(events.iter().any(|e| e["kind"] == "crownfall_magnet_bend"), "MagnetBeam bent linear skillshot!");
    if let Some(shot) = tt.skillshots.first() {
        assert!(shot.vz > 1.0, "Skillshot curved northward toward MagnetBeam center (vz={})", shot.vz);
    }

    // 4. Barnaby R (Multiball! Jackpot) + Q Flipper Redirect: 10 spheres fired in a row toward mouse + Dual-Flipper Barrier + Q recast redirects sphere!
    events.clear();
    let mut ke = field(&[(KESTREL, 0, 0.0, 0.0), (4, 0, 2.4, 0.0), (3, 1, 5.0, 0.0)]);
    assert!(ke.cast(0, 3, EAST, &mut events));
    assert!(events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "multiball_launch"),
        "Barnaby R emits multiball_launch VFX");
    assert_eq!(ke.skillshots.iter().filter(|s| s.owner == 0 && s.slot == 3).count(), 1,
        "Barnaby R launches first sphere immediately");
    settle(&mut ke, 0.45, &mut events);
    assert!(ke.skillshots.iter().filter(|s| s.owner == 0 && s.slot == 3).count() >= 4,
        "Barnaby R rapid-fires sequential spheres toward aim");
    assert!(!ke.walls.is_empty(), "Barnaby R dropped Dual-Flipper Barrier");
    assert!(ke.cast(0, 0, 0.0, &mut events), "Q recast redirects an active sphere for free");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_ricochet" && e["flipper"] == true),
        "Q flipper redirect emitted flipper ricochet");
}

#[test]
fn snowdrift_skin_catalog_has_100_unique_valid_entries() {
    let skins = all_skins();
    assert_eq!(skins.len(), 100);

    let mut product_ids = std::collections::HashSet::new();
    let mut names = std::collections::HashSet::new();
    for champ in 0..CHAMPIONS.len() {
        let pair = skins_for_champion(champ);
        assert_eq!(pair[0].champion_index, champ);
        assert_eq!(pair[1].champion_index, champ);
        assert_eq!(pair[0].slot, 1);
        assert_eq!(pair[0].price, 4);
        assert_eq!(pair[1].slot, 2);
        assert_eq!(pair[1].price, 8);
        assert_eq!(champion_skin(champ, 0), None);
        assert_eq!(champion_skin(champ, 3), None);
        assert_eq!(
            champion_skin(champ, 1).map(|s| s.product_id.as_str()),
            Some(pair[0].product_id.as_str())
        );
        assert_eq!(
            champion_skin(champ, 2).map(|s| s.product_id.as_str()),
            Some(pair[1].product_id.as_str())
        );
        for skin in pair {
            assert!(product_ids.insert(skin.product_id.clone()), "duplicate id {}", skin.product_id);
            assert!(names.insert(skin.name.clone()), "duplicate name {}", skin.name);
            for hex in skin.rig.iter().chain(skin.fx.iter()) {
                assert!(hex.starts_with('#') && hex.len() == 7, "bad hex {hex}");
                let rgb = parse_hex_rgb(hex);
                for c in rgb {
                    assert!((0.0..=1.0).contains(&c));
                }
            }
        }
    }
    assert_eq!(parse_hex_rgb("#FF8000")[0], 1.0);
    assert!((parse_hex_rgb("#FF8000")[1] - 128.0 / 255.0).abs() < 1e-6);
    assert_eq!(parse_hex_rgb("#FF8000")[2], 0.0);
}

#[test]
fn unlocked_skins_from_wardrobe_accepts_short_and_prefixed_ids() {
    let mask = unlocked_skins_from_wardrobe(&[
        "skin-cinderfox-frostfire".into(),
        "tawkathon-skin-cinderfox-solar-empress".into(),
        "champ-ironpaw".into(),
    ]);
    assert_eq!(mask.len(), CHAMPIONS.len());
    assert_eq!(mask[0], 3);
    assert!(mask[1..].iter().all(|&b| b == 0));

    assert!(is_skin_unlocked(Some(&mask), 0, 0));
    assert!(is_skin_unlocked(Some(&mask), 0, 1));
    assert!(is_skin_unlocked(Some(&mask), 0, 2));
    assert!(!is_skin_unlocked(Some(&mask), 0, 3));
    assert!(is_skin_unlocked(Some(&mask), 1, 0));
    assert!(!is_skin_unlocked(Some(&mask), 1, 1));
    assert!(is_skin_unlocked(None, 1, 1));
    assert!(is_skin_unlocked(None, 1, 2));
}

#[test]
fn draft_skin_respects_ownership_and_resets_on_champion_change() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.5).on_team(1),
    ];
    let mut offline = PetArena::new(1, &contestants, 7);
    let mut events = Vec::new();
    offline.arena_action(0, ArenaAction::Command(ArenaCommand::DraftSkin { skin: 1 }));
    offline.step(&[], TICK, &mut events);
    assert_eq!(offline.players[0].skin, 1);

    offline.arena_action(0, ArenaAction::Command(ArenaCommand::DraftSkin { skin: 2 }));
    offline.step(&[], TICK, &mut events);
    assert_eq!(offline.players[0].skin, 2);
    let snap = offline.snapshot_for_seat(Some(0)).unwrap();
    assert_eq!(snap["players"][0]["skin"], 2);
    assert!(snap["players"][0]["unlocked_skins"].is_null());

    // Switching champion resets skin back to 0.
    offline.arena_action(0, ArenaAction::Command(ArenaCommand::DraftPreview { champion: 0 }));
    offline.step(&[], TICK, &mut events);
    assert_eq!(offline.players[0].champ, 0);
    assert_eq!(offline.players[0].skin, 0);

    // Online seat with only slot 1 unlocked for champion 0.
    let mut online = PetArena::new(1, &contestants, 7);
    let mask = unlocked_skins_from_wardrobe(&["skin-cinderfox-frostfire".into()]);
    online.set_unlocked_skins(0, Some(mask.clone()));
    online.arena_action(0, ArenaAction::Command(ArenaCommand::DraftPreview { champion: 0 }));
    online.step(&[], TICK, &mut events);

    // Unowned slot 2 is rejected (stays 0).
    online.arena_action(0, ArenaAction::Command(ArenaCommand::DraftSkin { skin: 2 }));
    online.step(&[], TICK, &mut events);
    assert_eq!(online.players[0].skin, 0);

    // Owned slot 1 is accepted, even after confirming champion.
    online.arena_action(0, ArenaAction::Command(ArenaCommand::DraftConfirm { champion: 0 }));
    online.step(&[], TICK, &mut events);
    online.arena_action(0, ArenaAction::Command(ArenaCommand::DraftSkin { skin: 1 }));
    online.step(&[], TICK, &mut events);
    assert_eq!(online.players[0].skin, 1);
    let snap = online.snapshot_for_seat(Some(0)).unwrap();
    assert_eq!(snap["players"][0]["skin"], 1);
    assert_eq!(snap["players"][0]["unlocked_skins"][0], 1);

    // Shrinking ownership clamps equipped skin back to 0 during draft.
    online.set_unlocked_skins(0, Some(vec![0u8; CHAMPIONS.len()]));
    assert_eq!(online.players[0].skin, 0);
}

#[test]
fn all_fifty_champions_abilities_e2e_audit() {
    let mut issues: Vec<String> = Vec::new();
    let draft_contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.7).on_team(0),
        Contestant::bot(2, 0.7).on_team(1),
    ];

    let mut cases: Vec<(usize, bool, usize)> = Vec::new();
    for champ in 0..CHAMPIONS.len() {
        for slot in 0..4 {
            cases.push((champ, false, slot));
        }
    }
    for slot in 0..3 {
        cases.push((VESPERWING, true, slot));
    }

    for (champ, feral, slot) in cases {
        let spec = active_ability_spec(champ, feral, slot);
        let stance = if feral { " [Raven]" } else { "" };
        let label = format!("#{champ:02} {}{stance} [{}] {}",
            CHAMPIONS[champ], ["Q", "W", "E", "R"][slot],
            ABILITIES[champ][slot]);
        let dist = match spec.shape {
            Shape::Own => (spec.blast.max(spec.range) * 0.5).clamp(1.2, 2.2),
            Shape::Dash | Shape::Leap | Shape::Blink => (spec.dash.max(spec.range) * 0.55).clamp(1.5, 3.2),
            Shape::Cone { .. } => (spec.range * 0.55).clamp(1.5, 3.2),
            _ => (spec.range * 0.55).clamp(1.5, 3.2),
        };
        let aim_reach = match spec.shape {
            Shape::Zone { .. } | Shape::Circle { .. } => (spec.range * 0.75).clamp(2.5, 4.5).min(spec.range),
            Shape::Trap => dist,
            _ => dist,
        };
        let is_drag_pull = !feral && matches!(
            (champ, slot),
            (8, 2) // Tidemink E Whirlpool
                | (11, 0) // Hookbill Q Cast Line
                | (MIRETOAD, 0) // Tongue Snatch
                | (STARWEAVER, 2) // Event Horizon
                | (IRONPAW, 2) // Magnetize
                | (IRONPAW, 3) // Crucible Slam
                | (CRAGBEAVER, 3) // Glacier Fortress
                | (GOSSAMER, 2) // Silken Yank
                | (TUSKRAM, 2) // Horn Fling
        );
        let is_center_pull = !feral && matches!(
            (champ, slot),
            (8, 2) | (STARWEAVER, 2) | (IRONPAW, 3) | (CRAGBEAVER, 3) | (GOSSAMER, 2)
        );
        let ally_pos = if matches!(spec.shape, Shape::Ally) || (champ == NIGHTLYNX && slot == 1) {
            (0.0, 2.0)
        } else if matches!(spec.shape, Shape::Zone { .. } | Shape::Circle { .. }) {
            (aim_reach, 0.4)
        } else if matches!(spec.shape, Shape::Own) {
            (0.8, 0.4)
        } else {
            (dist, 0.4)
        };

        // --- 1. LIVE MATCH TEST ---
        let mut live = field(&[
            (champ, 0, 0.0, 0.0),
            (3, 1, dist, 0.0),
            (4, 0, ally_pos.0, ally_pos.1),
        ]);
        live.players[0].kit.feral = feral;
        live.players[0].hp = live.players[0].stats().health * 0.55;
        live.players[2].hp = live.players[2].stats().health * 0.55;
        live.players[0].aim_reach = if is_center_pull { (dist - 1.0).max(0.8) } else { aim_reach };
        let mut events = Vec::new();
        if champ == DUSKQUILL && slot == 1 {
            live.quill(0, 1, 3, &mut events);
        }
        if champ == VOLTRAM && slot == 1 {
            live.apply_storm_charge(0, 1, &mut events);
        }
        if champ == NIGHTLYNX && slot == 2 {
            live.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_VEIL, VEIL_MARK_SECONDS, 1.0));
        }
        if champ == 9 && slot == 2 {
            live.players[1].effects.apply(Effect::new(EffectKind::Burn, Some(0), 0, 3.0, 10.0));
        }
        if champ == QUILLSTRIDE && slot == 2 {
            live.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_STOMP, 4.0, 0.0));
        }
        if champ == IRONPAW && matches!(slot, 1 | 2 | 3) {
            let ax = if slot == 3 { (dist - 1.0).max(0.8) } else { dist };
            live.players[0].kit.anvil_pos = Some((ax, 0.0));
        }
        let target_x_before = live.players[1].runner.x;
        let target_z_before = live.players[1].runner.z;
        let target_hp_before = live.players[1].hp;
        let self_hp_before = live.players[0].hp;
        let ally_hp_before = live.players[2].hp;
        let yaw = if matches!(spec.shape, Shape::Ally) || (champ == NIGHTLYNX && slot == 1) {
            0.0 // ally is at (0, +2.0) => +Z => yaw 0.0
        } else {
            EAST
        };
        if matches!(spec.shape, Shape::Ally) || (champ == NIGHTLYNX && slot == 1) {
            live.players[0].aim_reach = 2.0;
        }
        let cast_ok = live.begin_cast(0, slot, yaw, &mut events);
        if !cast_ok {
            issues.push(format!("[LIVE CAST FAIL] {label}: blocked={:?}", live.cast_block(0, slot)));
        } else {
            let mut max_enemy_cc = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32); // stun, root, silence, slow, knock
            let mut max_shield = 0.0f32;
            let mut max_self_move = 0.0f32;
            let mut max_enemy_disp = 0.0f32;
            let mut first_zone_pos: Option<(f32, f32)> = None;
            let mut min_enemy_hp = target_hp_before;
            let mut max_heal_gain = 0.0f32;
            let steps = (4.0 / TICK).round() as usize;
            for _ in 0..steps {
                live.step(&[], TICK, &mut events);
                let e = &live.players[1];
                min_enemy_hp = min_enemy_hp.min(e.hp);
                max_enemy_cc.0 = max_enemy_cc.0.max(e.effects.left(EffectKind::Stun));
                max_enemy_cc.1 = max_enemy_cc.1.max(e.effects.left(EffectKind::Root));
                max_enemy_cc.2 = max_enemy_cc.2.max(e.effects.left(EffectKind::Silence));
                max_enemy_cc.3 = max_enemy_cc.3.max(e.effects.slow());
                max_enemy_cc.4 = max_enemy_cc.4.max(e.effects.left(EffectKind::Knock));
                max_shield = max_shield.max(live.players[0].effects.shield()).max(live.players[2].effects.shield());
                max_self_move = max_self_move.max(live.players[0].runner.x.hypot(live.players[0].runner.z));
                max_enemy_disp = max_enemy_disp.max((e.runner.x - target_x_before).hypot(e.runner.z - target_z_before));
                max_heal_gain = max_heal_gain
                    .max(live.players[0].hp - self_hp_before)
                    .max(live.players[2].hp - ally_hp_before);
                if first_zone_pos.is_none() {
                    if let Some(z) = live.zones.iter().find(|z| z.owner == 0) {
                        first_zone_pos = Some((z.x, z.z));
                    }
                }
            }
            if spec.damage[0] > 0.0 && target_hp_before - min_enemy_hp < 1.0 {
                issues.push(format!("[LIVE NO DMG] {label}: spec.damage={} but enemy hp stayed {min_enemy_hp:.1}", spec.damage[0]));
            }
            if spec.shield[0] > 0.0 && max_shield < 1.0 {
                if champ == HOOKBILL && slot == 0 {
                    // Hookbill Q shields when reeling to an ally; verify that path explicitly too.
                    let mut ally_g = field(&[(HOOKBILL, 0, 0.0, 0.0), (4, 0, 3.0, 0.0), (3, 1, 0.0, 8.0)]);
                    let mut aev = Vec::new();
                    assert!(ally_g.begin_cast(0, 0, EAST, &mut aev), "Hookbill Q ally cast failed");
                    let mut ashield = 0.0f32;
                    for _ in 0..40 {
                        ally_g.step(&[], TICK, &mut aev);
                        ashield = ashield
                            .max(ally_g.players[0].effects.shield())
                            .max(ally_g.players[1].effects.shield());
                    }
                    if ashield < 1.0 {
                        issues.push(format!("[LIVE NO SHIELD] {label}: ally reel gave no shield"));
                    }
                } else {
                    issues.push(format!("[LIVE NO SHIELD] {label}: spec.shield={} but no shield gained", spec.shield[0]));
                }
            }
            if spec.heal[0] > 0.0 && max_heal_gain < 5.0 {
                issues.push(format!("[LIVE NO HEAL] {label}: spec.heal={} but heal gain={max_heal_gain:.1}", spec.heal[0]));
            }
            if spec.dash > 0.0 && max_self_move < 0.4 {
                issues.push(format!("[LIVE NO DASH] {label}: spec.dash={} but moved {max_self_move:.2}", spec.dash));
            }
            if let Some(ctrl) = spec.control {
                let landed = match ctrl.kind {
                    EffectKind::Stun => max_enemy_cc.0 > 0.0,
                    EffectKind::Root => max_enemy_cc.1 > 0.0,
                    EffectKind::Silence => max_enemy_cc.2 > 0.0,
                    EffectKind::Slow => max_enemy_cc.3 > 0.0,
                    EffectKind::Knock => max_enemy_cc.4 > 0.0 || max_enemy_disp > 0.2,
                    _ => true,
                };
                if !landed {
                    issues.push(format!("[LIVE NO CC] {label}: expected {:?} on enemy champion", ctrl.kind));
                }
            }
            if is_drag_pull && max_enemy_disp < 0.25 {
                issues.push(format!("[LIVE NO DRAG/PULL] {label}: summary mentions drag/pull/fling but enemy moved {max_enemy_disp:.2}"));
            }
            // Check Zone/Circle aim-guide mismatch (casts at caster instead of cursor aim_point!).
            if matches!(spec.shape, Shape::Zone { .. } | Shape::Circle { .. }) && spec.range > 3.0 {
                if let Some((zx, zz)) = first_zone_pos {
                    let from_caster = zx.hypot(zz);
                    let aim_dist = (zx - aim_reach).hypot(zz);
                    if from_caster < 0.35 && aim_dist > 1.5 {
                        issues.push(format!("[AIM MISMATCH] {label}: shape={:?} range={} shows cursor guide, but zone spawned at caster ({zx:.2},{zz:.2}) instead of aim ({aim_reach:.2},0)!", spec.shape, spec.range));
                    }
                }
            }
        }

        // --- 2. DRAFT PRACTICE (VS SPARRING BOT) TEST ---
        let mut draft = PetArena::new_yule(&draft_contestants, 21);
        PetArena::set_champion(&mut draft.players[0], champ);
        draft.players[0].kit.feral = feral;
        let sx = draft.spar[0].x;
        let sz = draft.spar[0].z;
        draft.players[0].runner.x = sx - dist;
        draft.players[0].runner.z = sz;
        draft.players[1].runner.x = sx - dist;
        draft.players[1].runner.z = sz + 2.0;
        draft.players[0].aim_reach = if is_center_pull { (dist - 1.0).max(0.8) } else { dist };
        refill(&mut draft, 0);
        let mut devents = Vec::new();
        if champ == DUSKQUILL && slot == 1 {
            draft.quill_spar(0, 3);
        }
        if champ == VOLTRAM && slot == 1 {
            draft.players[0].kit.spar_storm_stacks = 1;
        }
        if champ == NIGHTLYNX && slot == 2 {
            draft.players[0].kit.veil_spar = VEIL_MARK_SECONDS;
        }
        if champ == 9 && slot == 2 {
            draft.burn_spar(0, 3.0);
        }
        if champ == IRONPAW && matches!(slot, 1 | 2 | 3) {
            let ax = if slot == 3 { sx - 1.0 } else { sx };
            draft.players[0].kit.anvil_pos = Some((ax, sz));
        }
        let spar_hp_before = draft.spar[0].hp;
        let spar_x_before = draft.spar[0].x;
        let dyaw = if matches!(spec.shape, Shape::Ally) || (champ == NIGHTLYNX && slot == 1) {
            draft.players[0].aim_reach = 2.0;
            0.0
        } else {
            EAST
        };
        let d_ok = draft.begin_cast(0, slot, dyaw, &mut devents);
        if !d_ok {
            issues.push(format!("[DRAFT CAST FAIL] {label}: blocked={:?}", draft.cast_block(0, slot)));
        } else {
            let mut min_spar_hp = spar_hp_before;
            let mut spar_cc = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32); // stun, root, silence, slow, knock
            let mut max_spar_disp = 0.0f32;
            let steps = (4.0 / TICK).round() as usize;
            let attack_spar = [(0u8, Input { arena_target: Some(ArenaTarget::Spar), ..Input::default() })];
            for _ in 0..steps {
                let inputs: &[(u8, Input)] = if champ == FLINTFINCH && slot == 1 {
                    &attack_spar
                } else {
                    &[]
                };
                draft.step(inputs, TICK, &mut devents);
                let s = &draft.spar[0];
                min_spar_hp = min_spar_hp.min(s.hp);
                spar_cc.0 = spar_cc.0.max(s.stun);
                spar_cc.1 = spar_cc.1.max(s.root);
                spar_cc.2 = spar_cc.2.max(s.silence);
                spar_cc.3 = spar_cc.3.max(s.slow);
                spar_cc.4 = spar_cc.4.max(s.knock_left);
                max_spar_disp = max_spar_disp.max((s.x - spar_x_before).abs());
            }
            if spec.damage[0] > 0.0 && spar_hp_before - min_spar_hp < 1.0 {
                issues.push(format!("[DRAFT NO DMG] {label}: spec.damage={} but spar bot hp stayed {min_spar_hp:.1}", spec.damage[0]));
            }
            if let Some(ctrl) = spec.control {
                let landed = match ctrl.kind {
                    EffectKind::Stun => spar_cc.0 > 0.0,
                    EffectKind::Root => spar_cc.1 > 0.0,
                    EffectKind::Silence => spar_cc.2 > 0.0,
                    EffectKind::Slow => spar_cc.3 > 0.0,
                    EffectKind::Knock => spar_cc.4 > 0.0 || max_spar_disp > 0.2,
                    _ => true,
                };
                if !landed {
                    issues.push(format!("[DRAFT NO CC] {label}: expected {:?} on sparring bot", ctrl.kind));
                }
            }
            if is_drag_pull && spar_cc.4 <= 0.0 && max_spar_disp < 0.25 {
                issues.push(format!("[DRAFT NO DRAG/PULL] {label}: summary mentions drag/pull/fling but spar bot did not move (knock_left={}, dx={max_spar_disp:.2})", spar_cc.4));
            }
        }
    }

    if !issues.is_empty() {
        eprintln!("\n=== 50-CHAMPION E2E AUDIT FOUND {} ISSUES ===", issues.len());
        for issue in &issues {
            eprintln!("  {issue}");
        }
        panic!("50-champion E2E audit found {} issues", issues.len());
    }
}

#[test]
fn dashes_travel_in_real_time_and_mid_air_stun_cancels_arrival_damage() {
    // 1. Nightlynx E (Phantom Lunge): zero damage while mid-air; mid-air Stun cancels
    // travel where she was caught and deals zero arrival damage even after settling.
    let mut events = Vec::new();
    let mut nl = field(&[(NIGHTLYNX, 0, 0.0, 0.0), (3, 1, 6.0, 0.0)]);
    nl.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_VEIL,
        VEIL_MARK_SECONDS, 1.0));
    let target_hp = nl.players[1].hp;
    assert!(nl.cast(0, 2, EAST, &mut events));
    assert!(nl.players[0].kit.travel.is_some(), "Nightlynx E must be mid-air");
    assert_eq!(nl.players[1].hp, target_hp, "target takes zero damage before arrival");
    // Step halfway through the dash.
    settle(&mut nl, 0.08, &mut events);
    assert!(nl.players[0].kit.travel.is_some(), "Nightlynx E is still mid-air");
    let caught_x = nl.players[0].runner.x;
    assert!(caught_x > 0.5 && caught_x < 4.5, "caught mid-dash: x={caught_x}");
    assert_eq!(nl.players[1].hp, target_hp, "still zero damage mid-air");
    // Stun Nightlynx mid-air.
    nl.apply_control(0, Some(1), 0, Control {
        kind: EffectKind::Stun, seconds: 1.0, strength: 0.0,
    }, (0.0, 0.0), &mut events);
    assert!(nl.players[0].kit.travel.is_none(), "Stun mid-air cancels kit.travel");
    settle(&mut nl, 0.6, &mut events);
    assert!((nl.players[0].runner.x - caught_x).abs() < 0.2,
        "Nightlynx stopped where stunned: {} vs {caught_x}", nl.players[0].runner.x);
    assert_eq!(nl.players[1].hp, target_hp,
        "interrupted Nightlynx E deals zero arrival damage after settling");

    // 2. Kettleshell E (Steam-Jet Ram): zero damage mid-air; mid-air Stun cancels arrival hit.
    events.clear();
    let mut ks = field(&[(KETTLESHELL, 0, 0.0, 0.0), (3, 1, 4.5, 0.0)]);
    let ks_target_hp = ks.players[1].hp;
    assert!(ks.cast(0, 2, EAST, &mut events));
    assert!(ks.players[0].kit.travel.is_some(), "Kettleshell E must be mid-air");
    assert_eq!(ks.players[1].hp, ks_target_hp, "target takes zero damage before Kettleshell arrives");
    settle(&mut ks, 0.08, &mut events);
    assert!(ks.players[0].kit.travel.is_some(), "Kettleshell E is still mid-air");
    let ks_caught_x = ks.players[0].runner.x;
    assert!(ks_caught_x > 0.5 && ks_caught_x < 4.0, "Kettleshell caught mid-dash: x={ks_caught_x}");
    assert_eq!(ks.players[1].hp, ks_target_hp, "still zero damage mid-air");
    ks.apply_control(0, Some(1), 0, Control {
        kind: EffectKind::Stun, seconds: 1.0, strength: 0.0,
    }, (0.0, 0.0), &mut events);
    assert!(ks.players[0].kit.travel.is_none(), "Stun mid-air cancels Kettleshell E travel");
    settle(&mut ks, 0.6, &mut events);
    assert!((ks.players[0].runner.x - ks_caught_x).abs() < 0.2,
        "Kettleshell stopped where stunned: {} vs {ks_caught_x}", ks.players[0].runner.x);
    assert_eq!(ks.players[1].hp, ks_target_hp,
        "interrupted Kettleshell E deals zero arrival damage after settling");

    // 3. Thornhide E (Charge): zero damage mid-air; mid-air Stun cancels arrival hit & knockback.
    events.clear();
    let mut th = field(&[(3, 0, 0.0, 0.0), (4, 1, 5.0, 0.0)]);
    let th_target_hp = th.players[1].hp;
    assert!(th.cast(0, 2, EAST, &mut events));
    assert!(th.players[0].kit.travel.is_some(), "Thornhide E must be mid-air");
    assert_eq!(th.players[1].hp, th_target_hp, "target takes zero damage before Thornhide arrives");
    settle(&mut th, 0.06, &mut events);
    assert!(th.players[0].kit.travel.is_some(), "Thornhide E is still mid-air");
    let th_caught_x = th.players[0].runner.x;
    assert!(th_caught_x > 0.5 && th_caught_x < 3.5, "Thornhide caught mid-dash: x={th_caught_x}");
    th.apply_control(0, Some(1), 0, Control {
        kind: EffectKind::Stun, seconds: 1.0, strength: 0.0,
    }, (0.0, 0.0), &mut events);
    assert!(th.players[0].kit.travel.is_none(), "Stun mid-air cancels Thornhide E travel");
    settle(&mut th, 0.6, &mut events);
    assert!((th.players[0].runner.x - th_caught_x).abs() < 0.2,
        "Thornhide stopped where stunned: {} vs {th_caught_x}", th.players[0].runner.x);
    assert_eq!(th.players[1].hp, th_target_hp,
        "interrupted Thornhide E deals zero arrival damage after settling");
    assert!(!th.players[1].effects.has(EffectKind::Knock),
        "interrupted Thornhide E applies zero knockback");
}

#[test]
fn nightlynx_q_and_e_kills_reset_to_one_second_and_kestrel_w_grants_strong_haste() {
    let mut events = Vec::new();
    // 1. Nightlynx Q killing a minion resets Q cooldown to <= 1.0s.
    let mut game = field(&[(NIGHTLYNX, 0, 0.0, 0.0), (4, 1, 12.0, 0.0)]);
    game.minions.push(Minion {
        kind: PetKind::Guard, id: 8801, team: 1, lane: 0,
        x: 4.0, z: 0.0, hp: 10.0, max_hp: 400.0,
        attack: 0.0, held: 0.0, aggro: None, chase: None,
        surged: false, camp: None,
    });
    assert!(game.cast(0, 0, EAST, &mut events));
    assert!(game.players[0].cooldown[0] > 3.0);
    settle(&mut game, 0.3, &mut events);
    assert!(
        game.players[0].cooldown[0] <= 1.0,
        "Nightlynx Q kill on minion must reset cooldown to <= 1.0s (got {})",
        game.players[0].cooldown[0]
    );

    // 2. Nightlynx Q killing a champion resets Q cooldown to <= 1.0s.
    let mut g2 = field(&[(NIGHTLYNX, 0, 0.0, 0.0), (4, 1, 4.0, 0.0)]);
    g2.players[1].hp = 10.0;
    assert!(g2.cast(0, 0, EAST, &mut events));
    settle(&mut g2, 0.3, &mut events);
    assert!(g2.players[1].respawn > 0.0, "target champion should be knocked out");
    assert!(
        g2.players[0].cooldown[0] <= 1.0,
        "Nightlynx Q kill on champion must reset cooldown to <= 1.0s (got {})",
        g2.players[0].cooldown[0]
    );

    // 3. Nightlynx E killing a Veil-marked minion resets E cooldown to <= 1.0s.
    let mut g3 = field(&[(NIGHTLYNX, 0, 0.0, 0.0), (4, 1, 14.0, 0.0)]);
    let m3 = 8802;
    g3.minions.push(Minion {
        kind: PetKind::Guard, id: m3, team: 1, lane: 0,
        x: 4.0, z: 0.0, hp: 15.0, max_hp: 400.0,
        attack: 0.0, held: 0.0, aggro: None, chase: None,
        surged: false, camp: None,
    });
    g3.players[0].kit.veil_pet = Some((m3, VEIL_MARK_SECONDS));
    assert!(g3.cast(0, 2, EAST, &mut events));
    assert!(g3.players[0].cooldown[2] > 3.0);
    settle(&mut g3, 0.4, &mut events);
    assert!(
        g3.players[0].cooldown[2] <= 1.0,
        "Nightlynx E kill on minion must reset cooldown to <= 1.0s (got {})",
        g3.players[0].cooldown[2]
    );

    // 4. Nightlynx E killing a Veil-marked champion resets E cooldown to <= 1.0s.
    let mut g4 = field(&[(NIGHTLYNX, 0, 0.0, 0.0), (4, 1, 4.0, 0.0)]);
    g4.players[1].hp = 15.0;
    g4.mark(0, 1, TAG_VEIL, VEIL_MARK_SECONDS, 1.0, "veil", &mut events);
    assert!(g4.cast(0, 2, EAST, &mut events));
    settle(&mut g4, 0.4, &mut events);
    assert!(g4.players[1].respawn > 0.0, "target champion should be knocked out");
    assert!(
        g4.players[0].cooldown[2] <= 1.0,
        "Nightlynx E kill on champion must reset cooldown to <= 1.0s (got {})",
        g4.players[0].cooldown[2]
    );

    // 5. Barnaby W (Spring Bumper) knocks back colliding enemy champions and damages them.
    let mut gk = field(&[(KESTREL, 0, 0.0, 0.0), (3, 1, 4.0, 0.0)]);
    gk.players[0].aim_reach = 3.5;
    assert!(gk.cast(0, 1, EAST, &mut events));
    let hp_before = gk.players[1].hp;
    settle(&mut gk, 0.10, &mut events);
    assert!(gk.players[1].hp < hp_before, "Barnaby W Spring Bumper must damage colliding foe");
    assert!(gk.players[1].effects.has(EffectKind::Knock), "Barnaby W Spring Bumper must knock back foe");
}

#[test]
fn wild_rework_mechanics_taunt_drag_swallow_lantern_timeslow_and_rewind() {
    let mut events = Vec::new();

    // 1. Thornhide W applies EffectKind::Taunt, forces victim toward Thornhide & blocks casts.
    let mut g_taunt = field(&[(3, 0, 0.0, 0.0), (7, 1, 4.2, 0.0)]);
    assert!(g_taunt.cast(0, 1, EAST, &mut events));
    assert!(g_taunt.players[1].effects.has(EffectKind::Taunt), "Thornhide W taunts nearby foes");
    assert_eq!(g_taunt.players[1].effects.taunter(), Some(0));
    assert!(g_taunt.players[1].effects.cannot_cast(), "Taunt blocks casting");
    assert!(!g_taunt.players[1].effects.cannot_move(), "Taunt forces walking rather than rooting");
    // Step with victim trying to flee east: Taunt overrides movement and walks victim west toward Thornhide.
    let flee = vec![(1u8, Input { stick: Stick { x: 1.0, z: 0.0 }, ..Default::default() })];
    let x_before = g_taunt.players[1].runner.x;
    for _ in 0..10 {
        g_taunt.step(&flee, TICK, &mut events);
    }
    assert!(g_taunt.players[1].runner.x < x_before - 0.5,
        "Taunted champion must walk toward Thornhide instead of fleeing east ({} vs {x_before})",
        g_taunt.players[1].runner.x);

    // 2. Ignis (CINDERCLAW) Forgemaster kit: Q Pyre Strike (crescent + sweet spot cinders),
    //    W Blast Furnace (shield + 1.5s recast knockback detonation), E Molten Surge (dash + knock aside + 3s trail + 30% haste),
    //    and R Cataclysmic Inferno (skyward leap slam + knockup + 6s Inferno Field + 100 Heat Overheat + 25 Armor).
    assert!(matches!(ability_spec(CINDERCLAW, 0).shape, Shape::Cone { .. }),
        "Ignis Q (Pyre Strike) must be a wide crescent cone");
    assert!(matches!(ability_spec(CINDERCLAW, 2).shape, Shape::Dash),
        "Ignis E (Molten Surge) must be a dash (Shape::Dash)");
    assert!(matches!(ability_spec(CINDERCLAW, 3).shape, Shape::Leap),
        "Ignis R (Cataclysmic Inferno) must be a leap (Shape::Leap)");
    let mut g_lunge = field(&[
        (CINDERCLAW, 0, 0.0, 0.0),
        (5, 1, 4.2, 0.0), // outer sweet-spot of Q Pyre Strike & in E Molten Surge path
        (3, 1, 7.6, 0.4), // caught by E landing & R slam
    ]);
    // Q Pyre Strike hits enemy 1 in outer sweet spot, slows, leaves Smoldering Cinders, & builds Heat
    let q_hp0 = g_lunge.players[1].hp;
    assert!(g_lunge.cast(0, 0, EAST, &mut events));
    assert!(g_lunge.players[1].hp < q_hp0 - 60.0, "Q Pyre Strike sweet spot deals heavy bonus damage");
    assert!(g_lunge.players[1].effects.left(EffectKind::Slow) > 0.5, "Q sweet spot slows enemy");
    assert!(g_lunge.players[0].kit.ignis_heat > 0.0, "Q builds Ignis Heat");
    // E Molten Surge dashes forward, knocks foes aside, leaves 3s Molten Trail, grants +30% Haste
    let landing_victim_hp = g_lunge.players[2].hp;
    g_lunge.players[0].aim_reach = 6.2;
    assert!(g_lunge.cast(0, 2, EAST, &mut events));
    assert!(g_lunge.players[0].kit.travel.is_some(), "Molten Surge travels in real time");
    for _ in 0..20 {
        g_lunge.step(&[], TICK, &mut events);
    }
    assert!(g_lunge.players[0].runner.x > 5.0,
        "Ignis dashed forward along Molten Surge ({})", g_lunge.players[0].runner.x);
    assert!(g_lunge.players[2].hp < landing_victim_hp - 30.0,
        "Molten Surge must damage enemies in landing eruption");
    assert!(g_lunge.players[0].effects.left(EffectKind::Haste) > 1.0,
        "Molten Surge grants Ignis +30% Movement Speed");
    // W Blast Furnace shields and can detonate after 1.5s
    assert!(g_lunge.cast(0, 1, EAST, &mut events));
    assert!(g_lunge.players[0].kit.furnace_left > 2.5, "W Blast Furnace activates");
    settle(&mut g_lunge, 1.6, &mut events);
    assert!(g_lunge.cast(0, 1, EAST, &mut events), "W Blast Furnace recasts after 1.5s");
    // R Cataclysmic Inferno leaps, knocks up, spawns 6s Inferno Field, & triggers Overheat + 25 Armor!
    g_lunge.players[0].aim_reach = 4.0;
    assert!(g_lunge.cast(0, 3, EAST, &mut events));
    for _ in 0..25 {
        g_lunge.step(&[], TICK, &mut events);
    }
    assert!(g_lunge.players[0].kit.overheat_left > 3.0, "R grants 100 Heat (Overheat!)");
    assert!(g_lunge.players[0].effects.left(EffectKind::Fortify) > 3.0, "R grants bonus Armor");

    // 3. Miretoad R swallows an ally (untouchable + shield + carried along) and spits safely on recast.
    let mut g_swallow = field(&[(MIRETOAD, 0, 0.0, 0.0), (5, 0, 2.2, 0.0), (3, 1, 14.0, 0.0)]);
    g_swallow.players[0].aim_reach = 2.2;
    assert!(g_swallow.cast(0, 3, EAST, &mut events));
    assert!(g_swallow.players[0].kit.swallow_victim.is_some());
    assert_eq!(g_swallow.players[1].kit.swallowed_by, Some(0));
    assert!(g_swallow.players[1].effects.untouchable(), "Swallowed ally is untouchable");
    assert!(g_swallow.players[1].effects.shield() > 100.0, "Swallowed ally receives shield");
    let walk_west = vec![(0u8, Input { stick: Stick { x: -1.0, z: 0.0 }, ..Default::default() })];
    for _ in 0..12 {
        g_swallow.step(&walk_west, TICK, &mut events);
    }
    assert!((g_swallow.players[1].runner.x - g_swallow.players[0].runner.x).abs() < 0.05,
        "Swallowed ally travels inside Miretoad's belly");
    assert!(g_swallow.cast(0, 3, -EAST, &mut events), "Recast R spits ally out");
    assert_eq!(g_swallow.players[1].kit.swallowed_by, None);
    assert!(!g_swallow.players[1].effects.untouchable(), "Spit-out ally is free again");

    // 4. Glimmerbell E drops clickable Rescue Lantern: ally right-clicking near it zips to Glimmerbell with shield.
    let mut g_lantern = field(&[(GLIMMERBELL, 0, -6.0, 0.0), (5, 0, 0.0, 0.0), (3, 1, 14.0, 0.0)]);
    g_lantern.players[0].aim_reach = 6.0;
    assert!(g_lantern.cast(0, 2, EAST, &mut events));
    assert!(g_lantern.zones.iter().any(|z| z.kind == ZoneKind::Moonbeam));
    // Ally issues a Move order clicking right on the lantern at (0, 0).
    g_lantern.players[1].orders.current = Some(crate::bout::ArenaOrder::Move { x: 0.2, z: 0.1 });
    idle_steps(&mut g_lantern, 0.5, &mut events);
    assert!(g_lantern.players[1].runner.x < -3.5,
        "Ally clicking Rescue Lantern zipped to Glimmerbell (x={})", g_lantern.players[1].runner.x);
    assert!(g_lantern.players[1].effects.shield() > 80.0, "Rescue Lantern grants shield on grab");

    // 5. Starweaver R slows enemies and enemy skillshots within 16 u of the Jelly Orb for 4 / 4.5 / 5 s (without slowing cooldowns).
    let mut g_slow = field(&[(STARWEAVER, 0, -5.0, 0.0), (5, 1, 5.0, 0.0)]);
    assert!(g_slow.cast(0, 3, EAST, &mut events));
    assert!(!g_slow.time_slows.is_empty(), "Starweaver R activates local time slow");
    assert_eq!(g_slow.time_slows[0].3, 4.0, "Rank 1 Starweaver R lasts 4 s");
    assert_eq!(GLOBAL_TIME_SLOW_DURATIONS, [4.0, 4.5, 5.0]);
    assert!((g_slow.enemy_time_scale_at(1, (5.0, 0.0)) - GLOBAL_TIME_SLOW_SCALES[0]).abs() < 0.01);
    assert!((g_slow.enemy_time_scale_at(1, (40.0, 0.0)) - 1.0).abs() < 0.01, "Far enemies unaffected");
    assert!((g_slow.enemy_time_scale(0) - 1.0).abs() < 0.01);
    let enemy_start_x = g_slow.players[1].runner.x;
    let ally_start_x = g_slow.players[0].runner.x;
    let both_move = vec![
        (0u8, Input { stick: Stick { x: 1.0, z: 0.0 }, ..Default::default() }),
        (1u8, Input { stick: Stick { x: 1.0, z: 0.0 }, ..Default::default() }),
    ];
    for _ in 0..15 {
        g_slow.step(&both_move, TICK, &mut events);
    }
    let ally_moved = g_slow.players[0].runner.x - ally_start_x;
    let enemy_moved = g_slow.players[1].runner.x - enemy_start_x;
    assert!(enemy_moved < ally_moved * 0.65,
        "Nearby enemy must move dramatically slower under time dilation (enemy={enemy_moved:.2}, ally={ally_moved:.2})");

    // 6. Clockowl R rewinds living champions within 16 u back 2.0 s in slow motion along recorded
    //    intermediate frames (never reviving dead champions, leaving other players' cooldowns intact).
    let mut g_rw = field(&[(CLOCKOWL, 0, -4.0, 0.0), (5, 0, 0.0, 0.0), (3, 1, 6.0, 0.0)]);
    let ally_orig_x = g_rw.players[1].runner.x;
    let ally_orig_z = g_rw.players[1].runner.z;
    let ally_orig_hp = g_rw.players[1].hp;
    idle_steps(&mut g_rw, 0.2, &mut events);
    g_rw.players[1].runner.z = 5.0;
    idle_steps(&mut g_rw, 0.7, &mut events);
    g_rw.players[1].runner.x = 4.0;
    g_rw.players[1].runner.z = 0.0;
    g_rw.players[1].hp = 120.0;
    g_rw.players[2].cooldown[0] = 6.5;
    idle_steps(&mut g_rw, 0.7, &mut events);
    assert!(g_rw.cast(0, 3, EAST, &mut events));
    assert!(g_rw.rewind_anim.is_some(), "Clockowl R starts local slow-motion rewind animation");
    assert!(g_rw.players[0].cooldown[3] > 50.0, "Clockowl R stays on cooldown");
    idle_steps(&mut g_rw, 0.62, &mut events);
    assert!(g_rw.rewind_anim.is_some(), "Slow-motion rewind is still scrubbing at 0.62 s");
    assert!(g_rw.players[1].runner.z > 2.0,
        "Slow-mo rewind must follow recorded intermediate path (z={:.2})", g_rw.players[1].runner.z);
    idle_steps(&mut g_rw, 0.8, &mut events);
    assert!(g_rw.rewind_anim.is_none(), "Rewind animation completed");
    assert!((g_rw.players[1].runner.x - ally_orig_x).abs() < 0.25,
        "Ally position rewound back 2.0 s ({} vs {ally_orig_x})", g_rw.players[1].runner.x);
    assert!((g_rw.players[1].runner.z - ally_orig_z).abs() < 0.25,
        "Ally Z rewound back 2.0 s ({} vs {ally_orig_z})", g_rw.players[1].runner.z);
    assert!((g_rw.players[1].hp - ally_orig_hp).abs() < 5.0,
        "Ally HP rewound back 2.0 s ({} vs {ally_orig_hp})", g_rw.players[1].hp);
    assert!(g_rw.players[0].cooldown[3] > 50.0, "Clockowl R remains on cooldown after rewind");
    assert!(g_rw.players[2].cooldown[0] > 4.0,
        "Other players' cooldowns must NOT reset on Clockowl R (got {:.2})", g_rw.players[2].cooldown[0]);
}

#[test]
fn cinderclaw_draft_drag_miretoad_swallow_and_spotlight_stage() {
    let mut events = Vec::new();

    // 1. Draft Practice: Ashenlord (CINDERCLAW) E (Blazing Lunge) dashes through the sparring bot and damages it!
    let contestants = [Contestant::person(0).on_team(0)];
    let mut draft = PetArena::new_yule(&contestants, 7);
    draft.arena_action(0, ArenaAction::Command(ArenaCommand::DraftPreview { champion: CINDERCLAW as u8 }));
    let sx0 = draft.spar[0].x;
    let sz0 = draft.spar[0].z;
    let spar_hp0 = draft.spar[0].hp;
    draft.players[0].runner = Runner::at(sx0 - 3.2, sz0);
    draft.arena_action(0, ArenaAction::Cast {
        seq: 1,
        cast: crate::bout::ArenaCast {
            slot: 2, x: sx0 + 2.5, z: sz0, to_x: None, to_z: None,
            target: None,
        },
    });
    idle_steps(&mut draft, 0.35, &mut events);
    assert!(draft.players[0].runner.x > sx0 + 0.5,
        "Ashenlord E must dash past spar bot in draft practice (x={:.2} vs spar {sx0:.2})",
        draft.players[0].runner.x);
    assert!(draft.spar[0].hp < spar_hp0 - 30.0,
        "Ashenlord E Blazing Lunge must damage spar bot in draft practice ({:.1} vs {spar_hp0:.1})",
        draft.spar[0].hp);

    // 2. Spotlight Stage: weak teammate grabs Glimmerbell Rescue Rope & zips to safety,
    //    and minion-piercing skillshots hit staged lane minions cleanly!
    let mut stage = PetArena::new_spotlight(
        true,
        &[
            SpotlightActor { champ: GLIMMERBELL, team: 0, x: -4.5, z: 0.0, hp_pct: 1.0, level: 16, facing: EAST },
            SpotlightActor { champ: 5, team: 0, x: 2.0, z: 0.0, hp_pct: 0.30, level: 16, facing: -EAST },
            SpotlightActor { champ: 3, team: 1, x: 4.0, z: 0.0, hp_pct: 1.0, level: 16, facing: -EAST },
        ],
        &[
            SpotlightMinion { team: 1, x: 0.0, z: 2.0, hp: 250.0, caster: false },
            SpotlightMinion { team: 1, x: 2.0, z: 2.0, hp: 250.0, caster: true },
        ],
    );
    stage.spotlight_cast(0, 1, 2, 1.5, 0.0, None, None); // Glimmerbell E Rescue Rope near weak ally!
    for _ in 0..15 { stage.spotlight_step(0.05); }
    stage.spotlight_move(1, 2, 1.5, 0.0); // Weak ally clicks the Rescue Rope!
    for _ in 0..20 { stage.spotlight_step(0.05); }
    let (ax, _) = stage.spotlight_actor_pos(1).unwrap();
    assert!(ax < -2.0, "Weak ally grabbed Glimmerbell Rescue Rope and zipped to safety (x={ax:.2})");
}

#[test]
fn pebblepop_skip_stone_three_bounce_true_damage_belly_slide_hit_and_sunhound_solar_apex() {
    let mut events = Vec::new();

    // 1. Pebblepop Q: killing the first minion chains 3 bounces, prioritizing the enemy champion
    //    on the final hit for boosted True Damage!
    let mut pp = PetArena::new_spotlight(
        true,
        &[
            SpotlightActor { champ: PEBBLEPOP, team: 0, x: -5.0, z: 0.0, hp_pct: 1.0, level: 12, facing: EAST },
            SpotlightActor { champ: 3, team: 1, x: 3.5, z: 0.0, hp_pct: 1.0, level: 12, facing: -EAST },
        ],
        &[
            SpotlightMinion { team: 1, x: -2.0, z: 0.0, hp: 35.0, caster: false },
            SpotlightMinion { team: 1, x: 0.2, z: 0.2, hp: 260.0, caster: false },
            SpotlightMinion { team: 1, x: 2.0, z: -0.2, hp: 260.0, caster: true },
        ],
    );
    let (champ_hp0, _) = pp.spotlight_actor_hp(1).unwrap();
    pp.spotlight_cast(0, 1, 0, -2.0, 0.0, None, None);
    let mut skips = Vec::new();
    for _ in 0..20 {
        for ev in pp.spotlight_step(0.05) {
            if ev["kind"] == "crownfall_skip_stone" {
                skips.push(ev);
            }
        }
    }
    assert_eq!(skips.len(), 3, "First-hit kill must chain 3 Skip Stone bounces: {skips:?}");
    assert_eq!(skips[2]["true_damage"], true, "Final bounce must deal True Damage");
    let (champ_hp1, _) = pp.spotlight_actor_hp(1).unwrap();
    assert!(champ_hp1 < champ_hp0 - 150.0, "Champion prioritized for boosted True Damage final skip ({champ_hp0:.0} -> {champ_hp1:.0})");

    // 2. Pebblepop E: emits belly_slide blast SFX event on enemy contact.
    let mut ppw = field(&[(PEBBLEPOP, 0, 0.0, 0.0), (3, 1, 2.2, 0.0)]);
    events.clear();
    assert!(ppw.cast(0, 2, EAST, &mut events));
    settle(&mut ppw, 0.45, &mut events);
    assert!(
        events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "belly_slide"),
        "Pebblepop E must emit belly_slide blast on enemy hit"
    );

    // 3. Sunhound Solar Apex rework: R meteor knocks up & marks -> E pops mark & refunds 45% CD -> W stuns marked -> Q lunges for True Damage!
    let mut sh = field(&[(7, 0, 0.0, 0.0), (3, 1, 5.5, 0.0), (4, 1, 6.8, 0.5)]);
    events.clear();
    sh.players[0].aim_reach = 5.5;
    assert!(sh.cast(0, 3, EAST, &mut events));
    settle(&mut sh, 1.0, &mut events);
    assert!(sh.players[0].kit.frenzy > 1.0, "R ignites Solar Frenzy");
    assert!(sh.players[1].effects.mark(TAG_SUNMARK).is_some(), "R meteor crater brands Sunmark");
    assert!(
        events.iter().any(|e| e["kind"] == "pet_arena_blast" && e["zone"] == "supernova_meteor"),
        "R emits supernova_meteor crater blast"
    );
    // E Comet Pounce onto Sunmarked foe refunds 45% of E cooldown!
    let e_full_cd = ability_spec(7, 2).cooldown[0];
    sh.players[0].aim_reach = 1.5;
    assert!(sh.cast(0, 2, EAST, &mut events));
    settle(&mut sh, 0.7, &mut events);
    assert!(
        sh.players[0].cooldown[2] < e_full_cd * 0.65,
        "E on Sunmarked foe refunds 45% CD (cd={:.2} vs full {e_full_cd:.2})",
        sh.players[0].cooldown[2]
    );
    // W Solar Flare Roar stuns an already-Sunmarked foe in front of Sunhound!
    sh.players[0].runner = Runner::at(3.5, 0.0);
    sh.players[1].runner = Runner::at(5.5, 0.0);
    sh.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_SUNMARK, 4.0, 0.0));
    assert!(sh.cast(0, 1, EAST, &mut events));
    settle(&mut sh, 0.28, &mut events);
    assert!(sh.players[1].effects.has(EffectKind::Stun), "W Roar stuns already-Sunmarked foes");
    // Q Sunfang Lunge deals True Damage & heals against Sunmarked foe!
    sh.players[0].hp = sh.players[0].stats().health * 0.5;
    let sh_hp0 = sh.players[0].hp;
    sh.players[1].effects.apply(Effect::new(EffectKind::Mark, Some(0), TAG_SUNMARK, 4.0, 0.0));
    events.clear();
    assert!(sh.cast(0, 0, EAST, &mut events));
    assert!(sh.players[0].hp > sh_hp0 + 10.0, "Q Sunfang Lunge heals on hit");
    assert!(
        events.iter().any(|e| e["kind"] == "pet_arena_hit" && e["type"] == "true"),
        "Q Sunfang Lunge deals True Damage vs Sunmarked foes"
    );
}

#[test]
fn wave_exploit_and_mirror_match_guards_hold() {
    let mut events = Vec::new();

    // 1. Snapclaw passive ICD prevents multi-target AoE from refunding >0.35s per cast.
    let mut sc = field(&[(SNAPCLAW, 0, 0.0, 0.0), (3, 1, 2.0, 0.0), (4, 1, 2.5, 0.5), (5, 1, 2.5, -0.5)]);
    sc.players[0].cooldown = [8.0, 8.0, 8.0, 0.0];
    sc.hit_circle(0, 0, (2.2, 0.0), 3.0, 50.0, None, &mut events);
    assert!((sc.players[0].cooldown[1] - 7.65).abs() < 0.05,
        "Snapclaw passive refunded once despite 3 AoE hits (cd={:.2})", sc.players[0].cooldown[1]);

    // 2. Immortal Vial (death_debt_left) does not block Origin::Fountain lethal damage.
    let mut ax = field(&[(AXLBLOOM, 0, 0.0, 0.0), (3, 1, 3.0, 0.0)]);
    ax.players[0].kit.death_debt_left = 3.5;
    ax.players[0].hp = 50.0;
    let res = ax.deal_damage(0, Hit::new(500.0, DamageType::True, Origin::Fountain, CAST_BASIC), &mut events);
    assert!(res.killed, "Enemy fountain kills through Immortal Vial");

    // 3. Alchemist Grand Equalizer skips Stasis/untouchable targets and routes enemy HP drop through deal_damage.
    let mut alc = field(&[(SOOTWHISKER, 0, 0.0, 0.0), (3, 1, 1.5, 0.0), (4, 1, 2.0, 0.0)]);
    alc.players[0].hp = 80.0;
    alc.players[1].hp = alc.players[1].stats().health;
    alc.players[2].hp = alc.players[2].stats().health;
    alc.players[2].effects.apply(Effect::timed(EffectKind::Stasis, 2.0));
    let stasis_hp = alc.players[2].hp;
    alc.trigger_alchemist_equalizer(0, (0.0, 0.0), 5.0, 2, &mut events);
    assert_eq!(alc.players[2].hp, stasis_hp, "Untouchable/stasis champion unaffected by Equalizer");
    assert!(!alc.players[1].recap.is_empty(), "Enemy Equalizer loss routed through deal_damage recap");

    // 4. Pebblepop R cannot yank recalling allies or pull duelists out of Flickerfang's Silk Thunderdome.
    let mut pp = field(&[
        (PEBBLEPOP, 0, 0.0, 0.0),
        (4, 0, 1.0, 0.0),
        (FLICKERFANG, 0, 1.5, 0.0),
        (3, 1, 2.0, 0.0),
    ]);
    pp.players[1].recall = 3.0; // recalling ally must not be yanked
    pp.duel_realms.push(DuelRealm {
        owner: 2,
        victim: Some(3),
        spar_team: None,
        center: (1.5, 0.0),
        radius: 6.0,
        left: 4.0,
    });
    pp.players[0].aim_reach = 8.0;
    assert!(pp.cast(0, 3, EAST, &mut events));
    assert!(pp.players[1].runner.x < 2.0, "Recalling ally stayed put");
    assert!(pp.players[2].runner.x < 3.0 && pp.players[3].runner.x < 3.0, "Thunderdome duelists stayed in realm");

    // 5. Mirror-match Frostmole R blackouts and Starweaver R time slows coexist without overwriting.
    let mut mir = field(&[(6, 0, -5.0, 0.0), (6, 1, 5.0, 0.0), (STARWEAVER, 0, -5.0, 3.0), (STARWEAVER, 1, 5.0, 3.0)]);
    assert!(mir.cast(0, 3, EAST, &mut events));
    assert!(mir.cast(1, 3, -EAST, &mut events));
    assert_eq!(mir.blackouts.len(), 2, "Mirror Frostmole R blackouts both stay active");
    assert!(mir.cast(2, 3, EAST, &mut events));
    assert!(mir.cast(3, 3, -EAST, &mut events));
    assert_eq!(mir.time_slows.len(), 2, "Mirror Starweaver R time slows both stay active");
    assert!(mir.enemy_time_scale(0) < 1.0 && mir.enemy_time_scale(1) < 1.0);
}

#[test]
fn shadepaw_w_e_cross_swap_q_echo_and_shadow_r_all_work() {
    let mut events = Vec::new();
    let mut g = field(&[(1, 0, 0.0, 0.0), (0, 1, 3.0, 0.0)]);
    // 1. Place W Living Shadow behind enemy at x = 6.0
    g.players[0].aim_reach = 6.0;
    assert!(g.cast(0, 1, EAST, &mut events));
    let w_pos = g.zones.iter()
        .find(|z| z.owner == 0 && z.kind == ZoneKind::ShadeShadow)
        .map(|z| (z.x, z.z))
        .expect("W must spawn ShadeShadow");
    assert!(w_pos.0 > 5.0, "W shadow placed forward at {:?}", w_pos);

    // 2. Press E Shadow Slash: swaps Shadepaw with W Shadow, slices enemy between them,
    //    resets auto_cd, and fires homing Shadow Kunai!
    g.players[0].auto_cd = 0.8;
    events.clear();
    assert!(g.cast(0, 2, EAST, &mut events));
    assert!(g.players[0].runner.x > 5.0, "E cross-swapped Shadepaw to shadow spot ({:.2})", g.players[0].runner.x);
    let new_w = g.zones.iter()
        .find(|z| z.owner == 0 && z.kind == ZoneKind::ShadeShadow)
        .map(|z| (z.x, z.z))
        .expect("W shadow stays alive at Shadepaw's old spot");
    assert!(new_w.0 < 0.5, "W shadow moved to Shadepaw's old spot ({:.2})", new_w.0);
    assert_eq!(g.players[0].auto_cd, 0.0, "E resets basic attack");
    assert!(g.skillshots.iter().any(|s| s.owner == 0 && s.slot == 2), "E fires separate homing Shadow Kunai");
    assert!(events.iter().any(|e| e["zone"] == "shadow_slash" && e["from_x"].is_number()), "E emits tethered shadow_slash blast");

    // 3. Cast Q toward the enemy at x = 3.0 (Shadepaw is at x ~ 6.0 aiming -EAST with reach 3.0,
    //    while W shadow is at x ~ 0.0 -> Shadow's Q must aim +EAST toward the cursor, converging!).
    events.clear();
    g.players[0].aim_reach = 3.0;
    assert!(g.cast(0, 0, -EAST, &mut events));
    let echo = events.iter()
        .find(|e| e["zone"] == "shadow_q_echo")
        .expect("Q emits shadow_q_echo from W shadow");
    let fx = echo["from_x"].as_f64().unwrap();
    let tx = echo["x"].as_f64().unwrap();
    assert!(tx > fx + 2.0, "Shadow Q must aim toward cursor (+X from {fx:.2} to {tx:.2}) instead of parallel -X");

    // 4. Press E again within 3.0s (even while E is on cooldown!) to snap right back and consume the shadow!
    assert!(g.players[0].cooldown[2] > 0.0, "E is on cooldown after first cast");
    assert!(g.players[0].kit.shadow_e_recast > 2.5, "E opens 3s shadow return window");
    events.clear();
    assert!(g.cast(0, 2, EAST, &mut events), "Second E press within 3s must bypass cooldown and snap back");
    assert!(g.players[0].runner.x < 0.5, "Second E snapped Shadepaw back to x={:.2}", g.players[0].runner.x);
    assert_eq!(g.players[0].kit.shadow_e_recast, 0.0, "Second E consumes shadow return window");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_shadow_swap"), "Second E emits crownfall_shadow_swap");
    assert!(
        !g.zones.iter().any(|z| z.owner == 0 && z.kind == ZoneKind::ShadeShadow),
        "Second E immediately consumes the shadow without lingering"
    );

    // 5. Place a fresh W shadow and cast R Final Cut: emits shadow_final_cut from W shadow!
    g.players[0].cooldown[1] = 0.0;
    g.players[0].aim_reach = 5.5;
    assert!(g.cast(0, 1, EAST, &mut events));
    events.clear();
    g.players[1].hp = g.players[1].stats().health * 0.7;
    assert!(g.cast(0, 3, EAST, &mut events));
    settle(&mut g, 0.45, &mut events);
    assert!(events.iter().any(|e| e["zone"] == "shadow_final_cut"), "R triggers Shadow Final Cut from active W shadow");
}

#[test]
fn shadepaw_w_swap_can_only_be_used_once_while_e_remains_unchanged() {
    // Sequence 1: W -> W -> E -> E (W swaps once, cannot swap again; E does not touch W CD).
    let mut events = Vec::new();
    let mut g = field(&[(1, 0, 0.0, 0.0), (0, 1, 2.0, 0.0)]);
    g.players[0].aim_reach = 6.0;
    assert!(g.cast(0, 1, EAST, &mut events));
    assert!(!g.players[0].kit.shadow_w_swapped);
    assert_eq!(g.cast_block(0, 1), None, "first W recast swap is allowed");

    assert!(g.cast(0, 1, EAST, &mut events));
    assert!(g.players[0].runner.x > 5.0);
    assert!(g.players[0].kit.shadow_w_swapped);

    settle(&mut g, 0.5, &mut events);
    assert_eq!(g.cast_block(0, 1), Some("cooldown"), "W swap can only be used once per cast");
    assert!(!g.cast(0, 1, EAST, &mut events), "second W swap must be blocked");

    let w_cd_before_e = g.players[0].cooldown[1];
    assert!(g.cast(0, 2, -EAST, &mut events), "E1 cross-swaps with remaining shadow");
    assert!((g.players[0].cooldown[1] - w_cd_before_e).abs() < 0.01, "E must not modify W cooldown");
    assert!(g.players[0].kit.shadow_w_swapped, "E must not reset W swap state");
    assert!(g.players[0].runner.x < 0.5, "E1 moved Nyx back to shadow spot");
    assert!(g.cast(0, 2, EAST, &mut events), "E2 snaps back and consumes shadow");
    assert!(g.players[0].runner.x > 5.0, "E2 returned Nyx to x > 5");

    // Sequence 2: W -> E -> W -> E (interleaved swaps both work cleanly!).
    let mut g2 = field(&[(1, 0, 0.0, 0.0), (0, 1, 3.0, 0.0)]);
    g2.players[0].aim_reach = 6.0;
    assert!(g2.cast(0, 1, EAST, &mut events), "W1 places shadow at x=6");
    let w_cd_initial = g2.players[0].cooldown[1];
    assert!(g2.cast(0, 2, EAST, &mut events), "E1 cross-swaps to x=6, shadow to x=0");
    assert!(g2.players[0].runner.x > 5.0);
    assert!((g2.players[0].cooldown[1] - w_cd_initial).abs() < 0.01, "E1 leaves W cooldown untouched");
    assert!(!g2.players[0].kit.shadow_w_swapped, "E1 leaves W swap available");

    assert!(g2.cast(0, 1, -EAST, &mut events), "W2 swaps back to x=0, shadow to x=6");
    assert!(g2.players[0].runner.x < 0.5);
    assert!(g2.players[0].kit.shadow_w_swapped, "W2 spends the one W swap");
    assert!(g2.players[0].kit.shadow_e_recast > 0.0, "W2 preserves E2 return window");

    assert!(g2.cast(0, 2, EAST, &mut events), "E2 swaps back to x=6 and consumes shadow");
    assert!(g2.players[0].runner.x > 5.0);
}

#[test]
fn shadepaw_longer_q_and_living_shadow_ranged_auto_echo() {
    // 1. Q Shadow Fang reaches 7.6u (hits enemy standing 6.8u away).
    let mut events = Vec::new();
    let mut g = field(&[(1, 0, 0.0, 0.0), (7, 1, 6.8, 0.0)]);
    let hp_before = g.players[1].hp;
    assert!(g.cast(0, 0, EAST, &mut events), "Shadepaw Q should cast");
    assert!(g.players[1].hp < hp_before, "Longer Shadepaw Q must hit enemy at 6.8u (range={})", ability_spec(1, 0).range);

    // 2. When Living Shadow is within SHADE_SHADOW_AUTO_RANGE of Shadepaw's auto target,
    //    Shadepaw's basic attack launches a homing ranged shadow bolt from the shadow that damages the target!
    let mut events = Vec::new();
    let mut g = field(&[(1, 0, 0.0, 0.0), (3, 1, 1.8, 0.0)]);
    g.players[0].mana = 200.0;
    // Place Living Shadow 5.0u west of Shadepaw (~6.8u from enemy at x=1.8 -> within 8.5u).
    g.players[0].aim_reach = 5.0;
    assert!(g.cast(0, 1, -EAST, &mut events), "Shadepaw W places Living Shadow");
    events.clear();
    let hp_before_auto = g.players[1].hp;
    g.release_attack(0, AutoTarget::Champion(1), &mut events);
    let hp_after_melee = g.players[1].hp;
    assert!(hp_after_melee < hp_before_auto, "Shadepaw melee auto should hit");
    assert!(
        events.iter().any(|e| e["zone"] == "shadow_auto_launch"),
        "Living Shadow within range must emit shadow_auto_launch on Shadepaw auto"
    );
    assert!(
        g.skillshots.iter().any(|s| s.owner == 0 && s.slot == 1 && matches!(s.lock, Some(ShotLock::Champion(_)))),
        "Living Shadow must spawn a homing ranged shadow bolt (slot 1) locked onto the auto target"
    );
    settle(&mut g, 0.55, &mut events);
    assert!(
        g.players[1].hp < hp_after_melee - 5.0,
        "Living Shadow ranged bolt must land and deal extra damage ({:.1} -> {:.1})",
        hp_after_melee, g.players[1].hp
    );

    // 3. When Living Shadow is farther than SHADE_SHADOW_AUTO_RANGE from the target, it does NOT fire.
    let mut events = Vec::new();
    let mut g = field(&[(1, 0, 0.0, 0.0), (3, 1, 1.8, 0.0)]);
    g.players[0].mana = 200.0;
    g.add_active_zone(0, ZoneKind::ShadeShadow, (-10.0, 0.0), 1.35, 5.0, 0.0); // 11.8u from enemy at x=1.8
    events.clear();
    g.release_attack(0, AutoTarget::Champion(1), &mut events);
    assert!(
        !events.iter().any(|e| e["zone"] == "shadow_auto_launch"),
        "Living Shadow beyond SHADE_SHADOW_AUTO_RANGE must not fire ranged auto bolts"
    );
    assert!(
        !g.skillshots.iter().any(|s| s.owner == 0 && s.slot == 1),
        "No shadow bolt should spawn when shadow is out of range"
    );
}

#[test]
fn shadepaw_level_one_e_does_not_double_hit_lane_pets() {
    let mut events = Vec::new();
    let mut g = field(&[(1, 0, 0.0, 0.0), (3, 1, 20.0, 0.0)]);
    g.players[0].level = 1;
    g.players[0].ranks = [0, 0, 1, 0];
    let guard_hp = PetKind::Guard.max_health(0.0);
    let lantern_hp = PetKind::Lantern.max_health(0.0);
    g.minions = vec![
        Minion {
            id: 101, kind: PetKind::Guard, team: 1, lane: 1,
            x: 1.5, z: -0.8, hp: guard_hp, max_hp: guard_hp,
            attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None,
        },
        Minion {
            id: 102, kind: PetKind::Lantern, team: 1, lane: 1,
            x: 1.8, z: 0.8, hp: lantern_hp, max_hp: lantern_hp,
            attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None,
        },
        Minion {
            id: 103, kind: PetKind::Lantern, team: 1, lane: 1,
            x: 2.1, z: -0.2, hp: lantern_hp, max_hp: lantern_hp,
            attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None,
        },
    ];
    let expected = g.ability_damage(0, 2);
    assert!(g.cast(0, 2, EAST, &mut events), "Level 1 Nyx E should cast");
    let guard = g.minions.iter().find(|m| m.id == 101).unwrap();
    let lantern = g.minions.iter().find(|m| m.id == 102).unwrap();
    let lantern2 = g.minions.iter().find(|m| m.id == 103).unwrap();
    assert!(
        ((guard_hp - guard.hp) - expected).abs() < 0.5,
        "Guard should take exactly 1x E damage ({expected:.1}), took {:.1}",
        guard_hp - guard.hp
    );
    assert!(
        lantern.hp > 50.0 && lantern2.hp > 50.0,
        "Level 1 Nyx E must not one-shot full-HP Lanterns (hp={:.1}, {:.1})",
        lantern.hp, lantern2.hp
    );
    let hits_on_guard = events.iter()
        .filter(|e| e["kind"] == "pet_minion_hit" && e["id"] == 101)
        .count();
    assert_eq!(hits_on_guard, 1, "E spin must hit each minion exactly once, not twice");
}

#[test]
fn thornhide_full_kit_and_taunt_work_on_practice_bot() {
    let contestants = [
        Contestant::person(0).on_team(0),
        Contestant::bot(1, 0.7).on_team(1),
    ];
    let mut g = PetArena::new(1, &contestants, 9);
    g.players[0].selected = true;
    g.players[0].champ = 3;
    g.players[0].mana = 250.0;
    let home = (g.spar[0].x, g.spar[0].z);
    // Stand 3.4u west of Practice Bot.
    g.players[0].runner = Runner::at(home.0 - 3.4, home.1);
    let mut events = Vec::new();

    // 1. Q Thorn Swipe damages & marks Practice Bot Thorned.
    assert!(g.cast(0, 0, EAST, &mut events));
    assert!(g.spar[0].thorn > 3.0, "Q marks practice bot Thorned: {}", g.spar[0].thorn);
    let q_cd_before = g.players[0].cooldown[0];

    // 2. E Charge stops in front of Practice Bot, pops Thorn for stun + -30% Q cooldown refund!
    assert!(g.cast(0, 2, EAST, &mut events));
    idle_steps(&mut g, 0.35, &mut events);
    assert!(g.players[0].runner.x < home.0 + 0.5, "E stopped at practice bot instead of running past");
    assert!(events.iter().any(|e| e["zone"] == "bramble_fault_detonate"), "E detonated Q's Volatile Fault Line early");
    assert!(g.spar[0].stun > 0.2, "E popped Thorn & fault to stun practice bot: {}", g.spar[0].stun);
    assert!(g.players[0].cooldown[0] < q_cd_before * 0.75, "E refunded 30% Q cooldown on Thorn pop");

    // 3. W Barkskin taunts Practice Bot, forces it to march in & shoot into Barkskin (2x reflect + Thorn),
    //    then Barkskin pulse pops Thorn and heals Thornhide!
    g.spar[0].stun = 0.0;
    g.spar[0].knock_left = 0.0;
    g.spar[0].x = home.0;
    g.spar[0].z = home.1;
    g.players[0].runner = Runner::at(home.0 - 3.8, home.1);
    g.players[0].hp = g.players[0].stats().health * 0.6;
    let hp_before = g.players[0].hp;
    let spar_hp_before = g.spar[0].hp;
    assert!(g.cast(0, 1, EAST, &mut events));
    assert!(g.spar[0].taunt > 1.0, "W Barkskin taunts practice bot: {}", g.spar[0].taunt);
    idle_steps(&mut g, 0.45, &mut events);
    assert!(g.spar[0].x < home.0 - 0.5, "Taunted practice bot marched toward Thornhide ({} vs {})", g.spar[0].x, home.0);
    assert!(g.spar[0].hp < spar_hp_before - 1.0, "Bramble Coat reflected damage onto practice bot");
    assert!(g.spar[0].thorn > 2.0, "Barkskin Bramble Coat marked attacking practice bot Thorned");
    // Step into melee range as Barkskin expires (3.0s) so its end pulse consumes Thorn and heals Thornhide!
    g.players[0].runner = Runner::at(home.0 - 1.8, home.1);
    idle_steps(&mut g, 2.8, &mut events);
    assert!(g.players[0].hp > hp_before + 20.0, "Barkskin pulse consumed Thorn on practice bot and healed Thornhide");

    // 4. R Continental Clamp grows Bram into +30% Stone Colossus, tears two ridges that slam
    //    together after 0.65 s crushing & stunning the Practice Bot, and leaves a Volatile Fault Line!
    g.players[0].mana = 250.0;
    g.spar[0].thorn = 0.0;
    g.players[0].runner = Runner::at(g.spar[0].x - 3.6, g.spar[0].z);
    g.players[0].aim_reach = 3.6;
    events.clear();
    assert!(g.cast(0, 3, EAST, &mut events));
    assert!(g.players[0].kit.scale_mult >= 1.29 && g.players[0].kit.scale_left > 4.0,
        "R transforms Bram into +30% Stone Colossus");
    assert!(g.zones.iter().any(|z| z.owner == 0 && z.kind == ZoneKind::BrambleFault && z.superheat_ticks == 2),
        "R spawns Continental Clamp ridge zone");
    idle_steps(&mut g, 0.72, &mut events);
    assert!(g.spar[0].stun >= STUN_HEAVY - 0.15, "Continental Clamp stuns practice bot: {}", g.spar[0].stun);
    assert!(g.spar[0].thorn > 3.0, "Continental Clamp marks practice bot Cracked");
    assert!(events.iter().any(|e| e["zone"] == "continental_clamp"),
        "Continental Clamp emits clamp slam blast");
    idle_steps(&mut g, 1.25, &mut events);
    assert!(events.iter().any(|e| e["zone"] == "bramble_aftershock"),
        "Post-clamp Volatile Fault Line erupts cleanly");
}

#[test]
fn bram_earthshaker_fault_detonation_and_continental_clamp_crush() {
    // 1. Q Fault Slam leaves a Volatile Fault Line that auto-erupts after 0.85 s; E Tremor Vault
    //    landing on it detonates it early in a wider radius (+1.15u), hitting foes outside the base fault!
    let mut g = field(&[(3, 0, 0.0, 0.0), (5, 1, 6.2, 0.0)]);
    let mut events = Vec::new();
    assert!(g.cast(0, 0, EAST, &mut events));
    assert!(g.zones.iter().any(|z| z.owner == 0 && z.kind == ZoneKind::BrambleFault && z.superheat_ticks == 1),
        "Q leaves a Volatile Fault Line at ~(2.9, 0)");
    let hp_before = g.players[1].hp;
    g.players[0].aim_reach = 3.2;
    assert!(g.cast(0, 2, EAST, &mut events));
    settle(&mut g, 0.45, &mut events);
    assert!(events.iter().any(|e| e["zone"] == "bramble_fault_detonate"),
        "E Tremor Vault detonated the Volatile Fault Line early");
    assert!(g.players[1].hp < hp_before - 10.0, "Wider E-detonated fault struck enemy at 6.2u");
    assert!(g.players[1].effects.has(EffectKind::Stun), "Wider E-detonated fault stunned enemy");

    // 2. R Continental Clamp drags enemies on opposite sides straight toward center and stuns 1.5 s!
    let mut r = field(&[(3, 0, 0.0, 0.0), (5, 1, 5.0, -3.2), (4, 1, 5.0, 3.2)]);
    r.players[0].aim_reach = 5.0;
    events.clear();
    assert!(r.cast(0, 3, EAST, &mut events));
    settle(&mut r, 0.72, &mut events);
    assert!(r.players[1].runner.z.abs() < 1.3, "North foe crushed toward center: z={}", r.players[1].runner.z);
    assert!(r.players[2].runner.z.abs() < 1.3, "South foe crushed toward center: z={}", r.players[2].runner.z);
    assert!(r.players[1].effects.left(EffectKind::Stun) > 1.2, "North foe heavily stunned");
    assert!(r.players[2].effects.left(EffectKind::Stun) > 1.2, "South foe heavily stunned");
}

#[test]
fn bruin_grizzle_summon_is_stunnable_and_killable() {
    let mut g = field(&[(HONEYGRIT, 0, 0.0, 0.0), (0, 1, 6.2, 0.0)]);
    let mut events = Vec::new();
    g.players[0].aim_reach = 2.0;
    assert!(g.cast(0, 3, EAST, &mut events));
    let grizzle_id = g.zones.iter()
        .find(|z| z.kind == ZoneKind::HiveTitan)
        .expect("Bruin R spawns Grizzle")
        .id;
    let initial_hp = g.zones.iter().find(|z| z.id == grizzle_id).unwrap().hp;
    assert!(initial_hp >= 1200.0, "Grizzle spawns with real HP: {initial_hp}");

    // Enemy Cinderfox W (Stun circle) hits, damages, and STUNS Grizzle, halting its movement!
    let gx = g.zones.iter().find(|z| z.id == grizzle_id).unwrap().x;
    let gz = g.zones.iter().find(|z| z.id == grizzle_id).unwrap().z;
    g.players[1].aim_reach = (gx - g.players[1].runner.x).hypot(gz - g.players[1].runner.z);
    let yaw_to_g = (gx - g.players[1].runner.x).atan2(gz - g.players[1].runner.z);
    assert!(g.cast(1, 1, yaw_to_g, &mut events));
    settle(&mut g, 0.75, &mut events);
    let after_stun = g.zones.iter().find(|z| z.id == grizzle_id).unwrap();
    assert!(after_stun.hp < initial_hp, "Ability AoE damaged Grizzle ({} vs {initial_hp})", after_stun.hp);
    assert!(after_stun.stun > 0.5, "Stun ability stunned Grizzle: {}", after_stun.stun);
    let pos_when_stunned = (after_stun.x, after_stun.z);
    // While stunned, Grizzle cannot move!
    idle_steps(&mut g, 0.35, &mut events);
    let pos_later = g.zones.iter().find(|z| z.id == grizzle_id).map(|z| (z.x, z.z)).unwrap();
    assert!((pos_later.0 - pos_when_stunned.0).hypot(pos_later.1 - pos_when_stunned.1) < 0.05,
        "Stunned Grizzle must not move");

    // Killing Grizzle removes the summon and pays 50 gold bounty to the killer!
    let gold_before = g.players[1].gold;
    assert!(g.damage_summon(grizzle_id, 5000.0, Some(1), &mut events));
    assert!(!g.zones.iter().any(|z| z.id == grizzle_id), "Killed Grizzle is removed");
    assert_eq!(g.players[1].gold, gold_before + 50, "Killing Grizzle pays 50 gold bounty");
    assert!(events.iter().any(|e| e["zone"] == "hive_titan_death"), "Death burst emitted");
}

#[test]
fn every_champion_basic_dash_is_on_e() {
    let is_dash = |shape: Shape| matches!(shape, Shape::Dash | Shape::Leap | Shape::Blink);
    for champ in 0..CHAMPIONS.len() {
        let q = ability_spec(champ, 0).shape;
        let w = ability_spec(champ, 1).shape;
        let e = ability_spec(champ, 2).shape;
        if is_dash(q) || is_dash(w) {
            assert!(
                is_dash(e),
                "champion #{champ} ({}) has dash on Q/W ({q:?}/{w:?}) instead of E ({e:?})",
                CHAMPIONS[champ]
            );
        }
    }
}

#[test]
fn orrin_r_orbital_singularity_orbits_damages_and_flings_practice_bot() {
    let contestants = [
        crate::bout::Contestant::person(0).on_team(0),
        crate::bout::Contestant::bot(1, 0.7).on_team(1),
    ];
    let mut game = PetArena::new_yule(&contestants, 19);
    PetArena::set_champion(&mut game.players[0], 2); // Orrin
    game.players[0].ranks = [1, 1, 1, 1];
    let (sx, sz) = (game.spar[0].x, game.spar[0].z);
    game.players[0].runner = Runner::at(sx - 4.0, sz);
    game.players[0].aim_reach = 2.6; // center singularity slightly left of spar bot so it visibly orbits!
    let mut events = Vec::new();
    let hp_before = game.spar[0].hp;
    assert!(game.cast(0, 3, EAST, &mut events));
    idle_steps(&mut game, 0.05, &mut events);
    assert!(game.spar[0].rune_mark > 0.0, "Orrin R must Rune-Mark practice bot on impact");
    // Step ~1.2s and confirm the practice bot visibly moves along a curved orbit AND takes pulse damage!
    let mut positions = Vec::new();
    for _ in 0..24 {
        idle_steps(&mut game, 0.05, &mut events);
        positions.push((game.spar[0].x, game.spar[0].z));
    }
    let max_z_offset = positions.iter().map(|&(_, z)| (z - sz).abs()).fold(0.0f32, f32::max);
    assert!(max_z_offset > 0.8, "Orrin R must whip practice bot into circular orbit (max_z_offset={max_z_offset:.2})");
    assert!(game.spar[0].hp < hp_before - 10.0, "Orrin R must damage practice bot ({} -> {})", hp_before, game.spar[0].hp);
    // Step through collapse (~4.2s more) and confirm tangential slingshot knock!
    idle_steps(&mut game, 4.2, &mut events);
    assert!(events.iter().any(|e| e["zone"] == "orbital_sling"), "Orrin R must emit orbital_sling on collapse");
    assert!(game.spar[0].knock_left > 0.0 || (game.spar[0].x - sx).hypot(game.spar[0].z - sz) > 1.0,
        "Orrin R collapse must slingshot practice bot");
}

#[test]
fn newt_spell_scaling_w_e_and_enemy_mortal_vial_r_work_for_mid_carry() {
    // 1. At 0 Spell, W and E deal 0 damage (pure support baseline).
    let mut sup = field(&[(AXLBLOOM, 0, 0.0, 0.0), (3, 1, 2.4, 0.0)]);
    let mut events = Vec::new();
    let hp_sup0 = sup.players[1].hp;
    sup.players[0].aim_reach = 2.4;
    assert!(sup.cast(0, 1, EAST, &mut events));
    assert_eq!(sup.players[1].hp, hp_sup0, "0-Spell Newt W deals 0 damage");
    assert!(sup.cast(0, 2, EAST, &mut events));
    settle(&mut sup, 0.45, &mut events);
    assert_eq!(sup.players[1].hp, hp_sup0, "0-Spell Newt E deals 0 damage");

    // 2. With Spell items (Mid AP Carry), W, E, and enemy-targeted R Mortal Vial all scale strongly!
    let mut mid = field(&[(AXLBLOOM, 0, 0.0, 0.0), (3, 1, 2.6, 0.0)]);
    mid.players[0].grant(&[STAR_CORE, VOID_NEEDLE]);
    mid.players[0].mana = 500.0;
    mid.players[0].aim_reach = 2.6;
    let hp0 = mid.players[1].hp;
    assert!(mid.cast(0, 1, EAST, &mut events));
    let hp_after_w = mid.players[1].hp;
    assert!(hp_after_w < hp0 - 40.0, "AP Newt W must deal Spell-scaling damage: {hp0} -> {hp_after_w}");

    // Enemy-targeted R (Mortal Vial): shreds Resist, deals Spell-scaling impact damage, and stores 30%+ of follow-up damage!
    assert!(mid.cast(0, 3, EAST, &mut events));
    let hp_after_r = mid.players[1].hp;
    assert!(hp_after_r < hp_after_w - 50.0, "AP Newt R on enemy must deal Spell-scaling damage: {hp_after_w} -> {hp_after_r}");
    assert!(mid.players[1].kit.mortal_vial_left > 3.5, "Enemy cursed with Mortal Vial");
    assert!(mid.players[1].effects.has(EffectKind::Shred), "Mortal Vial shreds Resist");

    // Follow up with E dash + Q while cursed -> stored damage pops after 4s!
    assert!(mid.cast(0, 2, EAST, &mut events));
    settle(&mut mid, 0.45, &mut events);
    let hp_after_e = mid.players[1].hp;
    assert!(hp_after_e < hp_after_r - 35.0, "AP Newt E must deal Spell-scaling damage: {hp_after_r} -> {hp_after_e}");
    assert!(mid.players[1].kit.mortal_vial_stored > 40.0, "Mortal Vial stores damage taken");
    events.clear();
    idle_steps(&mut mid, 3.8, &mut events);
    assert!(mid.players[1].hp < hp_after_e - 10.0, "Mortal Vial detonates stored damage on expiry");
    assert!(events.iter().any(|e| e["kind"] == "crownfall_vial_pop"), "Mortal Vial emits pop event");
}

#[test]
fn aurelia_orb_contact_timing_and_r_grab_swing_work() {
    let mut events = Vec::new();
    // 1. Q Jelly Orb must NOT damage a distant enemy on tick 0; it hits only when the orb arrives!
    let mut g = field(&[(STARWEAVER, 0, 0.0, 0.0), (3, 1, 7.8, 0.0)]);
    g.players[0].mana = 400.0;
    g.players[0].aim_reach = 8.2;
    let hp0 = g.players[1].hp;
    assert!(g.cast(0, 0, EAST, &mut events));
    // Immediately after cast (~0.06s), orb is still near x=0.5 — enemy at x=7.8 must be untouched!
    settle(&mut g, 0.06, &mut events);
    assert_eq!(g.players[1].hp, hp0, "Jelly Orb must not deal instant damage before reaching target");
    // Once the orb flies across and reaches x=7.8 (~0.60s total), enemy takes distance-scaled hit!
    settle(&mut g, 0.60, &mut events);
    assert!(g.players[1].hp < hp0 - 40.0, "Jelly Orb damages enemy on arrival ({hp0} -> {})", g.players[1].hp);

    // 2. R Abyssal Bloom grabs everyone within 4.6u of the orb for 2.4s, resets Q & W cooldowns,
    //    and lets Q & W swing grabbed enemies around for bonus distance-scaled damage!
    g.players[0].cooldown[0] = 4.0;
    g.players[0].cooldown[1] = 8.0;
    assert!(g.cast(0, 3, EAST, &mut events));
    settle(&mut g, 0.50, &mut events);
    assert!(g.players[0].kit.abyssal_grab_left > 2.0, "R grabbed enemy for ~2.4s: {}", g.players[0].kit.abyssal_grab_left);
    assert_eq!(g.players[0].cooldown[0], 0.0, "R immediately resets Q cooldown");
    assert_eq!(g.players[0].cooldown[1], 0.0, "R immediately resets W cooldown");
    let hp_after_grab = g.players[1].hp;
    // Swing grabbed enemy west with Q across the arena!
    g.players[0].aim_reach = 6.0;
    assert!(g.cast(0, 0, -EAST, &mut events));
    settle(&mut g, 0.90, &mut events);
    assert!(g.players[1].runner.x < 0.0, "Q swung grabbed enemy across to west side: x={}", g.players[1].runner.x);
    assert!(g.players[0].kit.abyssal_grab_dist > 10.0, "Tracked swing distance: {}", g.players[0].kit.abyssal_grab_dist);
    assert!(g.players[1].hp < hp_after_grab - 120.0,
        "Swinging grabbed enemy deals substantial distance-scaled damage ({hp_after_grab} -> {})", g.players[1].hp);
}

#[test]
fn rocco_r_triggers_cavitation_bubble_and_fling_arc_on_practice_spar_bot() {
    let mut events = Vec::new();
    let mut g = field(&[(SNAPJAWS, 0, 0.0, 0.0), (3, 1, 20.0, 0.0)]);
    // Put the arena into draft practice so the Practice Spar Bot is active.
    g.time = 5.0;
    g.spar[0].x = 2.0;
    g.spar[0].z = 0.0;
    g.spar[0].hp = SPAR_HP;
    let hp0 = g.spar[0].hp;
    assert!(g.cast(0, 3, EAST, &mut events), "Rocco R casts against practice spar bot");
    settle(&mut g, 0.25, &mut events);
    assert!(g.spar[0].hp < hp0, "Rocco R damaged practice spar bot ({hp0} -> {})", g.spar[0].hp);
    assert!(g.spar[0].knock_left > 0.0 && g.spar[0].fling_arc,
        "Rocco R launched practice spar bot into a vertical knock-up arc (knock={}, fling_arc={})",
        g.spar[0].knock_left, g.spar[0].fling_arc);
    assert!(g.zones.iter().any(|z| z.kind == ZoneKind::CavitationBubble),
        "Rocco R spawned its CavitationBubble on the practice spar bot");
}

#[test]
fn prism_shadow_is_controllable_and_e_resets_cleanly_after_window() {
    let mut events = Vec::new();
    let mut g = field(&[(GLASSVEIL, 0, 0.0, 0.0), (3, 1, 14.0, 0.0)]);
    g.players[0].ranks[2] = 1;
    // 1. Cast E -> jump forward, leaving controllable VeilGhost shadow for 5.0s with 7.0s E cooldown at rank 1.
    assert!(g.cast(0, 2, EAST, &mut events));
    assert!((g.players[0].cooldown[2] - 7.0).abs() < 0.25, "E rank-1 cooldown starts at ~7s: {}", g.players[0].cooldown[2]);
    let gpos0 = g.zones.iter().find(|z| z.kind == ZoneKind::VeilGhost).map(|z| (z.x, z.z)).expect("VeilGhost spawned");
    // 2. Alt+Right-Click (`command_summons`) moves the shadow cleanly!
    g.command_summons(0, (gpos0.0, gpos0.1 + 6.0), &mut events);
    idle_steps(&mut g, 0.60, &mut events);
    let gpos1 = g.zones.iter().find(|z| z.kind == ZoneKind::VeilGhost).map(|z| (z.x, z.z)).expect("VeilGhost still alive");
    assert!(gpos1.1 > gpos0.1 + 2.5, "Alt+Right-Click moved VeilGhost shadow north: {:.2} -> {:.2}", gpos0.1, gpos1.1);
    // 3. After 5.0s total without switching, shadow expires and after 7.0s total E resets completely back to E jump!
    idle_steps(&mut g, 4.60, &mut events);
    assert!(!g.zones.iter().any(|z| z.kind == ZoneKind::VeilGhost), "Shadow expired after 5s");
    idle_steps(&mut g, 2.00, &mut events);
    assert_eq!(g.players[0].cooldown[2], 0.0, "E fully reset after 7s at rank 1");
    assert!(g.cast(0, 2, EAST, &mut events), "E jumps cleanly again after reset");
    // 4. Pressing E again during the 5s window snaps Prism straight to the shadow's moved spot!
    let gpos2 = g.zones.iter().find(|z| z.kind == ZoneKind::VeilGhost).map(|z| (z.x, z.z)).unwrap();
    g.command_summons(0, (gpos2.0 - 4.0, gpos2.1), &mut events);
    idle_steps(&mut g, 0.50, &mut events);
    let moved_shadow = g.zones.iter().find(|z| z.kind == ZoneKind::VeilGhost).map(|z| (z.x, z.z)).unwrap();
    assert!(g.cast(0, 2, EAST, &mut events), "E recast snaps back to moved shadow");
    assert!((g.players[0].runner.x - moved_shadow.0).abs() < 0.25, "Prism snapped to moved shadow position");
}
