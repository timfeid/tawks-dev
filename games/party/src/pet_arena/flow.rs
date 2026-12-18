//! Everything around the match: the draft's rules, pings, pauses, people
//! leaving and coming back, conceding, and the summary at the end.
use super::*;

/// Conceding opens this long after the draft, in a Clash and in a Rush.
pub const CONCEDE_OPENS_CLASH: f32 = 360.0;
pub const CONCEDE_OPENS_MERCY: f32 = 240.0;
pub const CONCEDE_OPENS_RUSH: f32 = 90.0;
pub const CONCEDE_OPENS_DUEL: f32 = 180.0;
pub const MERCY_GOLD_DEFICIT: u32 = 3500;
pub const MERCY_TOWER_DEFICIT: usize = 3;
/// The draft ends this long after the last person confirms.
pub const DRAFT_SETTLE: f32 = 3.0;
pub const DRAFT_MINIMUM: f32 = 8.0;
/// Bots settle their picks this long before the draft runs out.
pub const DRAFT_BOT_LOCK: f32 = 10.0;
pub const PING_SECONDS: f32 = 4.0;
/// At most this many pings in `PING_WINDOW` seconds from one seat.
pub const PING_LIMIT: usize = 3;
pub const PING_WINDOW: f32 = 5.0;
pub const PING_KINDS: [&str; 5] = ["look", "on_my_way", "help", "fall_back", "missing"];
/// A bot says where it is going no more often than this.
const BOT_PING_GAP: f32 = 20.0;
pub const PAUSES_PER_TEAM: u8 = 2;
pub const PAUSE_SECONDS: f32 = 60.0;
/// Only the person who paused may resume before this much of it has passed.
pub const PAUSE_HOLD: f32 = 10.0;
pub const RESUME_COUNTDOWN: f32 = 3.0;
/// A team with nobody at the keys plays on with bots this long, then gives up.
pub const TEAM_EMPTY_SECONDS: f32 = 60.0;
pub const BACK_IN_CONTROL_SECONDS: f32 = 3.0;
pub const GOLD_SAMPLE_SECONDS: f32 = 15.0;
/// Damage this long after the last counts as the same fight.
const FIGHT_GAP: f32 = 8.0;
/// Trailing by this much team gold and winning earns the Comeback award.
pub const COMEBACK_GOLD: u32 = 2500;
/// The Sharp Eye award needs this many pets to have fallen near the champion.
const SHARP_EYE_MINIMUM: u32 = 20;
/// The share of the Crown the champion who broke it must have dealt to be
/// its Crownbreaker without dealing the most.
pub const CROWNBREAKER_SHARE: f32 = 0.15;
const UNTOUCHED_MINIMUM: i32 = 5;

/// What a seat did over the match, for the summary and the awards.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Tally {
    pub(super) dealt_physical: f32,
    pub(super) dealt_magic: f32,
    pub(super) taken: f32,
    /// Damage taken in the fight still going on, and in fights lived through.
    fight: f32,
    survived: f32,
    last_at: f32,
    pub(super) mended: f32,
    pub(super) structures: f32,
    /// Damage to the enemy Crown, and whether this champion broke it.
    pub(super) crown: f32,
    pub(super) broke_crown: bool,
    pub(super) rift_seconds: f32,
    pub(super) spotted: u16,
    pub(super) bounty: u32,
    /// Enemy lane pets that fell within reach of a last hit.
    pub(super) pets_near: u32,
    /// Gold from last hits on lane pets, and experience from lane pets.
    pub(super) pet_gold: u32,
    pub(super) pet_xp: u32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Ping {
    id: u32,
    seat: u8,
    team: u8,
    kind: u8,
    x: f32,
    z: f32,
    left: f32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Pause {
    seat: u8,
    team: u8,
    elapsed: f32,
    /// Seconds left of the countdown back into play, once someone resumes.
    resuming: Option<f32>,
}

/// The match-flow state of a match.
#[derive(Clone, Debug)]
pub(super) struct Flow {
    pings: Vec<Ping>,
    next_ping: u32,
    pause: Option<Pause>,
    pauses_left: [u8; 2],
    /// When every person had confirmed, while that still holds.
    confirmed_at: Option<f32>,
    pub(super) bots_locked: bool,
    empty_since: [Option<f32>; 2],
    pub(super) ended_by: &'static str,
    gold_samples: Vec<[u32; 2]>,
    /// Each champion's gold earned at the same steps, in `players` order (the
    /// summary's rows are in that order too).
    seat_gold: Vec<Vec<u32>>,
    /// Per-champion time-series sampled alongside `seat_gold` for the post-match
    /// graph toggles (champion damage dealt, damage taken, farm/CS, and level).
    seat_damage: Vec<Vec<u32>>,
    seat_taken: Vec<Vec<u32>>,
    seat_cs: Vec<Vec<u32>>,
    seat_level: Vec<Vec<u32>>,
    /// What bots said while deciding, sent with the next tick's events.
    pub(super) said: Vec<Value>,
    /// Set when a match room runs the draft in place of the clock.
    pub(super) room: Option<super::seats::RoomFlow>,
}
impl Default for Flow {
    fn default() -> Self {
        Self { pings: Vec::new(), next_ping: 1, pause: None, pauses_left: [PAUSES_PER_TEAM; 2],
            confirmed_at: None, bots_locked: false, empty_since: [None; 2], ended_by: "crown",
            gold_samples: Vec::new(), seat_gold: Vec::new(), seat_damage: Vec::new(),
            seat_taken: Vec::new(), seat_cs: Vec::new(), seat_level: Vec::new(),
            said: Vec::new(), room: None }
    }
}

/// What a draft's team is short of: a Frontline, a Carry, a Support.
fn lacking(champions: &[usize]) -> Vec<Class> {
    [Class::Frontline, Class::Carry, Class::Support].into_iter()
        .filter(|class| !champions.iter().any(|champion| class_of(*champion) == *class))
        .collect()
}
/// The seat a class is at home in.
fn class_position(class: Class) -> usize {
    match class { Class::Frontline => 0, Class::Carry => 1, _ => 2 }
}

impl Fighter {
    /// A bot is playing this person's seat while they are away.
    pub(super) fn absent(&self) -> bool {
        !self.is_bot && self.away
    }
}

impl PetArena {
    pub(super) fn mercy_concede_eligible(&self, team: u8) -> bool {
        if team >= 2 { return false; }
        let has_away = self.players.iter()
            .any(|p| p.team == team && (p.absent() || p.seating.left_by.is_some()));
        let (gold_deficit, tower_deficit) = self.team_deficits(team);
        has_away || (gold_deficit >= MERCY_GOLD_DEFICIT && tower_deficit >= MERCY_TOWER_DEFICIT)
    }
    pub(super) fn concede_opens_for(&self, team: u8) -> f32 {
        DRAFT + if self.duel() {
            CONCEDE_OPENS_DUEL
        } else if self.short {
            CONCEDE_OPENS_RUSH
        } else if self.mercy_concede_eligible(team) {
            CONCEDE_OPENS_MERCY
        } else {
            CONCEDE_OPENS_CLASH
        }
    }
    pub(super) fn concede_opens(&self) -> f32 {
        self.concede_opens_for(0).min(self.concede_opens_for(1))
    }
    pub(super) fn paused(&self) -> bool {
        self.flow.pause.is_some()
    }
    /// A person may not confirm a champion another person on their team
    /// already holds.
    pub(super) fn draft_taken(&self, index: usize, champion: usize) -> bool {
        let p = &self.players[index];
        self.players.iter().enumerate().any(|(other, mate)| other != index && mate.team == p.team
            && !mate.is_bot && mate.selected && mate.champ == champion)
    }
    /// Confirms a person's pick, or tells them a team mate has it.
    pub(super) fn draft_confirm(&mut self, index: usize, champion: usize, events: &mut Vec<Value>) -> bool {
        if self.players[index].is_bot {
            let seed = self.seed;
            self.switch_champion(index, champion);
            let p = &mut self.players[index];
            p.spells = bot_spells_for(p.position, p.role, p.champ, seed, p.slot as u8);
            p.selected = true;
            return true;
        }
        // In a match room a bot minding a dropped person's seat locks nothing
        // for them before the start.
        if self.flow.room.is_some() && self.players[index].away { return false; }
        // Ranked Ban Phase must finish before players lock in picks.
        if self.ban_phase_active() { return false; }
        if self.is_champion_banned(champion) {
            let p = &self.players[index];
            events.push(json!({"kind":"crownfall_draft_banned","seat":p.seat,"team":p.team,
                "champ":champion}));
            return false;
        }
        if self.players[index].unlocked.as_ref().is_some_and(|list| !list.contains(&champion)) {
            self.players[index].selected = false;
            return false;
        }
        if self.draft_taken(index, champion) {
            let p = &self.players[index];
            events.push(json!({"kind":"crownfall_draft_taken","seat":p.seat,"team":p.team,
                "champ":champion}));
            return false;
        }
        self.switch_champion(index, champion);
        let p = &mut self.players[index];
        p.selected = true;
        p.seating.suggested = None;
        true
    }
    /// Two people asking for one champion on the same tick: the lower seat
    /// keeps it and the other is told.
    pub(super) fn draft_same_tick(&mut self, events: &mut Vec<Value>) {
        let asks = self.players.iter().enumerate().filter(|(_, p)| !p.is_bot && !p.selected)
            .filter_map(|(index, p)| match p.orders.command {
                Some(ArenaCommand::DraftConfirm { champion }) => Some((index, p.team, p.seat, champion)),
                _ => None,
            }).collect::<Vec<_>>();
        for &(index, team, seat, champion) in &asks {
            if asks.iter().any(|other| other.1 == team && other.3 == champion && other.2 < seat) {
                self.players[index].orders.command = None;
                events.push(json!({"kind":"crownfall_draft_taken","seat":seat,"team":team,
                    "champ":champion}));
            }
        }
    }
    /// A person who takes a confirm back starts over with their opening gold.
    pub(super) fn draft_unconfirm(p: &mut Fighter, start_gold: u16, free_boots: bool) {
        p.selected = false;
        if p.shopped {
            p.items = [0; INVENTORY_SLOTS];
            p.flasks = 0;
            p.mana_vials = 0;
            p.mana_vial_left = 0.0;
            p.elixir = None;
            p.elixir_left = 0.0;
            p.item_cds = [0.0; INVENTORY_SLOTS];
            p.undo = None;
            p.shopped = false;
            p.gold = start_gold;
            if free_boots {
                p.grant(&[TRAIL_BOOTS]);
            } else {
                p.refit();
            }
        }
    }
    /// Resets ability, spell, and passive cooldowns plus health/mana while practicing in draft.
    pub(super) fn practice_reset(p: &mut Fighter) {
        p.cooldown = [0.0; 4];
        p.kit.alt_cooldown = [0.0; 3];
        p.spell_cd = [0.0; 2];
        p.item_cds = [0.0; INVENTORY_SLOTS];
        p.kit.pods_used = 0;
        p.kit.pod_timer = 0.0;
        p.kit.claw_cd = 0.0;
        p.kit.mucus_cd = 0.0;
        p.kit.carapace_cd = 0.0;
        p.kit.veil_reset_cd = 0.0;
        p.kit.ambush_cd = 0.0;
        p.kit.shrine_bell_cd = 0.0;
        p.kit.timber_cd = 0.0;
        p.kit.frost_q_used = 0;
        p.kit.frost_q_timer = 0.0;
        p.kit.portal_cd = 0.0;
        p.kit.pad_cd = 0.0;
        p.kit.mimic_slot = None;
        p.kit.mirror_spin_left = 0.0;
        p.kit.puff_mg_left = 0.0;
        p.kit.boiler_fuse_left = 0.0;
        p.kit.boiler_fuse_raw = 0.0;
        p.kit.abyssal_grab_left = 0.0;
        p.kit.abyssal_grab_victims.clear();
        p.kit.abyssal_grab_spar = false;
        p.kit.puff_overheat_left = 0.0;
        p.kit.puff_e_spin_left = 0.0;
        p.kit.fling_arc_left = 0.0;
        p.kit.shadow_e_recast = 0.0;
        p.kit.shadow_w_cd = 0.0;
        p.kit.shadow_w_swapped = false;
        p.kit.echo_replay_left = 0.0;
        p.kit.prism_mirror_left = 0.0;
        p.kit.scale_left = 0.0;
        p.kit.scale_mult = 0.0;
        p.kit.death_debt_left = 0.0;
        p.kit.death_debt_stored = 0.0;
        p.kit.siphon_left = 0.0;
        let stats = p.stats();
        p.hp = stats.health;
        p.mana = stats.mana;
    }
    /// What each team would be short of if the draft ended now.
    fn draft_lacks(&self) -> [Vec<&'static str>; 2] {
        if self.duel() { return [Vec::new(), Vec::new()]; }
        [0u8, 1].map(|team| {
            let picks = self.players.iter().filter(|p| p.team == team)
                .map(|p| p.champ).collect::<Vec<_>>();
            lacking(&picks).into_iter().filter(|class| *class != Class::Support)
                .map(Class::name).collect()
        })
    }
    /// Bots on a team with people on it settle late: they give up a champion
    /// a person holds and fill what the team lacks, a Frontline first, then
    /// a Carry, then a Support.
    pub(super) fn lock_bot_picks(&mut self, events: &mut Vec<Value>) {
        // In solo-vs-bot 1v1 Crown Duel, match the opponent bot to a champion
        // sharing the player's primary role (main vs main or main vs secondary flex).
        if self.duel() {
            if let (Some(human), Some(bot)) = (
                self.players.iter().position(|p| !p.is_bot),
                self.players.iter().position(|p| p.is_bot),
            ) {
                let h_champ = self.players[human].champ % CHAMPIONS.len();
                let h_pri = champion_positions(h_champ)[0];
                let pool: Vec<usize> = (0..CHAMPIONS.len())
                    .filter(|&c| {
                        c != h_champ && !self.is_champion_banned(c) && {
                            let [bp, bs] = champion_positions(c);
                            bp == h_pri || bs == h_pri
                        }
                    })
                    .collect();
                if !pool.is_empty() {
                    let mut mix = self.seed.wrapping_add((h_champ as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
                    mix = (mix ^ mix >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                    mix ^= mix >> 31;
                    let pick = pool[(mix as usize) % pool.len()];
                    let p = &mut self.players[bot];
                    if p.champ != pick {
                        let team = p.team;
                        Self::set_champion(p, pick);
                        p.hp = p.stats().health;
                        p.mana = p.stats().mana;
                        events.push(json!({"kind":"crownfall_bot_pick","seat":p.seat,"team":team,
                            "champion":pick,"role":p.role}));
                    }
                }
            }
            return;
        }
        for team in 0..2u8 {
            let people = self.players.iter().filter(|p| p.team == team && !p.is_bot)
                .map(|p| p.champ).collect::<Vec<_>>();
            if people.is_empty() { continue; }
            let mut taken = people.clone();
            let mut bots = (0..self.players.len())
                .filter(|&index| self.players[index].team == team && self.players[index].is_bot)
                .collect::<Vec<_>>();
            let mut picks: Vec<(usize, usize)> = Vec::new();
            for class in lacking(&people) {
                // A bot whose own draw already covers the class keeps it.
                if let Some(at) = bots.iter().position(|&bot| class_of(self.players[bot].champ)
                    == class && !taken.contains(&self.players[bot].champ)
                    && !self.is_champion_banned(self.players[bot].champ)) {
                    taken.push(self.players[bots.remove(at)].champ);
                    continue;
                }
                let home = class_position(class);
                let Some(at) = bots.iter().position(|&bot| self.players[bot].position == Some(home))
                    .or((!bots.is_empty()).then_some(0)) else { break };
                let bot = bots.remove(at);
                let position = self.players[bot].position;
                let options = (0..CHAMPIONS.len()).filter(|champion| class_of(*champion) == class
                    && !taken.contains(champion) && !self.is_champion_banned(*champion)).collect::<Vec<_>>();
                let suited = options.iter().copied().filter(|champion| position
                    .is_none_or(|position| champion_allowed(position, *champion)))
                    .collect::<Vec<_>>();
                let pool = if suited.is_empty() { &options } else { &suited };
                if pool.is_empty() { continue; }
                let pick = pool[(self.seed.wrapping_add(bot as u64) % pool.len() as u64) as usize];
                taken.push(pick);
                picks.push((bot, pick));
            }
            for bot in bots {
                let p = &self.players[bot];
                if !taken.contains(&p.champ) && !self.is_champion_banned(p.champ) {
                    taken.push(p.champ);
                    continue;
                }
                let position = p.position;
                let options = (0..CHAMPIONS.len()).filter(|champion| !taken.contains(champion)
                    && !self.is_champion_banned(*champion))
                    .collect::<Vec<_>>();
                let pick = options.iter().copied().find(|champion| position
                    .is_some_and(|position| champion_allowed(position, *champion)))
                    .or_else(|| options.iter().copied().find(|champion|
                        CHAMPION_ROLE[*champion] == p.role))
                    .or(options.first().copied());
                if let Some(pick) = pick {
                    taken.push(pick);
                    picks.push((bot, pick));
                }
            }
            for (bot, pick) in picks {
                let p = &mut self.players[bot];
                if p.champ == pick { continue; }
                Self::set_champion(p, pick);
                p.hp = p.stats().health;
                p.mana = p.stats().mana;
                events.push(json!({"kind":"crownfall_bot_pick","seat":p.seat,"team":team,
                    "champ":pick}));
            }
        }
    }
    /// Advances the draft clock: bots lock in late, and the draft ends a
    /// moment after the last person confirms.
    pub(super) fn draft_clock(&mut self, before: f32, dt: f32, events: &mut Vec<Value>) -> f32 {
        if self.flow.room.is_some() { return self.room_clock(before, dt, events); }
        let all = self.players.iter().all(|p| p.selected);
        let anyone = self.players.iter().any(|p| !p.is_bot);
        self.flow.confirmed_at = if all { self.flow.confirmed_at.or(Some(before)) } else { None };
        if !self.flow.bots_locked && anyone
            && (all || before >= DRAFT - DRAFT_BOT_LOCK) {
            self.flow.bots_locked = true;
            self.lock_bot_picks(events);
        }
        if !all { self.flow.bots_locked &= before >= DRAFT - DRAFT_BOT_LOCK; }
        let settle = if anyone { DRAFT_SETTLE } else { 0.0 };
        // Out of time, everyone has just been confirmed: no settling.
        let settle = if before >= DRAFT - 0.05 { 0.0 } else { settle };
        match self.flow.confirmed_at {
            Some(at) if before >= DRAFT_MINIMUM && before >= at + settle => DRAFT,
            _ => (before + dt).min(DRAFT - 0.01),
        }
    }
    /// People leaving and coming back, the empty-team rule, pings fading
    /// and the gold samples. Runs once a tick while the match is live.
    pub(super) fn step_flow(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.kind != 1 { return; }
        events.append(&mut self.flow.said);
        let now = self.time;
        for p in self.players.iter_mut().filter(|p| !p.is_bot) {
            let absent = std::mem::take(&mut p.minded);
            if absent && !p.away {
                events.push(json!({"kind":"crownfall_player_left","seat":p.seat,"team":p.team}));
            }
            if !absent && p.away {
                // A recall the bot began is theirs to finish.
                p.recall_hold = 0.0;
                if now >= DRAFT { p.back_until = now + BACK_IN_CONTROL_SECONDS; }
                events.push(json!({"kind":"crownfall_player_back","seat":p.seat,"team":p.team,
                    "seconds":BACK_IN_CONTROL_SECONDS}));
            }
            p.away = absent;
        }
        self.step_away(dt);
        if now < DRAFT { return; }
        self.step_joins(dt, events);
        for ping in &mut self.flow.pings { ping.left -= dt; }
        self.flow.pings.retain(|ping| ping.left > 0.0);
        let due = ((now - DRAFT) / GOLD_SAMPLE_SECONDS).floor() as usize + 1;
        while self.flow.gold_samples.len() < due {
            self.flow.gold_samples.push(self.team_gold());
            self.flow.seat_gold.push(self.players.iter().map(|p| p.earned).collect());
            self.flow.seat_damage.push(self.players.iter()
                .map(|p| (p.tally.dealt_physical + p.tally.dealt_magic).round().max(0.0) as u32)
                .collect());
            self.flow.seat_taken.push(self.players.iter()
                .map(|p| p.tally.taken.round().max(0.0) as u32)
                .collect());
            self.flow.seat_cs.push(self.players.iter().map(|p| u32::from(p.last_hits)).collect());
            self.flow.seat_level.push(self.players.iter().map(|p| u32::from(p.level)).collect());
        }
        for team in 0..2u8 {
            let people = self.players.iter().filter(|p| p.team == team && !p.is_bot).count();
            let here = self.players.iter()
                .filter(|p| p.team == team && !p.is_bot && !p.absent()).count();
            let slot = &mut self.flow.empty_since[usize::from(team)];
            if people == 0 || here > 0 {
                *slot = None;
                continue;
            }
            match *slot {
                None => {
                    *slot = Some(now);
                    events.push(json!({"kind":"crownfall_team_empty","team":team,
                        "seconds":TEAM_EMPTY_SECONDS}));
                }
                Some(since) if now - since >= TEAM_EMPTY_SECONDS && self.crown_hp[usize::from(team)] > 0.0 => {
                    self.concede(team, "left", events);
                }
                _ => {}
            }
        }
    }
    /// A seat number of the arena's own, above every room seat and clear of
    /// the portal duel's own bot at 8.
    fn spare_seat(&self) -> u8 {
        (16..=u8::MAX).find(|seat| !self.players.iter().any(|p| p.seat == *seat)).unwrap_or(u8::MAX)
    }
    /// Gives a champion another seat number, wherever the match names it.
    pub(super) fn reseat(&mut self, from: u8, to: u8) {
        let lock = |lock: &mut Option<ShotLock>| {
            if *lock == Some(ShotLock::Champion(from)) { *lock = Some(ShotLock::Champion(to)); }
        };
        for p in &mut self.players {
            if p.seat == from { p.seat = to; }
            if p.gank_target == Some(from) { p.gank_target = Some(to); }
            if p.kit.swallowed_by == Some(from) { p.kit.swallowed_by = Some(to); }
            if p.kit.crane_hoisted_by == Some(from) { p.kit.crane_hoisted_by = Some(to); }
            if let Some((_, _, src)) = p.element_prime.as_mut() {
                if *src == from { *src = to; }
            }
            p.effects.remap_source(from, to);
            for row in p.struck.iter_mut().chain(&mut p.touched) {
                if row.0 == from { row.0 = to; }
            }
            lock(&mut p.auto_windup_target);
            lock(&mut p.third_shot.0);
        }
        for q in &mut self.pet_quills {
            if q.seat == from { q.seat = to; }
        }
        for camp in &mut self.camps {
            if camp.target == Some(from) { camp.target = Some(to); }
        }
        for row in &mut self.blackouts {
            if row.0 == from { row.0 = to; }
        }
        for row in &mut self.time_slows {
            if row.0 == from { row.0 = to; }
        }
        if let Some(anim) = &mut self.rewind_anim {
            if anim.caster_seat == from { anim.caster_seat = to; }
            for seat in &mut anim.affected_seats {
                if *seat == from { *seat = to; }
            }
        }
        for tower in &mut self.towers {
            if tower.target == Some(TowerTarget::Champion(from)) {
                tower.target = Some(TowerTarget::Champion(to));
            }
            if let Some(called) = tower.called.as_mut().filter(|called| called.0 == from) {
                called.0 = to;
            }
        }
        for shot in &mut self.tower_projectiles {
            if shot.target == TowerTarget::Champion(from) { shot.target = TowerTarget::Champion(to); }
        }
        for shot in &mut self.skillshots { lock(&mut shot.lock); }
        for pet in &mut self.minions {
            if pet.chase == Some(from) { pet.chase = Some(to); }
            if let Some(aggro) = pet.aggro.as_mut().filter(|aggro| aggro.0 == from) { aggro.0 = to; }
        }
        for beacon in self.beacons.iter_mut().filter(|beacon| beacon.owner == from) {
            beacon.owner = to;
        }
        for ping in self.flow.pings.iter_mut().filter(|ping| ping.seat == from) { ping.seat = to; }
    }
    /// A person leaves for good: from the next tick a bot of the arena's own
    /// plays the champion as it stands, and anyone may take the seat by
    /// joining. Someone still waiting to take a bot over stops waiting.
    /// Returns the bot's seat number when a seat was given up.
    pub fn leave_seat(&mut self, seat: u8) -> Option<u8> {
        for p in &mut self.players {
            if p.seating.joining.is_some_and(|(waiting, _)| waiting == seat) {
                p.seating.joining = None;
                let cancelled = json!({"kind":"crownfall_join_cancelled","seat":seat,
                    "bot_seat":p.seat});
                self.flow.said.push(cancelled);
                return None;
            }
        }
        self.vacate_seat(seat, "left")
    }
    pub(super) fn vacate_seat(&mut self, seat: u8, why: &'static str) -> Option<u8> {
        if self.kind != 1 || self.result.is_some() { return None; }
        let index = self.players.iter().position(|p| p.seat == seat && !p.is_bot)?;
        if self.side_bout.as_ref().is_some_and(|side| side.seats.contains(&seat)) {
            let side = self.side_bout.take().unwrap();
            for p in self.players.iter_mut().filter(|p| side.seats.contains(&p.seat)) {
                p.busy = false;
            }
            self.portal_cd = PORTAL_LAPSE_COOLDOWN;
        }
        if self.portal_queue.as_ref().is_some_and(|queue| queue.seat == seat) {
            self.portal_queue = None;
        }
        let spare = self.spare_seat();
        if let Some(call) = self.party_trial_call.as_mut() {
            if call.caller == seat { call.caller = spare; }
        }
        self.reseat(seat, spare);
        let p = &mut self.players[index];
        p.is_bot = true;
        p.phantom = true;
        p.unlocked = None;
        p.unlocked_skins = None;
        p.tickets = None;
        if self.time < DRAFT {
            p.skin = 0;
        }
        p.away = false;
        p.minded = false;
        p.back_until = 0.0;
        p.concede_until = 0.0;
        p.orders = Orders::default();
        p.arena_target = None;
        p.seating = Seating { left_by: Some(seat), quiet: p.seating.quiet, ..Seating::default() };
        // A bot always has a champion; before the start it keeps the one on the card.
        p.selected = true;
        let left = json!({"kind":"crownfall_player_left","seat":seat,"team":p.team,
            "champ":p.champ,"why":why,"bot_seat":spare});
        self.flow.said.push(left);
        Some(spare)
    }
    pub(super) fn team_gold(&self) -> [u32; 2] {
        [0u8, 1].map(|team| self.players.iter().filter(|p| p.team == team)
            .map(|p| p.earned).sum())
    }
    fn concede(&mut self, team: u8, why: &'static str, events: &mut Vec<Value>) {
        self.crown_hp[usize::from(team)] = 0.0;
        self.flow.ended_by = if why == "left" { "left" } else { "conceded" };
        events.push(json!({"kind":"crownfall_conceded","team":team,"why":why}));
    }
    /// The people of a side who are at the keys, and how many of them must
    /// agree to concede: all of one to three, three of four.
    fn concede_quorum(&self, team: u8) -> (usize, usize) {
        let here = self.players.iter()
            .filter(|p| p.team == team && !p.is_bot && !p.absent()).count();
        (here, if here >= 4 { here - 1 } else { here })
    }
    /// A side gives up once enough of the people on it have asked to within
    /// the same half minute. Bots never vote and never block, and nor does
    /// someone who has dropped.
    pub(super) fn step_concede(&mut self, inputs: &[(u8, Input)], events: &mut Vec<Value>) {
        if self.kind != 1 { return; }
        let time = self.time;
        for index in 0..self.players.len() {
            let p = &self.players[index];
            if p.is_bot || p.absent() { continue; }
            let (seat, team) = (p.seat, p.team);
            if time < self.concede_opens_for(team) { continue; }
            let pressed = inputs.iter().any(|(other, input)| *other == seat
                && (-1.05..-0.95).contains(&input.pitch));
            let asked = pressed && !p.held_concede || p.orders.pressed(ArenaCommand::Concede);
            let (_, needed) = self.concede_quorum(team);
            let p = &mut self.players[index];
            if asked {
                p.concede_until = if p.concede_until > time { 0.0 } else { time + CONCEDE_VOTE };
                let on = p.concede_until > time;
                let votes = self.players.iter().filter(|p| p.team == team && !p.is_bot
                    && !p.absent() && p.concede_until > time).count();
                events.push(json!({"kind":"crownfall_concede_vote","seat":seat,"team":team,
                    "on":on,"votes":votes,"needed":needed}));
            }
            self.players[index].held_concede = pressed;
        }
        for team in 0..2u8 {
            if time < self.concede_opens_for(team) { continue; }
            let (here, needed) = self.concede_quorum(team);
            let votes = self.players.iter().filter(|p| p.team == team && !p.is_bot
                && !p.absent() && p.concede_until > time).count();
            if here > 0 && votes >= needed && self.crown_hp[usize::from(team)] > 0.0 {
                self.concede(team, "vote", events);
            }
        }
    }
    /// Carries out a ping command: a marker for the sender's team, at most
    /// three in five seconds.
    pub(super) fn ping(&mut self, index: usize, kind: u8, x: f32, z: f32, events: &mut Vec<Value>)
        -> bool {
        if self.kind != 1 || self.time < DRAFT || usize::from(kind) >= PING_KINDS.len()
            || !x.is_finite() || !z.is_finite() {
            return false;
        }
        let now = self.time;
        let p = &mut self.players[index];
        p.ping_times.retain(|at| now - at < PING_WINDOW);
        if p.ping_times.len() >= PING_LIMIT { return false; }
        p.ping_times.push(now);
        let (x, z) = if self.map.is_yule_valley() {
            yule_clamp_hex_bounds(x, z)
        } else if self.map == MapKind::CrownTrain {
            (x.clamp(-TRAIN_HALF_X, TRAIN_HALF_X), z.clamp(-TRAIN_HALF_Z, TRAIN_HALF_Z))
        } else if self.short {
            let (hx, hz) = showdown_dims(self.side);
            (x.clamp(-hx, hx), z.clamp(-hz, hz))
        } else {
            (x.clamp(-ARENA_RADIUS, ARENA_RADIUS), z.clamp(-ARENA_RADIUS, ARENA_RADIUS))
        };
        let id = self.flow.next_ping;
        self.flow.next_ping += 1;
        self.flow.pings.push(Ping { id, seat: p.seat, team: p.team, kind, x, z,
            left: PING_SECONDS });
        events.push(json!({"kind":"crownfall_ping","id":id,"seat":p.seat,"team":p.team,
            "champ":p.champ,"ping":PING_KINDS[usize::from(kind)],"x":x,"z":z,
            "seconds":PING_SECONDS,"team_only":true}));
        true
    }
    /// A bot tells the people on its team where it is going.
    pub(super) fn bot_ping(&mut self, index: usize, kind: u8, at: (f32, f32)) {
        let p = &self.players[index];
        let team = p.team;
        if self.time - p.bot_pinged_at < BOT_PING_GAP
            || !self.players.iter().any(|mate| mate.team == team && !mate.is_bot) {
            return;
        }
        let mut said = std::mem::take(&mut self.flow.said);
        if self.ping(index, kind, at.0, at.1, &mut said) {
            self.players[index].bot_pinged_at = self.time;
        }
        self.flow.said = said;
    }
    /// Pause and resume requests, and the paused clock. Returns whether the
    /// match stands still this tick.
    pub(super) fn step_pause(&mut self, dt: f32, events: &mut Vec<Value>) -> bool {
        if self.kind != 1 { return false; }
        let asked = self.players.iter()
            .filter(|p| !p.is_bot && p.orders.pressed(ArenaCommand::Pause))
            .map(|p| (p.seat, p.team)).collect::<Vec<_>>();
        match self.flow.pause.as_mut() {
            None => {
                let live = self.time >= DRAFT + MATCH_HOLD && self.ending.is_none();
                let Some(&(seat, team)) = asked.iter().find(|(_, team)| live
                    && self.flow.pauses_left[usize::from(*team)] > 0) else { return false };
                self.flow.pauses_left[usize::from(team)] -= 1;
                self.flow.pause = Some(Pause { seat, team, elapsed: 0.0, resuming: None });
                events.push(json!({"kind":"crownfall_paused","by":seat,"team":team,
                    "seconds":PAUSE_SECONDS,"left":self.flow.pauses_left}));
                true
            }
            Some(pause) => {
                pause.elapsed += dt;
                if let Some(left) = pause.resuming.as_mut() {
                    *left -= dt;
                    if *left <= 0.0 {
                        self.flow.pause = None;
                        events.push(json!({"kind":"crownfall_resumed"}));
                        return false;
                    }
                    return true;
                }
                let by = asked.iter().find(|(seat, _)| *seat == pause.seat
                    || pause.elapsed >= PAUSE_HOLD).map(|(seat, _)| *seat);
                if by.is_some() || pause.elapsed >= PAUSE_SECONDS {
                    pause.resuming = Some(RESUME_COUNTDOWN);
                    events.push(json!({"kind":"crownfall_resuming","by":by,
                        "seconds":RESUME_COUNTDOWN}));
                }
                true
            }
        }
    }
    pub(super) fn pause_view(&self) -> Value {
        let Some(pause) = self.flow.pause else {
            return json!({"on":false,"left":self.flow.pauses_left});
        };
        json!({"on":true,"by":pause.seat,"team":pause.team,
            "seconds_left":(PAUSE_SECONDS - pause.elapsed).max(0.0),
            "resume_in":(PAUSE_HOLD - pause.elapsed).max(0.0),
            "resuming":pause.resuming,"left":self.flow.pauses_left})
    }
    /// Active pings sent by human (non-bot) teammates on `team`: `(seat, kind, x, z)`, newest first.
    pub(super) fn active_human_pings(&self, team: u8) -> Vec<(u8, u8, f32, f32)> {
        self.flow
            .pings
            .iter()
            .rev()
            .filter(|ping| {
                ping.team == team
                    && ping.left > 0.0
                    && self
                        .players
                        .iter()
                        .any(|p| p.seat == ping.seat && !p.is_bot)
            })
            .map(|ping| (ping.seat, ping.kind, ping.x, ping.z))
            .collect()
    }
    pub(super) fn pings_view(&self, team: Option<u8>) -> Value {
        json!(self.flow.pings.iter().filter(|ping| Some(ping.team) == team).map(|ping| json!({
            "id":ping.id,"seat":ping.seat,"ping":PING_KINDS[usize::from(ping.kind)],
            "x":ping.x,"z":ping.z,"left":ping.left})).collect::<Vec<_>>())
    }
    pub(super) fn draft_view(&self) -> Value {
        let lacks = self.draft_lacks();
        let mut view = json!({"lacks":lacks,"bots_locked":self.flow.bots_locked,
            "ends_in":self.flow.confirmed_at.map(|at| (at + DRAFT_SETTLE).max(DRAFT_MINIMUM)
                - self.time),
            "warn":self.time >= DRAFT - DRAFT_BOT_LOCK});
        self.room_view(&mut view);
        view
    }

    pub(super) fn tally_hit(&mut self, to: usize, origin: Origin, kind: DamageType, amount: f32) {
        if self.kind != 1 || self.time < DRAFT || amount <= 0.0 { return; }
        self.note_fight(to, origin);
        let now = self.time;
        let tally = &mut self.players[to].tally;
        if now - tally.last_at > FIGHT_GAP {
            tally.survived += tally.fight;
            tally.fight = 0.0;
        }
        tally.last_at = now;
        tally.fight += amount;
        tally.taken += amount;
        if let Origin::Champion(from) = origin {
            if self.players[from].team != self.players[to].team {
                let tally = &mut self.players[from].tally;
                if kind == DamageType::Magic { tally.dealt_magic += amount; }
                else { tally.dealt_physical += amount; }
            }
        }
    }
    pub(super) fn tally_knock_out(&mut self, to: usize, killer: Option<usize>, bounty: u16) {
        self.players[to].tally.fight = 0.0;
        if let Some(from) = killer { self.players[from].tally.bounty += u32::from(bounty); }
    }
    /// An enemy lane pet fell: every champion who could have had the last
    /// hit is counted.
    pub(super) fn tally_pet_fell(&mut self, team: u8, at: (f32, f32)) {
        if team >= 2 { return; }
        for p in self.players.iter_mut().filter(|p| p.team != team && p.in_play()
            && (p.runner.x - at.0).hypot(p.runner.z - at.1) < PET_XP_RANGE) {
            p.tally.pets_near += 1;
        }
    }
    /// Composite match impact score (0..=100) normalized across the match so
    /// carries, tanks, and supports can compete fairly for MVP and ACE.
    fn impact_scores(&self) -> Vec<f32> {
        let kda_raw: Vec<f32> = self.players.iter().map(|p| {
            (p.score.max(0) as f32 + 0.85 * f32::from(p.assists)) / (f32::from(p.deaths) + 1.0)
        }).collect();
        let dmg_raw: Vec<f32> = self.players.iter()
            .map(|p| (p.tally.dealt_physical + p.tally.dealt_magic).max(0.0)).collect();
        let mend_raw: Vec<f32> = self.players.iter()
            .map(|p| p.tally.mended.max(0.0)).collect();
        let tank_raw: Vec<f32> = self.players.iter()
            .map(|p| p.tally.taken.max(0.0)).collect();
        let struct_raw: Vec<f32> = self.players.iter()
            .map(|p| p.tally.structures.max(0.0)).collect();
        let rift_raw: Vec<f32> = self.players.iter()
            .map(|p| p.tally.rift_seconds.max(0.0)).collect();

        let max_of = |xs: &[f32]| xs.iter().copied().fold(0.0_f32, f32::max);
        let max_kda = max_of(&kda_raw).max(1.0);
        let max_dmg = max_of(&dmg_raw).max(1.0);
        let max_mend = max_of(&mend_raw).max(1.0);
        let max_tank = max_of(&tank_raw).max(1.0);
        let max_struct = max_of(&struct_raw).max(1.0);
        let max_rift = max_of(&rift_raw);

        (0..self.players.len()).map(|i| {
            let kda_n = kda_raw[i] / max_kda;
            let dmg_n = dmg_raw[i] / max_dmg;
            let mend_n = mend_raw[i] / max_mend;
            let tank_n = tank_raw[i] / max_tank;
            let struct_n = struct_raw[i] / max_struct;
            let obj_n = if max_rift > 0.0 {
                0.75 * struct_n + 0.25 * (rift_raw[i] / max_rift)
            } else {
                struct_n
            };
            let primary = dmg_n.max(mend_n).max(tank_n);
            let secondary = (dmg_n + mend_n + tank_n - primary) * 0.5;
            let composite = 0.35 * kda_n + 0.30 * primary + 0.15 * secondary + 0.20 * obj_n;
            (composite * 1000.0).round() / 10.0
        }).collect()
    }
    /// The summary screen's data: the headline, one row a seat, team and
    /// champion gold over time with the Rifts and towers marked, and the awards.
    pub(super) fn summary_view(&self) -> Value {
        let fallen = self.ending.map(|(team, _)| team)
            .or_else(|| self.crown_hp.iter().position(|hp| *hp <= 0.0).map(|team| team as u8));
        let winner = fallen.map(|team| 1 - team).or_else(|| self.result.as_ref()
            .and_then(|groups| (groups.len() > 1).then(|| groups[0].first().copied()).flatten())
            .and_then(|seat| self.players.iter().find(|p| p.seat == seat).map(|p| p.team)));
        let how = if fallen.is_some() { self.flow.ended_by } else { "time" };
        let scores = self.impact_scores();
        let best_on = |team: u8| -> Option<u8> {
            self.players.iter().enumerate()
                .filter(|(_, p)| p.team == team)
                .max_by(|(ai, ap), (bi, bp)| scores[*ai].total_cmp(&scores[*bi])
                    .then((!ap.is_bot).cmp(&(!bp.is_bot)))
                    .then(bp.seat.cmp(&ap.seat)))
                .map(|(_, p)| p.seat)
        };
        let mvp_seat = winner.and_then(best_on);
        let ace_seat = winner.and_then(|w| best_on(1 - w));
        let rows = self.players.iter().enumerate().map(|(i, p)| json!({
            "seat":p.seat,"team":p.team,"champ":p.champ,"bot":p.is_bot,"position":p.position,
            "level":p.level,"takedowns":p.score,"deaths":p.deaths,"assists":p.assists,
            "gold":p.earned,"last_hits":p.last_hits,
            "dealt_physical":p.tally.dealt_physical.round(),
            "dealt_magic":p.tally.dealt_magic.round(),
            "taken":p.tally.taken.round(),"mended":p.tally.mended.round(),
            "structures":p.tally.structures.round(),"items":p.items,
            "impact_score":scores[i],
        })).collect::<Vec<_>>();
        let mut marks = self.tower_kills.iter().map(|kill| json!({"at":kill.at,"kind":"tower",
            "team":1 - kill.team,"tier":kill.tier})).collect::<Vec<_>>();
        marks.extend(self.rift.records.iter().filter_map(|record| Some(json!({
            "at":record.captured?,"kind":"rift","team":record.team?}))));
        json!({"winner":winner,"seconds":(self.time - DRAFT).max(0.0),"how":how,
            "mvp_seat":mvp_seat,"ace_seat":ace_seat,
            "rows":rows,
            "gold":{"step":GOLD_SAMPLE_SECONDS,"samples":self.flow.gold_samples,
                "seats":self.flow.seat_gold,"marks":marks,
                "series":{
                    "damage":self.flow.seat_damage,
                    "taken":self.flow.seat_taken,
                    "cs":self.flow.seat_cs,
                    "level":self.flow.seat_level,
                }},
            "awards":self.awards(winner)})
    }
    /// One award a person at most, in the table's order, each to whoever of
    /// the people still without one leads it.
    fn awards(&self, winner: Option<u8>) -> Vec<Value> {
        let trailed = |team: u8| self.flow.gold_samples.iter().any(|sample|
            sample[usize::from(1 - team)] >= sample[usize::from(team)] + COMEBACK_GOLD);
        let most_deaths = self.players.iter().filter(|p| !p.is_bot)
            .map(|p| p.deaths).max().unwrap_or(0);
        let most_crown = self.players.iter().map(|p| p.tally.crown).fold(0.0, f32::max);
        let crownbreaker = |p: &Fighter| p.tally.crown >= most_crown
            || p.tally.broke_crown && p.tally.crown >= self.crown_max_hp() * CROWNBREAKER_SHARE;
        let value = |award: &str, p: &Fighter| -> f32 {
            match award {
                "crownbreaker" => if crownbreaker(p) { p.tally.crown } else { 0.0 },
                "lifeline" => p.tally.mended,
                "stone_wall" => p.tally.survived + p.tally.fight,
                "sharp_eye" => if p.tally.pets_near >= SHARP_EYE_MINIMUM {
                    f32::from(p.last_hits) / p.tally.pets_near as f32 } else { 0.0 },
                "rift_keeper" => p.tally.rift_seconds,
                "lookout" => f32::from(p.tally.spotted),
                "bounty_hunter" => p.tally.bounty as f32,
                "untouched" => if p.score + i32::from(p.assists) >= UNTOUCHED_MINIMUM {
                    f32::from(most_deaths - p.deaths) + 1.0 } else { 0.0 },
                _ => if Some(p.team) == winner && trailed(p.team) { 1.0 } else { 0.0 },
            }
        };
        let mut given: Vec<u8> = Vec::new();
        let mut awards = Vec::new();
        for award in ["crownbreaker", "lifeline", "stone_wall", "sharp_eye", "rift_keeper",
            "lookout", "bounty_hunter", "untouched", "comeback"] {
            let best = self.players.iter()
                .filter(|p| !p.is_bot && !p.phantom && !given.contains(&p.seat))
                .map(|p| (p, value(award, p))).filter(|(_, value)| *value > 0.0)
                .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.seat.cmp(&a.0.seat)));
            if let Some((p, value)) = best {
                given.push(p.seat);
                awards.push(json!({"award":award,"seat":p.seat,"value":value}));
            }
        }
        awards
    }
}

/// One staged champion actor in a local Spotlight Video Theater scene.
#[derive(Clone, Copy, Debug)]
pub struct SpotlightActor {
    pub champ: usize,
    pub team: u8,
    pub x: f32,
    pub z: f32,
    pub hp_pct: f32,
    pub level: u8,
    pub facing: f32,
}

/// One staged lane minion in a local Spotlight Video Theater scene (for pierce/bounce/scoop demos).
#[derive(Clone, Copy, Debug)]
pub struct SpotlightMinion {
    pub team: u8,
    pub x: f32,
    pub z: f32,
    pub hp: f32,
    pub caster: bool,
}

impl PetArena {
    /// Constructs a deterministic, live-match-ready local `PetArena` stage for Champion Spotlights,
    /// supporting multiple staged allies, enemies, and lane minions with zero tower/wave interference.
    pub fn new_spotlight(
        yule: bool,
        actors: &[SpotlightActor],
        minions: &[SpotlightMinion],
    ) -> Self {
        let contestants: Vec<Contestant> = actors
            .iter()
            .enumerate()
            .map(|(seat, a)| Contestant::person(seat as u8).on_team(a.team))
            .collect();
        let mut game = if yule {
            Self::new_yule(&contestants, 7)
        } else {
            Self::new(1, &contestants, 7)
        };
        game.spotlight_mode = true;
        game.time = DRAFT + MATCH_HOLD + 1.0;
        game.minion_wave = f32::MAX;
        game.rift = Rift::new(false);
        game.party_contests = false;
        game.portal_cd = f32::MAX;
        game.rider_cd = f32::MAX;
        for (idx, a) in actors.iter().enumerate() {
            if let Some(p) = game.players.get_mut(idx) {
                p.champ = a.champ % CHAMPIONS.len();
                p.selected = true;
                p.shopped = true;
                p.is_bot = false;
                p.level = a.level.clamp(6, MAX_LEVEL);
                p.ranks = if p.level >= 16 { [5, 5, 5, 3] } else { [3, 3, 3, 2] };
                p.points = 0;
                p.runner = Runner::at(a.x, a.z);
                p.facing = a.facing;
                let stats = p.stats();
                p.hp = (stats.health * a.hp_pct.clamp(0.05, 1.0)).clamp(1.0, stats.health);
                p.mana = stats.mana;
            }
        }
        for (i, m) in minions.iter().enumerate() {
            let id = 9000 + i as u32;
            game.minions.push(Minion {
                kind: if m.caster { PetKind::Lantern } else { PetKind::Guard },
                id,
                team: m.team,
                lane: 1,
                x: m.x,
                z: m.z,
                hp: m.hp,
                max_hp: m.hp,
                attack: 0.0,
                held: 0.0,
                aggro: None,
                chase: None,
                surged: false,
                camp: None,
            });
        }
        game
    }

    pub fn spotlight_move(&mut self, seat: u8, seq: u32, x: f32, z: f32) {
        self.arena_action(
            seat,
            ArenaAction::Order {
                seq,
                order: crate::bout::ArenaOrder::Move { x, z },
            },
        );
    }

    pub fn spotlight_attack(&mut self, seat: u8, seq: u32, target_seat: u8) {
        self.arena_action(
            seat,
            ArenaAction::Order {
                seq,
                order: crate::bout::ArenaOrder::Attack {
                    target: ArenaTarget::Champion { seat: target_seat },
                },
            },
        );
    }

    pub fn spotlight_cast(
        &mut self,
        seat: u8,
        seq: u32,
        slot: u8,
        x: f32,
        z: f32,
        to: Option<(f32, f32)>,
        target_seat: Option<u8>,
    ) {
        self.arena_action(
            seat,
            ArenaAction::Cast {
                seq,
                cast: crate::bout::ArenaCast {
                    slot,
                    x,
                    z,
                    to_x: to.map(|p| p.0),
                    to_z: to.map(|p| p.1),
                    target: target_seat.map(|s| ArenaTarget::Champion { seat: s }),
                },
            },
        );
    }

    pub fn spotlight_teleport(&mut self, seat: u8, x: f32, z: f32) {
        if let Some(p) = self.players.iter_mut().find(|p| p.seat == seat) {
            p.runner = Runner::at(x, z);
            p.orders.clear();
            p.kit.travel = None;
        }
    }

    pub fn spotlight_set_hp_pct(&mut self, seat: u8, pct: f32) {
        if let Some(p) = self.players.iter_mut().find(|p| p.seat == seat) {
            let max = p.stats().health;
            p.hp = (max * pct.clamp(0.05, 1.0)).clamp(1.0, max);
        }
    }

    pub fn spotlight_reset_cds(&mut self, seat: u8) {
        if let Some(p) = self.players.iter_mut().find(|p| p.seat == seat) {
            Self::practice_reset(p);
        }
    }

    pub fn spotlight_actor_pos(&self, seat: u8) -> Option<(f32, f32)> {
        self.players
            .iter()
            .find(|p| p.seat == seat)
            .map(|p| (p.runner.x, p.runner.z))
    }

    pub fn spotlight_actor_hp(&self, seat: u8) -> Option<(f32, f32)> {
        self.players
            .iter()
            .find(|p| p.seat == seat)
            .map(|p| (p.hp, p.stats().health))
    }

    pub fn spotlight_step(&mut self, dt: f32) -> Vec<Value> {
        let mut events = Vec::new();
        let inputs: Vec<(u8, Input)> = self
            .players
            .iter()
            .map(|p| (p.seat, Input::default()))
            .collect();
        self.step(&inputs, dt, &mut events);
        events
    }
}
