//! Fog of war: what each team sees, and what its clients are sent.
//! Every position is found from the map's own constants, so these hold
//! when the map changes.
use super::*;

/// The champion looked for (team 0), the enemy looking (team 1), and an
/// ally of each.
const TARGET: usize = 0;
const OBSERVER: usize = 1;
const FRIEND: usize = 2;
const SPOTTER: usize = 3;
const VOLTKIT: usize = 5;

type Point = (f32, f32);

fn rink() -> PetArena {
    let contestants = [0u8, 1, 0, 1].iter().enumerate()
        .map(|(seat, team)| Contestant::person(seat as u8).on_team(*team)).collect::<Vec<_>>();
    let mut game = PetArena::new(1, &contestants, 9);
    game.time = DRAFT + MATCH_HOLD + 5.0;
    game.minion_wave = f32::MAX;
    game.rift = Rift::new(false);
    for (index, p) in game.players.iter_mut().enumerate() {
        assert_eq!((usize::from(p.seat), usize::from(p.team)), (index, index % 2));
        p.champ = VOLTKIT;
        p.selected = true;
        p.shopped = true;
        p.ranks = [1; 4];
        p.points = 0;
        p.hp = p.stats().health;
        p.mana = p.stats().mana;
        let hut = HUT_POS[usize::from(p.team)];
        p.runner = Runner::at(hut.0, hut.1);
    }
    game
}
fn gap(a: Point, b: Point) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
fn step(from: Point, toward: Point, by: f32) -> Point {
    (from.0 + toward.0 * by, from.1 + toward.1 * by)
}
fn compass() -> impl Iterator<Item = Point> {
    (0..16).map(|k| direction(k as f32 * std::f32::consts::TAU / 16.0))
}
fn put(game: &mut PetArena, index: usize, at: Point) {
    game.players[index].runner = Runner::at(at.0, at.1);
}
/// On the rink, clear of every wall and outside every snow pile.
fn open_ground(game: &PetArena, at: Point) -> bool {
    at.0.hypot(at.1) < ARENA_RADIUS - 2.0 && !inside_jungle_wall(at.0, at.1, 0.6)
        && game.pile_at(at.0, at.1).is_none()
}
/// Out of sight of a team's towers, its Crown and the champions parked in
/// its hut.
fn unwatched(game: &PetArena, team: u8, at: Point) -> bool {
    game.towers.iter().all(|tower| tower.team != team || tower.hp <= 0.0
        || gap((tower.x, tower.z), at) > STRUCTURE_SIGHT + 1.0)
        && gap(CROWN_POS[usize::from(team)], at) > STRUCTURE_SIGHT + 1.0
        && gap(HUT_POS[usize::from(team)], at) > CHAMPION_SIGHT + 1.0
}
/// Where the target stands, where the enemy looking for it stands, and
/// where an ally of that enemy stands when it has sight of the target.
#[derive(Clone, Copy, Debug)]
struct Scene {
    target: Point,
    observer: Point,
    spotter: Point,
}
/// The target in the middle of a snow pile, the observer outside it and
/// further off than a pile is seen into, the spotter inside the pile.
fn pile_scene(game: &PetArena) -> Scene {
    BRUSH.iter().flat_map(|pile| compass().map(move |toward| Scene { target: *pile,
        observer: step(*pile, toward, PILE_RADIUS + PILE_REVEAL_RANGE),
        spotter: step(*pile, toward, -1.0) }))
        .find(|scene| open_ground(game, scene.observer) && unwatched(game, 1, scene.target)
            && crownfall_line_clear(scene.observer, scene.target))
        .expect("a snow pile out of sight of team 1's structures")
}
/// The target and the observer either side of a wall and within a pet's
/// sight of each other, the spotter on the target's side.
fn wall_scene(game: &PetArena) -> Scene {
    JUNGLE_WALLS.iter().flat_map(|&(x0, x1, z0, z1)| {
        let middle = ((x0 + x1) * 0.5, (z0 + z1) * 0.5);
        let across_z = ((middle.0, z0 - 2.0), (middle.0, z1 + 2.0));
        let across_x = ((x0 - 2.0, middle.1), (x1 + 2.0, middle.1));
        [across_z, (across_z.1, across_z.0), across_x, (across_x.1, across_x.0)]
    }).map(|(target, observer)| {
        let span = gap(target, observer);
        let away = ((target.0 - observer.0) / span, (target.1 - observer.1) / span);
        Scene { target, observer, spotter: step(target, away, 1.5) }
    }).find(|scene| [scene.target, scene.observer, scene.spotter].iter()
            .all(|at| open_ground(game, *at))
        && gap(scene.target, scene.observer) < PET_SIGHT_RADIUS - 0.5
        && !crownfall_line_clear(scene.observer, scene.target)
        && crownfall_line_clear(scene.spotter, scene.target)
        && unwatched(game, 1, scene.target))
        .expect("a wall thin enough to stand either side of within a pet's sight")
}
/// Open ground with a clear line between the two and nothing of team 1's
/// watching.
fn open_scene(game: &PetArena) -> Scene {
    let reach = ARENA_RADIUS as i32;
    (-reach..reach).flat_map(|x| (-reach..reach).map(move |z| (x as f32, z as f32)))
        .map(|target| Scene { target, observer: (target.0 + 6.0, target.1),
            spotter: (target.0, target.1 + 2.0) })
        .find(|scene| [scene.target, scene.observer, scene.spotter].iter()
                .all(|at| open_ground(game, *at))
            && unwatched(game, 1, scene.target)
            && crownfall_line_clear(scene.observer, scene.target)
            && crownfall_line_clear(scene.spotter, scene.target))
        .expect("open ground out of sight of team 1's structures")
}
fn enemy_row<'a>(view: &'a Value, index: usize) -> &'a Value {
    &view["players"][index]
}
fn shown(row: &Value) -> bool {
    row["hidden"] != true && row["x"].is_number() && row["hp"].is_number()
}
fn blank(row: &Value) -> bool {
    row["hidden"] == true && row["x"].is_null() && row["z"].is_null() && row["hp"].is_null()
}
fn pet(id: u32, team: u8, at: Point) -> Minion {
    Minion { kind: PetKind::Guard, id, team, lane: 0, x: at.0, z: at.1, hp: 1.0e6, max_hp: 1.0e6,
        attack: 0.0, held: 0.0, aggro: None, chase: None, surged: false, camp: None }
}
fn beacon(team: u8, at: Point) -> Beacon {
    Beacon { id: 1, team, owner: team, x: at.0, z: at.1, left: BEACON_SECONDS,
        hits: BEACON_HITS, planting: 0.0, sees: 0 }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Place { Open, Pile, Wall }
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act { Idle, Attack, Cast }

/// The rule the table states. In the open the observer sees the target.
/// In a snow pile it does not, unless its ally is in the pile or the
/// target gives itself away by attacking or casting. Behind a wall it does
/// not, whatever the target does, unless its ally on the far side does.
fn seen(place: Place, act: Act, spotter_near: bool) -> bool {
    match place {
        Place::Open => true,
        Place::Pile => spotter_near || act != Act::Idle,
        Place::Wall => spotter_near,
    }
}

#[test]
fn what_an_enemy_sees_of_a_champion_in_the_open_in_a_pile_and_behind_a_wall() {
    let mut wrong = Vec::new();
    for place in [Place::Open, Place::Pile, Place::Wall] {
        for act in [Act::Idle, Act::Attack, Act::Cast] {
            for spotter_near in [false, true] {
                let mut game = rink();
                let scene = match place {
                    Place::Open => open_scene(&game),
                    Place::Pile => pile_scene(&game),
                    Place::Wall => wall_scene(&game),
                };
                put(&mut game, TARGET, scene.target);
                put(&mut game, OBSERVER, scene.observer);
                if spotter_near { put(&mut game, SPOTTER, scene.spotter); }
                let span = gap(scene.target, scene.observer);
                let away = ((scene.target.0 - scene.observer.0) / span,
                    (scene.target.1 - scene.observer.1) / span);
                let mut events = Vec::new();
                match act {
                    Act::Idle => {}
                    Act::Attack => {
                        let mut dummy = pet(700, NEUTRAL, step(scene.target, away, 1.5));
                        dummy.lane = NO_LANE;
                        game.minions.push(dummy);
                        game.auto_attack(TARGET, false, &mut events);
                        assert!(!events.is_empty(), "{place:?}: the basic attack went off");
                    }
                    Act::Cast => assert!(game.cast(TARGET, 0, away.0.atan2(away.1), &mut events),
                        "{place:?}: the ability was cast"),
                }
                let expected = seen(place, act, spotter_near);
                let case = format!("{place:?}, {act:?}, {}: the enemy should {}",
                    if spotter_near { "its ally has sight" } else { "alone" },
                    if expected { "see it" } else { "not see it" });
                let mut fail = |what: &str| wrong.push(format!("{case}; {what}"));

                if game.hidden_from(OBSERVER, TARGET) == expected { fail("the rule says otherwise"); }
                let theirs = game.snapshot_for(Some(OBSERVER as u8)).unwrap();
                let row = enemy_row(&theirs, TARGET);
                if expected && !shown(row) { fail("its row is withheld from the enemy's client"); }
                if !expected && !blank(row) { fail("its row reaches the enemy's client"); }
                for own in [TARGET, FRIEND] {
                    let view = game.snapshot_for(Some(own as u8)).unwrap();
                    if !shown(enemy_row(&view, TARGET)) { fail("its own team is not sent it"); }
                }

                let names = |event: &Value| event["seat"] == TARGET;
                let at_it = |event: &Value| match (event["x"].as_f64(), event["z"].as_f64()) {
                    (Some(x), Some(z)) => gap((x as f32, z as f32), scene.target) < 0.6,
                    _ => false,
                };
                let to_enemy = game.events_for_seat(Some(OBSERVER as u8), &events);
                let to_own = game.events_for_seat(Some(FRIEND as u8), &events);
                if !expected {
                    for event in to_enemy.iter().filter(|event| names(event) || at_it(event)) {
                        fail(&format!("the enemy's client is sent {}", event["kind"]));
                    }
                    if theirs["skillshots"].as_array().unwrap().iter().any(names) {
                        fail("the enemy's client is sent its shot");
                    }
                }
                if act != Act::Idle {
                    if expected && !to_enemy.iter().any(names) {
                        fail("the enemy's client is not told what it did");
                    }
                    if !to_own.iter().any(names) { fail("its own team is not told what it did"); }
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{} cases wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Each kind of eye a team has, standing at a point.
#[derive(Clone, Copy, Debug)]
enum Eye { Champion, Pet, Tower, Beacon }
impl Eye {
    const ALL: [Eye; 4] = [Eye::Champion, Eye::Pet, Eye::Tower, Eye::Beacon];
    fn radius(self) -> f32 {
        match self {
            Eye::Champion => CHAMPION_SIGHT,
            Eye::Pet => PET_SIGHT_RADIUS,
            Eye::Tower => STRUCTURE_SIGHT,
            Eye::Beacon => BEACON_SIGHT,
        }
    }
    /// A rink where this is the only thing of team 1's at the point.
    fn at(self, at: Point) -> PetArena {
        let mut game = rink();
        match self {
            Eye::Champion => put(&mut game, OBSERVER, at),
            Eye::Pet => game.minions.push(pet(800, 1, at)),
            Eye::Tower => {
                let tower = game.towers.iter_mut().find(|tower| tower.team == 1).unwrap();
                tower.x = at.0;
                tower.z = at.1;
            }
            Eye::Beacon => game.beacons.push(beacon(1, at)),
        }
        game
    }
}
fn enemy_sees(game: &mut PetArena, at: Point) -> bool {
    put(game, TARGET, at);
    let seen = !game.hidden_from(OBSERVER, TARGET);
    let view = game.snapshot_for(Some(OBSERVER as u8)).unwrap();
    let row = enemy_row(&view, TARGET);
    assert!(if seen { shown(row) } else { blank(row) }, "the client is sent what the rule says");
    assert_eq!(seen, game.point_visible_to_team(1, at.0, at.1));
    seen
}

#[test]
fn a_team_sees_as_far_as_each_of_its_champions_pets_towers_and_beacons_and_its_crown() {
    let scene = open_scene(&rink());
    for eye in Eye::ALL {
        let (inside, outside) = compass().map(|toward| (step(scene.target, toward, eye.radius() - 0.5),
            step(scene.target, toward, eye.radius() + 0.5)))
            .find(|(inside, outside)| {
                let game = eye.at(scene.target);
                [*inside, *outside].iter().all(|at| open_ground(&game, *at)
                    && crownfall_line_clear(scene.target, *at)
                    && (matches!(eye, Eye::Tower) || unwatched(&game, 1, *at)))
            }).expect("a clear line out from the eye");
        let mut game = eye.at(scene.target);
        if matches!(eye, Eye::Tower) {
            for tower in game.towers.iter_mut().filter(|tower| tower.team == 1
                && (tower.x, tower.z) != scene.target) { tower.hp = 0.0; }
        }
        assert!(enemy_sees(&mut game, inside), "{eye:?} sees inside its radius");
        assert!(!enemy_sees(&mut game, outside), "{eye:?} sees nothing past its radius");
    }

    let mut game = rink();
    for tower in game.towers.iter_mut().filter(|tower| tower.team == 1) { tower.hp = 0.0; }
    for index in [OBSERVER, SPOTTER] { put(&mut game, index, scene.target); }
    let crown = CROWN_POS[1];
    let (inside, outside) = compass().map(|toward| (step(crown, toward, STRUCTURE_SIGHT - 0.5),
        step(crown, toward, STRUCTURE_SIGHT + 0.5)))
        .find(|(inside, outside)| [*inside, *outside].iter().all(|at| open_ground(&game, *at)
            && crownfall_line_clear(crown, *at)
            && gap(*at, scene.target) > CHAMPION_SIGHT + 1.0))
        .expect("a clear line out from the Crown");
    assert!(enemy_sees(&mut game, inside), "a Crown sees inside its radius");
    assert!(!enemy_sees(&mut game, outside), "and nothing past it");
}

#[test]
fn a_wall_blocks_the_sight_of_champions_pets_towers_and_beacons() {
    let scene = wall_scene(&rink());
    for eye in Eye::ALL {
        assert!(gap(scene.observer, scene.target) < eye.radius());
        let mut game = eye.at(scene.observer);
        if matches!(eye, Eye::Tower) {
            for tower in game.towers.iter_mut().filter(|tower| tower.team == 1
                && (tower.x, tower.z) != scene.observer) { tower.hp = 0.0; }
        }
        assert!(!enemy_sees(&mut game, scene.target), "{eye:?} sees through a wall");
        let mut game = eye.at(scene.spotter);
        assert!(enemy_sees(&mut game, scene.target), "{eye:?} on the same side of the wall sees");
    }
}

#[test]
fn a_snow_pile_hides_from_outside_and_never_from_inside_or_from_allies() {
    let mut game = rink();
    let scene = pile_scene(&game);
    put(&mut game, TARGET, scene.target);
    put(&mut game, FRIEND, scene.spotter);
    put(&mut game, OBSERVER, scene.observer);
    assert!(game.hidden_from(OBSERVER, TARGET) && game.hidden_from(OBSERVER, FRIEND));
    assert!(!game.hidden_from(FRIEND, TARGET) && !game.hidden_from(TARGET, FRIEND),
        "allies always see each other");
    assert!(!game.hidden_from(TARGET, OBSERVER), "from inside, the open outside is in view");

    let span = gap(scene.observer, scene.target);
    let outward = ((scene.observer.0 - scene.target.0) / span,
        (scene.observer.1 - scene.target.1) / span);
    put(&mut game, OBSERVER, step(scene.target, outward, 1.0));
    assert!(game.pile_at(game.players[OBSERVER].runner.x, game.players[OBSERVER].runner.z)
        .is_some());
    assert!(!game.hidden_from(OBSERVER, TARGET) && !game.hidden_from(OBSERVER, FRIEND),
        "anyone inside the pile sees everyone in it");
    assert!(!game.hidden_from(SPOTTER, TARGET), "and so does the rest of its team");

    put(&mut game, OBSERVER, scene.observer);
    assert!(game.hidden_from(OBSERVER, TARGET));
    put(&mut game, TARGET, step(scene.target, outward, PILE_RADIUS + 0.1));
    assert!(game.pile_at(game.players[TARGET].runner.x, game.players[TARGET].runner.z).is_none());
    assert!(!game.hidden_from(OBSERVER, TARGET), "a step out of the pile and it is seen at once");
    assert!(shown(enemy_row(&game.snapshot_for(Some(OBSERVER as u8)).unwrap(), TARGET)));
}

/// What a client may know of an enemy it cannot see: who it is and the
/// scoreboard, nothing about where it is or how it is doing.
const SCOREBOARD: [&str; 32] = ["seat", "name", "team", "champ", "champion", "skin", "role", "position",
    "level", "takedowns", "deaths", "assists", "last_hits", "respawn", "selected", "bot",
    "hidden", "color", "skill", "left", "connected", "streak", "bounty", "xp_next", "score",
    "stocks", "slot", "pet", "body_width", "absent", "concede", "phantom"];

#[test]
fn a_hidden_champions_row_carries_only_the_scoreboard() {
    let mut game = rink();
    let scene = pile_scene(&game);
    put(&mut game, TARGET, scene.target);
    put(&mut game, OBSERVER, scene.observer);
    let view = game.snapshot_for(Some(OBSERVER as u8)).unwrap();
    let row = enemy_row(&view, TARGET).as_object().unwrap();
    assert_eq!(row["hidden"], true);
    let told = row.iter().filter(|(_, value)| !value.is_null())
        .map(|(key, _)| key.as_str()).filter(|key| !SCOREBOARD.contains(key))
        .collect::<Vec<_>>();
    assert!(told.is_empty(), "sent about an enemy out of sight: {told:?}");
}

#[test]
fn nothing_aimed_at_a_hidden_champion_tells_the_enemy_where_it_is() {
    let mut game = rink();
    let scene = pile_scene(&game);
    put(&mut game, TARGET, scene.target);
    put(&mut game, OBSERVER, scene.observer);
    let span = gap(scene.observer, scene.target);
    let outward = ((scene.observer.0 - scene.target.0) / span,
        (scene.observer.1 - scene.target.1) / span);
    let mut hunter = pet(810, 1, step(scene.target, outward, PILE_RADIUS + 0.3));
    assert!(PILE_RADIUS + 0.3 < PET_LEASH);
    hunter.chase = Some(TARGET as u8);
    game.minions.push(hunter);
    let tower = game.towers.iter().position(|tower| tower.team == 1).unwrap();
    game.towers[tower].target = Some(TowerTarget::Champion(TARGET as u8));
    let mut events = Vec::new();
    game.step_minions(0.1, &mut events);
    assert!(game.hidden_from(OBSERVER, TARGET));
    let bite = |event: &Value| event["kind"] == "pet_minion_attack" && event["victim"] == TARGET;
    assert!(events.iter().any(bite), "the pet is still on the champion it followed in");

    let theirs = game.snapshot_for(Some(OBSERVER as u8)).unwrap();
    assert!(theirs["minions"][0]["target_seat"].is_null(), "the pet's row names its quarry");
    assert!(theirs["towers"][tower]["target_seat"].is_null(), "the tower's row names its target");
    assert!(!game.events_for_seat(Some(OBSERVER as u8), &events).iter().any(bite),
        "the enemy is sent the bite, which carries where the champion stands");
    let own = game.snapshot_for(Some(TARGET as u8)).unwrap();
    assert_eq!(own["minions"][0]["target_seat"], TARGET);
    assert!(game.events_for_seat(Some(TARGET as u8), &events).iter().any(bite));

    game.players[TARGET].effects.apply(Effect::timed(EffectKind::Reveal, 1.0));
    let theirs = game.snapshot_for(Some(OBSERVER as u8)).unwrap();
    assert_eq!(theirs["minions"][0]["target_seat"], TARGET);
    assert_eq!(theirs["towers"][tower]["target_seat"], TARGET);
    assert!(game.events_for_seat(Some(OBSERVER as u8), &events).iter().any(bite));
}

#[test]
fn pings_stay_with_the_team_and_a_knock_out_notice_says_nothing_of_where() {
    let mut game = rink();
    let mut events = Vec::new();
    assert!(game.ping(TARGET, 0, 3.0, 4.0, &mut events));
    assert!(game.events_for_seat(Some(OBSERVER as u8), &events).is_empty());
    assert_eq!(game.events_for_seat(Some(FRIEND as u8), &events).len(), 1);
    assert!(game.snapshot_for(Some(OBSERVER as u8)).unwrap()["pings"].as_array().unwrap()
        .is_empty());
    assert_eq!(game.snapshot_for(Some(FRIEND as u8)).unwrap()["pings"].as_array().unwrap().len(), 1);

    // A champion that falls where the enemy has no sight: the feed says who,
    // and nothing sent to the enemy says where.
    let scene = open_scene(&game);
    put(&mut game, TARGET, scene.target);
    let mut events = Vec::new();
    game.knock_out(TARGET, None, "minion", &mut events);
    let to_enemy = game.events_for_seat(Some(OBSERVER as u8), &events);
    let notice = to_enemy.iter().find(|event| event["kind"] == "crownfall_ko_notice")
        .expect("the knock-out is public");
    assert!(notice["x"].is_null() && notice["z"].is_null());
    assert!(to_enemy.iter().all(|event| event["x"].is_null()),
        "sent with a position: {:?}", to_enemy.iter().map(|event| &event["kind"])
            .collect::<Vec<_>>());
}

#[test]
fn a_pet_and_a_tower_leave_a_champion_behind_a_wall_alone() {
    let mut game = rink();
    let scene = wall_scene(&game);
    put(&mut game, TARGET, scene.target);
    assert!(gap(scene.observer, scene.target) < TOWER_RANGE);
    let tower = game.towers.iter().position(|tower| tower.team == 1).unwrap();
    game.towers[tower].x = scene.observer.0;
    game.towers[tower].z = scene.observer.1;
    let health = game.players[TARGET].hp;
    let mut events = Vec::new();
    for _ in 0..((TOWER_WARNING + 1.0) / 0.01) as usize { game.step_towers(0.01, &mut events); }
    assert_eq!(game.towers[tower].target, None, "a tower does not shoot through a wall");
    assert_eq!(game.players[TARGET].hp, health);
    put(&mut game, TARGET, step(scene.observer, (0.0, 0.0), 0.0));
    let beside = compass().map(|toward| step(scene.observer, toward, 2.0))
        .find(|at| open_ground(&game, *at) && crownfall_line_clear(scene.observer, *at)).unwrap();
    put(&mut game, TARGET, beside);
    for _ in 0..((TOWER_WARNING + 1.0) / 0.01) as usize { game.step_towers(0.01, &mut events); }
    assert_eq!(game.towers[tower].target, Some(TowerTarget::Champion(TARGET as u8)),
        "on its own side of the wall it does");

    let mut game = rink();
    let wall = JUNGLE_WALLS.iter().map(|&(x0, x1, z0, z1)| {
        let middle = ((x0 + x1) * 0.5, (z0 + z1) * 0.5);
        if x1 - x0 < z1 - z0 { ((x0 - 1.0, middle.1), (x1 + 1.0, middle.1)) }
            else { ((middle.0, z0 - 1.0), (middle.0, z1 + 1.0)) }
    }).find(|(a, b)| gap(*a, *b) < PET_AGGRO && open_ground(&game, *a) && open_ground(&game, *b)
        && !crownfall_line_clear(*a, *b));
    // No wall today is thin enough to stand within a pet's reach across it.
    let Some((near, far)) = wall else { return };
    put(&mut game, TARGET, far);
    game.minions.push(pet(820, 1, near));
    let mut events = Vec::new();
    game.step_minions(0.1, &mut events);
    assert_eq!(game.minions[0].chase, None, "a pet does not turn on a champion across a wall");
}

#[test]
fn a_bot_does_not_go_for_a_champion_its_team_cannot_see() {
    for place in [Place::Open, Place::Pile, Place::Wall] {
        let contestants = [Contestant::person(0).on_team(0), Contestant::bot(1, 1.0).on_team(1)];
        let mut game = PetArena::new(1, &contestants, 9);
        game.time = DRAFT + MATCH_HOLD + 40.0;
        game.minion_wave = f32::MAX;
        game.rift = Rift::new(false);
        game.bot_shop_on = false;
        for p in &mut game.players {
            p.champ = VOLTKIT;
            p.selected = true;
            p.shopped = true;
            p.ranks = [1; 4];
            p.points = 0;
            p.hp = p.stats().health;
            p.mana = p.stats().mana;
        }
        game.players[TARGET].hp *= 0.2;
        let scene = match place {
            Place::Open => open_scene(&game),
            Place::Pile => pile_scene(&game),
            Place::Wall => wall_scene(&game),
        };
        put(&mut game, TARGET, scene.target);
        put(&mut game, OBSERVER, scene.observer);
        let goes_for_it = |game: &mut PetArena| (0..90).any(|_| {
            let input = game.bot_input(OBSERVER as u8, 1.0 / 60.0);
            game.time += 1.0 / 60.0;
            input.arena_target == Some(ArenaTarget::Champion { seat: TARGET as u8 })
        });
        if place == Place::Open {
            assert!(!game.hidden_from(OBSERVER, TARGET));
            assert!(goes_for_it(&mut game), "in plain sight the bot goes for a weak enemy");
        } else {
            assert!(game.hidden_from(OBSERVER, TARGET), "{place:?}");
            assert!(!goes_for_it(&mut game), "{place:?}: the bot targets a champion it cannot see");
        }
    }
}

fn pair_of(short: bool, observer: Contestant) -> PetArena {
    let contestants = [Contestant::person(0).on_team(0), observer.on_team(1)];
    let mut game = if short { PetArena::new_short(&contestants, 9) }
        else { PetArena::new(1, &contestants, 9) };
    game.time = DRAFT + MATCH_HOLD + 40.0;
    game.minion_wave = f32::MAX;
    game.rift = Rift::new(false);
    game.bot_shop_on = false;
    for p in &mut game.players {
        p.champ = VOLTKIT;
        p.selected = true;
        p.shopped = true;
        p.ranks = [1; 4];
        p.points = 0;
        p.hp = p.stats().health;
        p.mana = p.stats().mana;
        let hut = HUT_POS[usize::from(p.team)];
        p.runner = Runner::at(hut.0, hut.1);
    }
    game
}

#[test]
fn the_clash_walls_do_not_block_sight_in_rush() {
    for short in [false, true] {
        let mut game = pair_of(short, Contestant::person(1));
        let scene = wall_scene(&game);
        put(&mut game, TARGET, scene.target);
        put(&mut game, OBSERVER, scene.observer);
        assert_eq!(game.hidden_from(OBSERVER, TARGET), !short,
            "short {short}: only a Clash wall hides");
        let view = game.snapshot_for(Some(OBSERVER as u8)).unwrap();
        assert_eq!(shown(enemy_row(&view, TARGET)), short, "short {short}: the client's row");
    }
    // Until a wall rectangle lies across the Rush lane this stands on
    // ground beside the lane, which the rules treat the same.
    let across = JUNGLE_WALLS.iter()
        .filter(|&&(_, _, z0, z1)| z0 < SHORT_HALF_WIDTH && z1 > -SHORT_HALF_WIDTH).count();
    eprintln!("{across} of {} wall rectangles lie across the Rush lane", JUNGLE_WALLS.len());
}

fn shot_from(game: &PetArena, from: Point, at: Point) -> Skillshot {
    let span = gap(from, at);
    Skillshot { id: 1, seen: (0.0, 0.0), owner: TARGET, slot: 0, rank: 1, x: from.0, z: from.1,
        vx: (at.0 - from.0) / span * 9.0, vz: (at.1 - from.1) / span * 9.0,
        remaining: span + 5.0, damage: 50.0, control: None, radius: 0.5, first_champion: true,
        lock: None, born: game.time - 0.3, bobber: None,
        pierce: false, empowered: false, travelled: 0.0, chain_acid: false, chain_smoke: false,
        spell_ice_line: false, bounces: 0, ricocheted: false, deflected: false,
        portal_warped: false, caught_by: None,
        hit_champs: Vec::new(), hit_pets: Vec::new(), hit_spar: false }
}
fn dodges(game: &mut PetArena) -> bool {
    game.bot_dodge(OBSERVER as u8, Input::default()).stick != Stick::default()
}

/// A shot is in a team's sight when the spot it is at is: inside the
/// radius of one of the team's eyes with no wall between. That is the test
/// that decides whether a person on the team is sent the shot.
#[test]
fn a_bot_steps_out_of_a_shot_only_once_its_team_can_see_it() {
    // Coming from beyond its sight.
    let mut game = pair_of(false, Contestant::bot(1, 0.95));
    let far = CHAMPION_SIGHT + 3.0;
    let reach = ARENA_RADIUS as i32;
    let (stand, toward) = (-reach..reach)
        .flat_map(|x| (-reach..reach).map(move |z| (x as f32, z as f32)))
        .flat_map(|stand| compass().map(move |toward| (stand, toward)))
        .find(|(stand, toward)| {
            let from = step(*stand, *toward, far);
            open_ground(&game, *stand) && open_ground(&game, from)
                && crownfall_line_clear(*stand, from)
                && !game.point_visible_to_team(1, from.0, from.1)
                && unwatched(&game, 1, *stand)
        }).expect("a clear line longer than a champion sees");
    put(&mut game, OBSERVER, stand);
    let unseen = step(stand, toward, far);
    game.skillshots.push(shot_from(&game, unseen, stand));
    assert!(!game.point_visible_to_team(1, unseen.0, unseen.1));
    assert!(!dodges(&mut game), "the bot moves for a shot nobody on its team can see yet");
    let seen = step(stand, toward, CHAMPION_SIGHT - 2.0);
    game.skillshots[0] = shot_from(&game, seen, stand);
    assert!(dodges(&mut game), "once it flies into view the bot steps aside");

    // On the far side of a wall, inside its sight radius.
    let mut game = pair_of(false, Contestant::bot(1, 0.95));
    let scene = wall_scene(&game);
    put(&mut game, OBSERVER, scene.observer);
    game.skillshots.push(shot_from(&game, scene.target, scene.observer));
    assert!(!dodges(&mut game), "the bot moves for a shot behind a wall");
    let beside = compass().map(|toward| step(scene.observer, toward, gap(scene.target, scene.observer)))
        .find(|at| open_ground(&game, *at) && crownfall_line_clear(scene.observer, *at)).unwrap();
    game.skillshots[0] = shot_from(&game, beside, scene.observer);
    assert!(dodges(&mut game), "from open ground at the same distance it does");
}

#[test]
fn a_rush_bot_counts_only_the_enemies_its_team_can_see() {
    let contestants = (0..6u8).map(|seat| Contestant::bot(seat, 0.7).on_team(seat % 2))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_short(&contestants, 9);
    game.time = DRAFT + 60.0;
    game.minion_wave = 10_000.0;
    let outer = game.towers.iter().position(|tower| tower.team == 1 && tower.tier == 0).unwrap();
    let tower = (game.towers[outer].x, game.towers[outer].z);
    let toward_red = if tower.0 > 0.0 { 1.0 } else { -1.0 };
    // Blue stands outside the tower's sight and red out of blue's, both
    // near enough to the tower to count.
    let blue_at = (tower.0 - toward_red * (STRUCTURE_SIGHT + 3.0), tower.1);
    let red_at = (blue_at.0 + toward_red * (CHAMPION_SIGHT + 4.0), tower.1);
    assert!(gap(red_at, tower) < 16.0 && (blue_at.0 - tower.0).abs() < 30.0);
    for p in game.players.iter_mut() {
        let at = if p.team == 0 { blue_at } else { red_at };
        p.runner = Runner::at(at.0, at.1);
    }
    let reds = (0..6).filter(|&index| game.players[index].team == 1).collect::<Vec<_>>();
    let blue = (0..6).find(|&index| game.players[index].team == 0).unwrap();
    assert!(reds.iter().all(|&red| game.hidden_from(blue, red)), "red is out of blue's sight");
    assert!(game.hidden_from(reds[0], blue), "and blue out of red's");
    assert_eq!(game.bot_rush_push(0), Some(outer),
        "blue cannot count guards it cannot see, so the tower looks left");
    assert!(!game.bot_rush_alarm(1), "red cannot be alarmed by a push it cannot see");

    for &red in &reds { game.players[red].effects.apply(Effect::timed(EffectKind::Reveal, 5.0)); }
    assert_eq!(game.bot_rush_push(0), None, "seen, three guards hold three off");
    for &red in &reds { game.players[red].effects.clear(); }
    for index in 0..6 {
        if game.players[index].team == 0 {
            game.players[index].effects.apply(Effect::timed(EffectKind::Reveal, 5.0));
        }
    }
    assert!(game.bot_rush_alarm(1), "a push in view raises the alarm");
}

#[test]
fn a_player_can_place_a_beacon_in_draft_practice_and_it_clears_at_match_start() {
    let contestants = [Contestant::person(0).on_team(0), Contestant::bot(1, 0.7).on_team(1)];
    let mut game = PetArena::new(1, &contestants, 9);
    game.players[0].champ = NIGHTLYNX;
    assert!(game.time < DRAFT && !game.players[0].selected);
    assert_eq!(game.players[0].beacon_charges, BEACON_START);
    game.players[0].items[0] = SIGHT_BEACON as u8 + 1;
    game.players[0].beacon_charges = 1;
    let mut events = Vec::new();
    let (px, pz) = (game.players[0].runner.x, game.players[0].runner.z);
    assert!(game.place_beacon(0, px + 3.0, pz, &mut events));
    assert_eq!(game.beacons.len(), 1);
    assert_eq!(game.players[0].beacon_charges, 0);

    // Nightlynx can hop to the practice Beacon with W during draft.
    let (bx, bz) = (game.beacons[0].x, game.beacons[0].z);
    let yaw = (bx - px).atan2(bz - pz);
    game.players[0].aim_reach = (bx - px).hypot(bz - pz);
    assert!(game.begin_cast(0, 1, yaw, &mut events));

    // When draft ends, practice beacons clear and beacon charges restore.
    game.players[0].selected = true;
    game.time = DRAFT - 0.02;
    let empty: Vec<(u8, Input)> = Vec::new();
    game.step(&empty, 0.05, &mut events);
    assert!(game.time >= DRAFT);
    assert!(game.beacons.is_empty());
    assert_eq!(game.players[0].beacon_charges, BEACON_START);
}

#[test]
fn wave_mechanics_do_not_leak_coordinates_or_state_through_fog_of_war() {
    let mut game = rink();
    let scene = pile_scene(&game);
    put(&mut game, TARGET, scene.target);
    put(&mut game, FRIEND, scene.spotter);
    put(&mut game, OBSERVER, scene.observer);

    // Populate Wave 1-6 per-player fields (Clockowl rewind_echo, drag_at, echo_ghost, snowball,
    // death_debt, puppet, mirror_spin, scale, chill_stacks, cd_siphon, prism_mirror) on fogged TARGET.
    game.players[TARGET].champ = CLOCKOWL;
    game.rewind_clock = 10.0;
    game.rewind_history.push(RewindFrame {
        time: 6.0,
        fighters: vec![RewindFighter {
            seat: game.players[TARGET].seat,
            x: scene.target.0,
            z: scene.target.1,
            facing: 0.0,
            hp: 400.0,
            mana: 100.0,
            respawn: 0.0,
            deaths: 0,
            deaths_in_row: 0,
            assists: 0,
            streak: 0,
            earned: 0,
            level: 1,
            xp: 0,
            score: 0,
            effects: Effects::default(),
        }],
        team_score: [0, 0],
        spar: [(0.0, 0.0, 1000.0), (0.0, 0.0, 1000.0)],
    });
    game.players[TARGET].kit.drag_victim = Some((FRIEND, 1.5));
    game.players[TARGET].kit.echo_ghost_pos = Some((scene.target.0, scene.target.1, 0.5));
    game.players[TARGET].kit.echo_replay_left = 1.5;
    game.players[TARGET].kit.death_debt_left = 2.0;
    game.players[TARGET].kit.death_debt_stored = 120.0;
    game.players[TARGET].kit.scale_mult = 0.65;
    game.players[TARGET].kit.scale_left = 3.0;
    game.players[TARGET].kit.chill_stacks = 2;
    game.players[TARGET].kit.chill_left = 2.0;
    game.players[TARGET].kit.puppet_by = Some((OBSERVER, 1.0, 0.0));
    game.players[TARGET].kit.mirror_spin_left = 1.0;
    game.players[TARGET].kit.prism_mirror_left = 2.0;
    game.players[TARGET].kit.siphon_left = 2.0;

    // Populate top-level fate_tethers and duel_realm in fogged space (team 0 only).
    game.fate_tethers.push(FateTether {
        owner: TARGET,
        team: 0,
        a_champ: Some(TARGET),
        a_spar: false,
        b_champ: Some(FRIEND),
        beacon_pos: None,
        max_len: 14.0,
        left: 3.0,
        total: 3.0,
    });
    game.duel_realms.push(DuelRealm {
        owner: TARGET,
        victim: Some(FRIEND),
        spar_team: None,
        center: scene.target,
        radius: 9.0,
        left: 4.0,
    });

    assert!(game.hidden_from(OBSERVER, TARGET));
    let view = game.snapshot_for(Some(OBSERVER as u8)).unwrap();
    let row = enemy_row(&view, TARGET).as_object().unwrap();
    assert_eq!(row["hidden"], true);
    let leaked: Vec<&str> = row
        .iter()
        .filter(|(_, value)| !value.is_null())
        .map(|(key, _)| key.as_str())
        .filter(|key| !SCOREBOARD.contains(key))
        .collect();
    assert!(leaked.is_empty(), "fogged Wave 1-6 fields leaked: {leaked:?}");
    assert!(view["fate_tethers"].as_array().unwrap().is_empty(), "enemy fate_tether leaked in fog");
    assert!(view["duel_realm"].is_null(), "enemy duel_realm leaked in fog");

    // Spectators also must not see fogged fate_tethers or duel_realm.
    let spec = game.snapshot_for(None).unwrap();
    assert!(spec["fate_tethers"].as_array().unwrap().is_empty());
    assert!(spec["duel_realm"].is_null());
}

#[test]
fn hiding_behind_a_bot_lane_bush_blocks_enemy_vision_until_scouted() {
    let contestants = (0..10u8)
        .map(|seat| Contestant::person(seat).on_team(seat / 5))
        .collect::<Vec<_>>();
    let mut game = PetArena::new_summit(&contestants, 42);
    game.time = DRAFT + 60.0;
    game.minion_wave = f32::MAX;
    game.towers.clear();
    for p in &mut game.players {
        p.selected = true;
        // Park everyone else far back at their fountains so only our pair tests vision.
        p.runner = Runner::at(if p.team == 0 { -105.0 } else { 105.0 }, 0.0);
    }
    // Summit bot-lane brush #3 sits at `(19.0 * scale, 49.5 * scale)` with `yaw = 0.0`.
    let (bx, bz, _, _, half_w) = SUMMIT_BRUSH_DRIFTS[3];
    // Blue roamer sneaks low behind the bot-lane brush (+Z south side).
    let roamer_pos = (bx, bz + half_w + 1.8);
    // Red bot laner stands on the lane side (-Z north side), well within CHAMPION_SIGHT (15.5u).
    let laner_pos = (bx, bz - half_w - 2.4);
    assert!(
        (roamer_pos.0 - laner_pos.0).hypot(roamer_pos.1 - laner_pos.1) < CHAMPION_SIGHT,
        "roamer is within raw sight radius"
    );
    assert!(
        game.pile_at(roamer_pos.0, roamer_pos.1).is_none()
            && game.pile_at(laner_pos.0, laner_pos.1).is_none(),
        "both champions stand outside the brush on opposite sides"
    );

    let blue_roamer = 0usize;
    let red_laner = 5usize;
    game.players[blue_roamer].runner = Runner::at(roamer_pos.0, roamer_pos.1);
    game.players[red_laner].runner = Runner::at(laner_pos.0, laner_pos.1);

    assert!(
        game.hidden_from(red_laner, blue_roamer),
        "roamer sneaking behind bot-lane brush must be hidden in fog from enemy on lane side"
    );
    assert!(
        game.hidden_from(blue_roamer, red_laner),
        "brush blocks sight symmetrically in both directions"
    );

    // Stepping INTO the brush lets the laner see right out to the roamer behind it.
    game.players[red_laner].runner = Runner::at(bx, bz);
    assert!(
        !game.hidden_from(red_laner, blue_roamer),
        "standing inside the brush reveals champions behind it"
    );

    // Stepping back out re-hides the roamer, and placing a Sight Beacon inside the brush reveals them again!
    game.players[red_laner].runner = Runner::at(laner_pos.0, laner_pos.1);
    assert!(game.hidden_from(red_laner, blue_roamer));
    game.beacons.push(Beacon {
        id: 99,
        team: 1,
        owner: game.players[red_laner].seat,
        x: bx,
        z: bz,
        left: 60.0,
        hits: 3,
        planting: 0.0,
        sees: 0,
    });
    assert!(
        !game.hidden_from(red_laner, blue_roamer),
        "a ward inside the brush reveals a roamer hiding behind it"
    );
}
