//! What the measurement harnesses need from a match: a report of how it
//! went, and a staged duel between two champions at a chosen level.
use super::*;

/// How one finished or running match went, for the pacing reports.
#[derive(Clone, Debug)]
pub struct MatchReport {
    pub seed: u64,
    /// Seconds since the draft ended.
    pub seconds: f32,
    pub winner: Option<u8>,
    /// The match ran to its clock without a Crown falling.
    pub timed_out: bool,
    pub crown_hp: [f32; 2],
    /// When the first champion went down, and whether a champion was credited.
    pub first_knock_out: Option<(f32, bool)>,
    pub tower_deaths: u32,
    pub tower_kills: Vec<TowerKill>,
    /// Every opening of the Crown Rift.
    pub rifts: Vec<RiftRecord>,
    /// Each team's total gold earned eight minutes in.
    pub gold_at_eight: Option<[u32; 2]>,
    /// A row a minute, a sample per champion in the order of `champions`.
    pub minutes: Vec<Vec<MinuteSample>>,
    pub champions: Vec<ChampionReport>,
    pub portal_duels: Vec<PortalDuel>,
    /// Waits on a portal pad that nobody answered.
    pub portal_lapses: u32,
}
/// One portal duel: when it began being decided, how long it ran, who went
/// and who won (nobody on a draw).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortalDuel {
    pub at: f32,
    pub seconds: f32,
    pub seats: [u8; 2],
    pub winner: Option<u8>,
    /// A strike sent a ball off, as against the platform leaving it.
    pub knocked_off: bool,
}
/// One champion at the end of a minute.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinuteSample {
    pub earned: u32,
    pub level: u8,
    pub finished: u8,
    pub slots: u8,
}
#[derive(Clone, Debug)]
pub struct ChampionReport {
    pub seat: u8,
    pub team: u8,
    pub champion: usize,
    pub position: Option<usize>,
    pub level: u8,
    pub takedowns: i32,
    pub deaths: u16,
    pub assists: u16,
    pub last_hits: u16,
    /// Enemy lane pets that fell within reach of a last hit.
    pub pets_near: u32,
    /// Gold from last hits on lane pets and experience from lane pets.
    pub pet_gold: u32,
    pub pet_xp: u32,
    /// Damage to champions, damage taken, damage to structures, seconds in the Rift circle.
    pub tally: [f32; 4],
    /// Total healing and shielding granted to self and allies.
    pub mended: f32,
    /// Seconds into the match at which levels 6, 11 and 16 were reached.
    pub level_times: [Option<f32>; 3],
    pub earned: u32,
    /// The inventory at the end, as rows of `ITEMS` plus one.
    pub items: [u8; INVENTORY_SLOTS],
    /// Seconds into the match at which each finished item was bought.
    pub finished_at: Vec<f32>,
    /// Health now and at most.
    pub health: (f32, f32),
}

/// One living lane pet, for the lane reports.
#[derive(Clone, Copy, Debug)]
pub struct LanePet {
    pub id: u32,
    pub team: u8,
    pub lane: usize,
    pub kind: PetKind,
    pub x: f32,
    pub z: f32,
    /// Walking on with nothing to fight, as against fighting or sieging.
    pub marching: bool,
}

/// Two champions facing each other in the middle of a lane, with no pets,
/// for measuring how long a fight lasts.
#[derive(Clone, Copy, Debug)]
pub struct DuelSetup {
    pub champions: [usize; 2],
    pub level: u8,
    /// What each champion holds, as rows of `ITEMS`.
    pub items: [&'static [usize]; 2],
    /// How far apart they start.
    pub gap: f32,
    pub ultimates: bool,
    /// Where the first champion stands; the second is `gap` further along x.
    pub at: (f32, f32),
}

/// One champion of a staged fight.
#[derive(Clone, Debug)]
pub struct StagedFighter {
    pub champion: usize,
    pub level: u8,
    /// What it holds, as rows of `ITEMS`.
    pub items: Vec<usize>,
    pub team: u8,
    pub at: (f32, f32),
}

/// What the harness reads of a champion's row and kit, for the tables.
pub fn class_of(champion: usize) -> Class {
    CHAMPION_STATS[champion % CHAMPIONS.len()].class
}

impl PetArena {
    /// For the measuring harness, before the draft ends: the second side
    /// plays the first side's champions, seat for seat.
    pub fn mirror_champions(&mut self) {
        for index in 0..self.players.len() {
            let p = &self.players[index];
            let Some(blue) = self.players.iter().find(|blue| blue.team == 0 && blue.slot == p.slot)
                else { continue };
            if p.team == 0 { continue; }
            let pick = blue.champ;
            let p = &mut self.players[index];
            Self::set_champion(p, pick);
            p.hp = p.stats().health;
            p.mana = p.stats().mana;
        }
    }
    /// Assigns exact champions to Blue (team 0) and Red (team 1) slots before
    /// the draft ends, keeping each seat's assigned position intact.
    pub fn set_team_lineups(&mut self, blue: &[usize], red: &[usize]) {
        for p in &mut self.players {
            let line = if p.team == 0 { blue } else { red };
            if let Some(&pick) = line.get(p.slot) {
                let pick = pick % CHAMPIONS.len();
                Self::set_champion(p, pick);
                p.hp = p.stats().health;
                p.mana = p.stats().mana;
            }
        }
    }
    /// Fast-forwards an all-bot draft to the exact moment the match begins so
    /// batch balance benchmarks don't burn ticks waiting out the draft clock.
    pub fn skip_draft(&mut self) {
        if self.time < DRAFT {
            for p in &mut self.players {
                p.selected = true;
            }
            self.time = DRAFT - 0.02;
        }
    }
    /// Measures how many seconds a champion at `level` with `items` takes to
    /// clear a standard lane wave (3 Guards + 2 Lanterns) using bot combat AI.
    pub fn waveclear_probe(champion: usize, level: u8, items: &[usize], seed: u64) -> f32 {
        let fighter = StagedFighter {
            champion,
            level,
            items: items.to_vec(),
            team: 0,
            at: (-6.0, 0.0),
        };
        let mut game = Self::new_stage(&[fighter], false, seed);
        game.minions.clear();
        for (i, &(dx, dz, kind)) in [
            (-1.2, -1.2, PetKind::Guard),
            (-1.2, 0.0, PetKind::Guard),
            (-1.2, 1.2, PetKind::Guard),
            (1.2, -0.9, PetKind::Lantern),
            (1.2, 0.9, PetKind::Lantern),
        ]
        .iter()
        .enumerate()
        {
            let st = kind.stats();
            game.minions.push(Minion {
                id: 100 + i as u32,
                kind,
                team: 1,
                lane: 1,
                x: dx,
                z: dz,
                hp: st.health,
                max_hp: st.health,
                attack: 1.0e6,
                held: 0.0,
                aggro: None,
                chase: None,
                surged: false,
                camp: None,
            });
        }
        let dt = 1.0 / 30.0;
        let mut events = Vec::new();
        let mut elapsed = 0.0f32;
        while elapsed < 30.0 {
            let alive = game
                .minions
                .iter()
                .filter(|m| m.hp > 0.0 && m.team == 1)
                .count();
            if alive == 0 {
                return elapsed;
            }
            // Keep champion topped up on HP/mana only? No, keep HP so minions don't kill it,
            // leave mana real so mana cost matters!
            game.players[0].hp = game.players[0].stats().health;
            let p = &game.players[0];
            let nearest = game
                .minions
                .iter()
                .filter(|m| m.hp > 0.0 && m.team == 1)
                .min_by(|a, b| {
                    let da = (a.x - p.runner.x).hypot(a.z - p.runner.z);
                    let db = (b.x - p.runner.x).hypot(b.z - p.runner.z);
                    da.total_cmp(&db)
                });
            let mut input = Input::default();
            if let Some(m) = nearest {
                let dx = m.x - p.runner.x;
                let dz = m.z - p.runner.z;
                let dist = dx.hypot(dz).max(0.01);
                let reach = game.attack_range(0);
                input.yaw = dx.atan2(dz);
                input.arena_target = Some(ArenaTarget::Minion { id: m.id });
                if dist > reach * 0.85 {
                    input.stick = Stick {
                        x: dx / dist,
                        z: dz / dist,
                    };
                }
                // Cast basic AoE/damage abilities on cooldown against the wave cluster
                let (mut sum_x, mut sum_z, mut cnt) = (0.0f32, 0.0f32, 0.0f32);
                for alive_m in game.minions.iter().filter(|mm| mm.hp > 0.0 && mm.team == 1) {
                    sum_x += alive_m.x;
                    sum_z += alive_m.z;
                    cnt += 1.0;
                }
                let (cx, cz) = if cnt > 0.0 { (sum_x / cnt, sum_z / cnt) } else { (m.x, m.z) };
                let (cdx, cdz) = (cx - p.runner.x, cz - p.runner.z);
                let cdist = cdx.hypot(cdz).max(0.01);
                let mut cast_slot = None;
                for slot in 0..3usize {
                    let spec = ability_spec(p.champ, slot);
                    let is_dash = matches!(spec.shape, Shape::Dash | Shape::Blink | Shape::Leap);
                    if is_dash && cdist <= reach * 1.4 {
                        continue;
                    }
                    let eff_range = if spec.blast > 0.0 && matches!(spec.shape, Shape::Own) {
                        spec.blast * 0.9
                    } else {
                        spec.range.max(reach) * 0.92
                    };
                    if p.ranks[slot] > 0
                        && p.cooldown[slot] <= 0.0
                        && p.mana >= spec.mana_at(p.ranks[slot])
                        && (spec.damage[0] > 0.0 || spec.power[0] > 0.0)
                        && cdist <= eff_range
                    {
                        cast_slot = Some((slot, cdx.atan2(cdz), cdist));
                        break;
                    }
                }
                if let Some((slot, yaw, aim_r)) = cast_slot {
                    game.players[0].aim_reach = aim_r;
                    game.cast(0, slot, yaw, &mut events);
                }
            }
            game.step(&[(0, input)], dt, &mut events);
            events.clear();
            elapsed += dt;
        }
        elapsed
    }
    /// Tests whether `support` can keep Carry (`Voltkit`) alive through `assassin`'s full burst
    /// at level 11 with 2 finished items + boots. Returns `(survived, min_carry_hp_share)`.
    pub fn support_save_probe(assassin: usize, support: usize, seed: u64) -> (bool, f64) {
        let a_build = recommended_build(assassin, Some(3));
        let c_build = recommended_build(5, Some(1));
        let s_build = recommended_build(support, Some(2));
        let fighters = [
            StagedFighter {
                champion: assassin,
                level: 11,
                items: vec![a_build.boots, a_build.core[0], a_build.core[1]],
                team: 0,
                at: (0.0, 0.0),
            },
            StagedFighter {
                champion: 5, // Voltkit Carry
                level: 11,
                items: vec![c_build.boots, c_build.core[0], c_build.core[1]],
                team: 1,
                at: (3.2, 0.0),
            },
            StagedFighter {
                champion: support,
                level: 11,
                items: vec![s_build.boots, s_build.core[0], s_build.core[1]],
                team: 1,
                at: (5.2, 1.4),
            },
        ];
        let mut game = Self::new_stage(&fighters, true, seed);
        let carry_max = game.staged_stats(1).unwrap().0.health;
        let dt = 1.0 / 30.0;
        let mut events = Vec::new();
        let mut min_hp = carry_max;
        let mut survived = true;
        for _ in 0..(4.5 / dt) as usize {
            let a_in = game.focus_input(0, Some(1), true);
            let c_in = game.focus_input(1, Some(0), true);
            // Support peels assassin AND proactively casts defensive heal/shield spells onto Carry
            let s_in = game.focus_input(2, Some(0), true);
            let carry_hp = game.players[1].hp;
            if carry_hp < carry_max * 0.92 {
                let (sx, sz) = (game.players[2].runner.x, game.players[2].runner.z);
                let (cx, cz) = (game.players[1].runner.x, game.players[1].runner.z);
                let yaw_carry = (cx - sx).atan2(cz - sz);
                for slot in [1usize, 3, 2] {
                    let spec = ability_spec(support, slot);
                    if game.players[2].ranks[slot] > 0
                        && game.players[2].cooldown[slot] <= 0.0
                        && game.players[2].mana >= spec.mana_at(game.players[2].ranks[slot])
                        && (spec.heal[0] > 0.0 || spec.shield[0] > 0.0)
                    {
                        game.cast(2, slot, yaw_carry, &mut events);
                    }
                }
            }
            game.step(&[(0, a_in), (1, c_in), (2, s_in)], dt, &mut events);
            if events
                .iter()
                .any(|e| e["kind"] == "pet_arena_ko" && e["victim"] == 1)
            {
                survived = false;
                min_hp = 0.0;
                break;
            }
            let hp = game.staged_stats(1).map_or(0.0, |(_, hp)| hp);
            min_hp = min_hp.min(hp);
            events.clear();
        }
        (survived, (min_hp / carry_max) as f64)
    }
    pub fn report(&self) -> MatchReport {
        let winner = self.result.as_ref().and_then(|groups| (groups.len() > 1).then(|| groups[0]
            .first().and_then(|seat| self.players.iter().find(|p| p.seat == *seat))
            .map(|p| p.team)).flatten());
        MatchReport {
            seed: self.seed,
            seconds: self.time - DRAFT,
            winner,
            timed_out: self.result.is_some() && self.crown_hp.iter().all(|hp| *hp > 0.0),
            crown_hp: self.crown_hp,
            first_knock_out: self.first_knock_out,
            tower_deaths: self.tower_deaths,
            tower_kills: self.tower_kills.clone(),
            rifts: self.rift.records.clone(),
            gold_at_eight: self.gold_at_eight,
            minutes: self.minutes.clone(),
            portal_duels: self.portal_duels.clone(),
            portal_lapses: self.portal_lapses,
            champions: self.players.iter().map(|p| ChampionReport {
                seat: p.seat, team: p.team, champion: p.champ, position: p.position,
                level: p.level, takedowns: p.score, deaths: p.deaths, assists: p.assists,
                last_hits: p.last_hits, pets_near: p.tally.pets_near,
                pet_gold: p.tally.pet_gold, pet_xp: p.tally.pet_xp,
                tally: [p.tally.dealt_physical + p.tally.dealt_magic, p.tally.taken,
                    p.tally.structures, p.tally.rift_seconds],
                mended: p.tally.mended,
                level_times: p.level_times,
                earned: p.earned, items: p.items, finished_at: p.finished_at.clone(),
                health: (p.hp.max(0.0), p.stats().health),
            }).collect(),
        }
    }
    /// Every living lane pet.
    pub fn lane_pets(&self) -> Vec<LanePet> {
        self.minions.iter().filter(|m| m.hp > 0.0 && m.camp.is_none() && m.team < 2)
            .map(|m| LanePet { id: m.id, team: m.team, lane: m.lane, kind: m.kind, x: m.x, z: m.z,
                marching: m.attack < 0.0 && m.chase.is_none() })
            .collect()
    }
    /// Seconds since the draft ended.
    pub fn match_seconds(&self) -> f32 {
        self.time - DRAFT
    }
    /// What a champion in a staged duel does this tick: it walks into
    /// reach, attacks and uses its kit the way a bot does, and never runs.
    pub fn duel_input(&self, seat: u8, ultimates: bool) -> Input {
        self.focus_input(seat, None, ultimates)
    }
    /// `duel_input` on the enemy in seat `on` while it is in play, and on
    /// the nearest enemy otherwise.
    pub fn focus_input(&self, seat: u8, on: Option<u8>, ultimates: bool) -> Input {
        let Some(index) = self.players.iter().position(|p| p.seat == seat) else {
            return Input::default();
        };
        let p = &self.players[index];
        let enemies = || self.players.iter().filter(|other| other.team != p.team && other.in_play());
        let Some(enemy) = enemies().find(|other| Some(other.seat) == on)
            .or_else(|| enemies().min_by(|a, b| distance(p, a).total_cmp(&distance(p, b)))) else {
            return Input::default();
        };
        let (dx, dz) = (enemy.runner.x - p.runner.x, enemy.runner.z - p.runner.z);
        let gap = dx.hypot(dz).max(0.01);
        let input = Input {
            stick: if gap > self.attack_range(index) * 0.85 { Stick { x: dx / gap, z: dz / gap } }
                else { Stick::default() },
            yaw: dx.atan2(dz),
            arena_target: Some(ArenaTarget::Champion { seat: enemy.seat }),
            ..Input::default()
        };
        let mut input = self.bot_kit(seat, input);
        if !ultimates { input.press = None; }
        input
    }
    /// A staged duel. Both seats are bots to the rules, so whatever drives
    /// the match passes each seat's input every tick.
    pub fn new_duel(setup: DuelSetup, seed: u64) -> Self {
        let fighter = |index: usize| StagedFighter {
            champion: setup.champions[index], level: setup.level,
            items: setup.items[index].to_vec(), team: index as u8,
            at: (setup.at.0 + if index == 0 { 0.0 } else { setup.gap }, setup.at.1),
        };
        Self::new_stage(&[fighter(0), fighter(1)], setup.ultimates, seed)
    }
    /// Any number of champions placed by hand, each with its own level and
    /// items, with no pets and no Rift. Seats follow the order given.
    pub fn new_stage(fighters: &[StagedFighter], ultimates: bool, seed: u64) -> Self {
        let contestants = fighters.iter().enumerate()
            .map(|(seat, fighter)| Contestant::bot(seat as u8, 1.0).on_team(fighter.team))
            .collect::<Vec<_>>();
        let mut game = Self::new(1, &contestants, seed);
        game.time = DRAFT + MATCH_HOLD;
        game.minion_wave = f32::MAX;
        game.rift = Rift::new(false);
        game.bot_shop_on = false;
        for (p, fighter) in game.players.iter_mut().zip(fighters) {
            p.champ = fighter.champion % CHAMPIONS.len();
            p.role = CHAMPION_ROLE[p.champ];
            p.selected = true;
            p.level = fighter.level.clamp(1, MAX_LEVEL);
            p.points = p.level;
            p.ranks = [0; 4];
            Self::spend_bot_point(p);
            if !ultimates { p.ranks[3] = 0; }
            p.shopped = true;
            p.grant(&fighter.items);
            p.hp = p.stats().health;
            p.mana = p.stats().mana;
            p.runner = Runner::at(fighter.at.0, fighter.at.1).with_width(p.width);
            p.facing = if fighter.team == 0 { std::f32::consts::FRAC_PI_2 }
                else { -std::f32::consts::FRAC_PI_2 };
        }
        game
    }
    /// A staged champion's totals with what it holds, and its health now.
    pub fn staged_stats(&self, seat: u8) -> Option<(Stats, f32)> {
        self.players.iter().find(|p| p.seat == seat).map(|p| (p.stats(), p.hp))
    }
    /// The ranks a staged champion holds: its level's points spent in the order a bot spends them.
    pub fn staged_ranks(&self, seat: u8) -> Option<[u8; 4]> {
        self.players.iter().find(|p| p.seat == seat).map(|p| p.ranks)
    }
    /// Open flat 5v5 teamfight arena (zero walls, zero towers, zero minions, zero Rift)
    /// for pure multi-level champion teamfight balance simulation.
    pub fn new_teamfight_stage(fighters: &[StagedFighter], ultimates: bool, seed: u64) -> Self {
        let contestants = fighters
            .iter()
            .enumerate()
            .map(|(seat, fighter)| Contestant::bot(seat as u8, 1.0).on_team(fighter.team))
            .collect::<Vec<_>>();
        let side = (fighters.len() / 2).max(1);
        let mut game = Self::build_map(1, MapKind::Rush, Some(side), &contestants, &[], seed);
        game.time = DRAFT + MATCH_HOLD;
        game.minion_wave = f32::MAX;
        game.rift = Rift::new(false);
        game.party_contests = false;
        game.bot_shop_on = false;
        game.towers.clear();
        game.camps.clear();
        let layout = game.layout();
        game.paths = Self::build_paths_for_layout(layout, &[]);
        for (p, fighter) in game.players.iter_mut().zip(fighters) {
            p.champ = fighter.champion % CHAMPIONS.len();
            p.role = CHAMPION_ROLE[p.champ];
            p.selected = true;
            p.level = fighter.level.clamp(1, MAX_LEVEL);
            p.points = p.level;
            p.ranks = [0; 4];
            Self::spend_bot_point(p);
            if !ultimates {
                p.ranks[3] = 0;
            }
            p.shopped = true;
            p.grant(&fighter.items);
            p.hp = p.stats().health;
            p.mana = p.stats().mana;
            p.runner = Runner::at(fighter.at.0, fighter.at.1).with_width(p.width);
            p.facing = if fighter.team == 0 {
                std::f32::consts::FRAC_PI_2
            } else {
                -std::f32::consts::FRAC_PI_2
            };
        }
        game
    }
    /// Role-aware 5v5 teamfight bot input: picks class-appropriate priority targets,
    /// kites gently on ranged carries/casters when dove, and delegates full ability
    /// & support casting to `bot_kit`.
    pub fn teamfight_input(&self, seat: u8, ultimates: bool) -> Input {
        let Some(index) = self.players.iter().position(|p| p.seat == seat) else {
            return Input::default();
        };
        let p = &self.players[index];
        if !p.in_play() {
            return Input::default();
        }
        let class = CHAMPION_STATS[p.champ % CHAMPIONS.len()].class;
        let reach = self.attack_range(index);
        let enemies: Vec<&Fighter> = self
            .players
            .iter()
            .filter(|other| other.team != p.team && other.in_play())
            .collect();
        if enemies.is_empty() {
            return Input::default();
        }
        // Score enemy priority by class:
        // - Assassins hunt squishy Carries/Casters/Supports & low-HP targets.
        // - Carries/Casters/Control hit highest-value target safely within reach (or nearest threat).
        // - Frontline/Skirmishers crash into nearest or squishy targets.
        // - Supports peel nearest diver threatening their backline.
        let enemy = enemies
            .iter()
            .copied()
            .min_by(|a, b| {
                let score = |e: &Fighter| -> f32 {
                    let d = distance(p, e);
                    let hp_frac = e.hp / e.stats().health.max(1.0);
                    let e_class = CHAMPION_STATS[e.champ % CHAMPIONS.len()].class;
                    let squishy = matches!(
                        e_class,
                        Class::Carry | Class::Caster | Class::Control | Class::Support
                    );
                    match class {
                        Class::Assassin => {
                            d * 0.65 + hp_frac * 9.0 + if squishy { -5.5 } else { 2.0 }
                        }
                        Class::Carry | Class::Caster | Class::Control => {
                            let out_of_range = (d - reach).max(0.0) * 2.2;
                            out_of_range + d * 0.45 + hp_frac * 5.0 + if squishy { -2.2 } else { 0.0 }
                        }
                        Class::Support => d * 0.8 + hp_frac * 4.0,
                        Class::Frontline | Class::Skirmisher => {
                            d * 0.75 + hp_frac * 5.5 + if squishy { -2.5 } else { 0.0 }
                        }
                    }
                };
                score(a).total_cmp(&score(b))
            })
            .unwrap();
        let (dx, dz) = (enemy.runner.x - p.runner.x, enemy.runner.z - p.runner.z);
        let gap = dx.hypot(dz).max(0.01);
        let ranged = reach >= 6.0;
        // Ranged carries/casters/supports kite smoothly when an enemy closes into melee range.
        let nearest_gap = enemies
            .iter()
            .map(|e| distance(p, e))
            .fold(f32::INFINITY, f32::min);
        let stick = if ranged && nearest_gap < reach * 0.46 && p.auto_cd > 0.08 {
            let threat = enemies
                .iter()
                .copied()
                .min_by(|a, b| distance(p, a).total_cmp(&distance(p, b)))
                .unwrap();
            let (tx, tz) = (p.runner.x - threat.runner.x, p.runner.z - threat.runner.z);
            let tlen = tx.hypot(tz).max(0.01);
            Stick { x: tx / tlen, z: tz / tlen }
        } else if gap > reach * 0.86 {
            Stick { x: dx / gap, z: dz / gap }
        } else {
            Stick::default()
        };
        let input = Input {
            stick,
            yaw: dx.atan2(dz),
            arena_target: Some(ArenaTarget::Champion { seat: enemy.seat }),
            ..Input::default()
        };
        let mut input = self.bot_kit(seat, input);
        if !ultimates {
            input.press = None;
        }
        input
    }
}
