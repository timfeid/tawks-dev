//! The match room: who sits where before the start, the host's Last call,
//! seat swaps between people, and joining a match already under way.
use super::*;

pub const LAST_CALL_CLASH: f32 = 30.0;
pub const LAST_CALL_RUSH: f32 = 20.0;
/// A swap request lapses as a No after this long.
pub const SWAP_SECONDS: f32 = 10.0;
/// A declined request cannot be put to the same person again for this long.
pub const SWAP_COOLDOWN: f32 = 20.0;
/// In the open room a dropped person's seat is held this long.
pub const AWAY_HOLD: f32 = 60.0;
/// A late joiner takes a bot over once it has been out of champion and
/// tower damage this long, or after `JOIN_WAIT` whatever it is doing.
pub const JOIN_QUIET: f32 = 5.0;
pub const JOIN_WAIT: f32 = 20.0;
/// The room holds the match clock this far short of the draft's end.
const ROOM_HOLD: f32 = 1.0;
/// Joining late closes once a Crown is under this share of its health.
pub const JOIN_CLOSES: f32 = 0.2;
/// Alternating Ranked ban order: 3 bans per team (Blue-1, Red-1, Blue-2, Red-2, Blue-3, Red-3).
pub const RANKED_BAN_ORDER: [u8; 6] = [0, 1, 0, 1, 0, 1];
/// Seconds per Ranked ban turn before auto-locking or skipping.
pub const RANKED_BAN_TURN_SECS: f32 = 18.0;

/// One slot in the Ranked alternating 3v3 Ban Phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BanSlot {
    pub(super) team: u8,
    pub(super) champion: Option<usize>,
    pub(super) locked: bool,
    pub(super) banner_seat: Option<u8>,
}

fn default_ranked_bans() -> Vec<BanSlot> {
    RANKED_BAN_ORDER
        .into_iter()
        .map(|team| BanSlot {
            team,
            champion: None,
            locked: false,
            banner_seat: None,
        })
        .collect()
}

/// What the room keeps about a seat.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Seating {
    /// Seated by the room's suggestion and not yet accepted, and why.
    pub(super) suggested: Option<&'static str>,
    /// The room seat waiting to take this bot over, and for how long.
    pub(super) joining: Option<(u8, f32)>,
    /// The room seat of the person who left this champion to a bot.
    pub(super) left_by: Option<u8>,
    /// Seconds since it last dealt or took champion or tower damage.
    pub(super) quiet: f32,
    pub(super) structures: f32,
    /// Seconds a dropped person has been away in the open room.
    pub(super) away_for: f32,
    /// The order people sat down in.
    pub(super) joined: u32,
    /// Cross-lobby team lock: `Some(0)` (Blue) or `Some(1)` (Red).
    pub(super) team_lock: Option<u8>,
    /// Team lock waiting for a late-joiner takeover.
    pub(super) joining_lock: Option<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Stage {
    /// Untimed: people sit down until the host begins.
    Open,
    /// The host has begun. `left` is the Last call clock, absent while
    /// everyone is locked in; `settle` counts down once everyone is.
    Call { left: Option<f32>, settle: Option<f32> },
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Swap {
    from: u8,
    to: u8,
    left: f32,
}

#[derive(Clone, Debug)]
pub(super) struct RoomFlow {
    /// Two teams of people; otherwise people sit together on Blue.
    pub(super) split: bool,
    pub(super) stage: Stage,
    swaps: Vec<Swap>,
    /// Asker, asked and the seconds left before the same request may be repeated.
    declined: Vec<(u8, u8, f32)>,
    joins: u32,
    /// The people's picks the bots last settled around.
    settled: Vec<(u8, usize, bool)>,
    /// Begins by itself once everyone seated is locked in: solo practice.
    start_when_ready: bool,
    /// Allow an all-bot match to start and continue draft with zero humans seated.
    allow_empty: bool,
    /// Cross-lobby match: always split, split toggle locked.
    pub(super) cross_lobby: bool,
    /// Ranked match: enables alternating 3v3 Ban Phase before Champion Select.
    pub(super) ranked: bool,
    /// Ranked ban slots (6 alternating turns: 3 Blue, 3 Red).
    pub(super) bans: Vec<BanSlot>,
    /// Current turn index into `bans` (`0..6`; `>= 6` means bans finished).
    pub(super) ban_turn: usize,
    /// Remaining seconds for the active ban turn.
    pub(super) ban_time_left: f32,
}

/// Where a room-run match stands, for the room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoomStage {
    Open,
    Call,
    Match,
    Over,
}

/// Why the room would not seat, start or rearrange.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SeatError {
    /// No bot seat on a side this person may sit on.
    Full { together: bool },
    Closed,
    NotOpen,
    Seated,
    Nobody,
    Started,
    /// Switching to one side: Blue's open seats against Red's people.
    Together { open: usize, people: usize },
}
impl std::fmt::Display for SeatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SeatError::Full { together: true } =>
                f.write_str("Every seat on Blue is taken. The host can switch to two teams."),
            SeatError::Full { together: false } => f.write_str("Every open seat is taken."),
            SeatError::Closed => f.write_str("Joining is closed: a Crown is nearly broken."),
            SeatError::NotOpen => f.write_str("That seat is not open."),
            SeatError::Seated => f.write_str("You already have a seat."),
            SeatError::Nobody => f.write_str("Nobody has joined yet."),
            SeatError::Started => f.write_str("The match has already started."),
            SeatError::Together { open, people } => write!(f,
                "Blue has {open} open {} and Red has {people} {}. Someone has to leave first.",
                if *open == 1 { "seat" } else { "seats" },
                if *people == 1 { "person" } else { "people" }),
        }
    }
}

impl PetArena {
    /// A match run from a match room: every seat starts as a bot of the
    /// arena's own and the draft clock stands still until the host begins.
    pub fn new_room(short: bool, split: bool, skill: f32, seed: u64) -> Self {
        Self::new_format_room(if short { SHORT_KEY } else { KEYS[1] }, split, skill, seed)
    }
    /// Room match on a specific `MapKind` (Clash, Rush, Yuletide, or Summit).
    pub fn new_room_map(map: MapKind, split: bool, skill: f32, seed: u64) -> Self {
        let key = match map {
            MapKind::Rush => SHORT_KEY,
            MapKind::Yuletide => YULE_KEY,
            MapKind::Summit => SUMMIT_KEY,
            MapKind::CrownTrain => TRAIN_KEY,
            MapKind::Clash => KEYS[1],
        };
        Self::new_format_room(key, split, skill, seed)
    }
    /// `new_room` for any Crownfall format. Two people in a Duel always
    /// play each other, so its room is always split.
    pub fn new_format_room(key: &str, split: bool, skill: f32, seed: u64) -> Self {
        Self::new_format_room_sized(key, split, skill, seed, SHORT_TEAM)
    }
    /// `new_format_room` with an explicit players-per-side count for Showdown (`1..=5`).
    pub fn new_format_room_sized(
        key: &str,
        split: bool,
        skill: f32,
        seed: u64,
        showdown_side: usize,
    ) -> Self {
        let mut game = if key == DUEL_KEY {
            Self::new_crown_duel(&[], seed)
        } else if key == SHORT_KEY {
            Self::new_showdown(&[], seed, showdown_side.clamp(1, 5))
        } else {
            let map = MapKind::from_key(key).unwrap_or(MapKind::Clash);
            let side = MapLayout::get(map).team_size as u8;
            let total = side * 2;
            let seats = (0..total).map(|index| Contestant::bot(16 + index, skill).on_team(index / side))
                .collect::<Vec<_>>();
            let phantoms = seats.iter().map(|c| c.seat).collect::<Vec<_>>();
            Self::build_map(1, map, None, &seats, &phantoms, seed)
        };
        let split = split || key == DUEL_KEY || (key == SHORT_KEY && showdown_side == 1);
        for p in &mut game.players { p.skill = skill.clamp(0.0, 1.0); }
        game.flow.room = Some(RoomFlow { split, stage: Stage::Open, swaps: Vec::new(),
            declined: Vec::new(), joins: 0, settled: Vec::new(), start_when_ready: false,
            allow_empty: false, cross_lobby: false, ranked: false, bans: Vec::new(),
            ban_turn: 0, ban_time_left: RANKED_BAN_TURN_SECS });
        game
    }
    /// Marks this arena as a cross-lobby match (always split; cannot revert to one side).
    pub fn set_cross_lobby(&mut self, on: bool) {
        if let Some(room) = self.flow.room.as_mut() {
            room.cross_lobby = on;
            if on {
                room.split = true;
            }
        }
    }
    /// Marks this arena as Ranked, activating the alternating 3v3 Ban Phase before Champion Select.
    pub fn set_ranked(&mut self, on: bool) {
        if let Some(room) = self.flow.room.as_mut() {
            room.ranked = on;
            if on && room.bans.is_empty() {
                room.bans = default_ranked_bans();
                room.ban_turn = 0;
                room.ban_time_left = RANKED_BAN_TURN_SECS;
            } else if !on {
                room.bans.clear();
                room.ban_turn = 0;
                room.ban_time_left = RANKED_BAN_TURN_SECS;
            }
        }
    }
    /// Whether this arena is a Ranked match.
    pub fn is_ranked(&self) -> bool {
        self.flow.room.as_ref().is_some_and(|r| r.ranked)
    }
    /// Whether the Ranked alternating 3v3 Ban Phase is currently active.
    pub fn ban_phase_active(&self) -> bool {
        if self.time >= DRAFT { return false; }
        self.flow.room.as_ref().is_some_and(|r| {
            r.ranked
                && matches!(r.stage, Stage::Call { .. })
                && !r.bans.is_empty()
                && r.ban_turn < r.bans.len()
        })
    }
    /// Whether `champion` has been locked as a ban in the Ranked Ban Phase.
    pub fn is_champion_banned(&self, champion: usize) -> bool {
        self.flow.room.as_ref().is_some_and(|r| {
            r.ranked
                && r.bans
                    .iter()
                    .any(|b| b.locked && b.champion == Some(champion))
        })
    }
    /// Hover a champion during the Ranked Ban Phase (only accepted from the active team).
    pub(super) fn ban_preview(&mut self, index: usize, champion: usize) {
        if champion >= CHAMPIONS.len() || !self.ban_phase_active() || self.is_champion_banned(champion) {
            return;
        }
        let team = self.players[index].team;
        let seat = self.players[index].seat;
        if let Some(room) = self.flow.room.as_mut() {
            let turn = room.ban_turn;
            if let Some(slot) = room.bans.get_mut(turn) {
                if slot.team == team && !slot.locked {
                    slot.champion = Some(champion);
                    slot.banner_seat = Some(seat);
                }
            }
        }
    }
    /// Lock a ban during the Ranked Ban Phase (only accepted from the active team).
    pub(super) fn ban_confirm(&mut self, index: usize, champion: usize, events: &mut Vec<Value>) -> bool {
        if champion >= CHAMPIONS.len() || !self.ban_phase_active() || self.is_champion_banned(champion) {
            return false;
        }
        let team = self.players[index].team;
        let seat = self.players[index].seat;
        let allowed = self.flow.room.as_ref().is_some_and(|r| {
            r.bans.get(r.ban_turn).is_some_and(|s| s.team == team && !s.locked)
        });
        if !allowed {
            return false;
        }
        self.lock_ban_slot(Some(champion), Some(seat), events);
        true
    }
    fn lock_ban_slot(&mut self, champion: Option<usize>, banner_seat: Option<u8>, events: &mut Vec<Value>) {
        let Some(room) = self.flow.room.as_mut() else { return };
        let turn = room.ban_turn;
        let Some(slot) = room.bans.get_mut(turn) else { return };
        let team = slot.team;
        slot.champion = champion;
        slot.locked = true;
        slot.banner_seat = banner_seat;
        room.ban_turn += 1;
        room.ban_time_left = RANKED_BAN_TURN_SECS;
        let finished = room.ban_turn >= room.bans.len();
        events.push(json!({
            "kind": "crownfall_draft_ban",
            "turn": turn,
            "team": team,
            "champion": champion,
            "banner_seat": banner_seat,
            "finished": finished,
        }));
        if let Some(banned_champ) = champion {
            // Move any player whose hovered/unconfirmed card was just banned to an unbanned champion.
            for idx in 0..self.players.len() {
                if self.players[idx].champ == banned_champ && !self.players[idx].selected {
                    let fallback = (0..CHAMPIONS.len())
                        .find(|&c| {
                            !self.is_champion_banned(c)
                                && !self.draft_taken(idx, c)
                                && self.players[idx].is_unlocked(c)
                        })
                        .unwrap_or(0);
                    Self::set_champion(&mut self.players[idx], fallback);
                }
            }
        }
        if finished {
            self.settle_bots(events);
        }
    }
    fn step_bans(&mut self, dt: f32, events: &mut Vec<Value>) {
        if !self.ban_phase_active() {
            return;
        }
        // Process human ban commands first.
        let cmds: Vec<(usize, ArenaCommand)> = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.is_bot)
            .filter_map(|(i, p)| match p.orders.command {
                Some(c @ (ArenaCommand::DraftBanPreview { .. } | ArenaCommand::DraftBanConfirm { .. })) => {
                    Some((i, c))
                }
                _ => None,
            })
            .collect();
        for (idx, cmd) in cmds {
            match cmd {
                ArenaCommand::DraftBanPreview { champion } => {
                    self.ban_preview(idx, usize::from(champion));
                }
                ArenaCommand::DraftBanConfirm { champion } => {
                    self.ban_confirm(idx, usize::from(champion), events);
                }
                _ => {}
            }
        }
        if !self.ban_phase_active() {
            return;
        }
        // If the active ban team has no connected humans, bots auto-ban immediately.
        let active_team = self
            .flow
            .room
            .as_ref()
            .and_then(|r| r.bans.get(r.ban_turn))
            .map(|s| s.team);
        let Some(team) = active_team else { return };
        let has_human_on_team = self
            .players
            .iter()
            .any(|p| p.team == team && !p.is_bot && !p.away);
        if !has_human_on_team {
            let bot_pick = [1usize, 14, 24, 36, 11, 29, 0, 5, 19, 34]
                .into_iter()
                .chain(0..CHAMPIONS.len())
                .find(|&c| !self.is_champion_banned(c));
            self.lock_ban_slot(bot_pick, None, events);
            return;
        }
        // Tick the per-turn ban timer.
        let timed_out = if let Some(room) = self.flow.room.as_mut() {
            room.ban_time_left -= dt;
            room.ban_time_left <= 0.0
        } else {
            false
        };
        if timed_out {
            let hovered = self
                .flow
                .room
                .as_ref()
                .and_then(|r| r.bans.get(r.ban_turn))
                .and_then(|s| s.champion)
                .filter(|&c| !self.is_champion_banned(c));
            let banner = self
                .flow
                .room
                .as_ref()
                .and_then(|r| r.bans.get(r.ban_turn))
                .and_then(|s| s.banner_seat);
            self.lock_ban_slot(hovered, banner, events);
        }
    }
    /// Top-level Ban Phase view fields for the match snapshot.
    pub(super) fn bans_snapshot_fields(&self, snapshot: &mut Value) {
        let Some(room) = self.flow.room.as_ref() else {
            snapshot["ranked"] = json!(false);
            snapshot["draft_phase"] = json!(if self.time < DRAFT { "pick" } else { "match" });
            return;
        };
        snapshot["ranked"] = json!(room.ranked);
        if self.time < DRAFT {
            snapshot["draft_phase"] = json!(if self.ban_phase_active() { "ban" } else { "pick" });
        } else {
            snapshot["draft_phase"] = json!("match");
        }
        if room.ranked {
            snapshot["bans"] = json!(room.bans.iter().map(|b| json!({
                "team": b.team,
                "champion": b.champion,
                "locked": b.locked,
                "banner": b.banner_seat.map(|s| format!("Seat {}", s + 1))
                    .unwrap_or_else(|| if b.team == 0 { "Blue Team".into() } else { "Red Team".into() }),
            })).collect::<Vec<_>>());
            snapshot["ban_turn"] = json!(room.ban_turn);
            snapshot["ban_time_left"] = json!(room.ban_time_left.max(0.0));
        }
    }
    /// Immediately enters `Stage::Call` (Last call countdown) without requiring a host `begin`.
    pub fn start_last_call(&mut self) {
        if self.time >= DRAFT { return; }
        let seconds = self.last_call_seconds();
        if let Some(room) = self.flow.room.as_mut() {
            room.stage = Stage::Call { left: Some(seconds), settle: None };
            room.settled.clear();
        }
        let mut said = std::mem::take(&mut self.flow.said);
        said.push(json!({"kind":"crownfall_last_call","seconds":seconds}));
        self.flow.bots_locked = true;
        self.settle_bots(&mut said);
        self.flow.said = said;
    }
    /// The host's Bots setting, until the match starts.
    pub fn set_bot_skill(&mut self, skill: f32) {
        if self.flow.room.is_none() || self.time >= DRAFT { return; }
        for p in &mut self.players { p.skill = skill.clamp(0.0, 1.0); }
    }
    pub fn start_when_ready(&mut self, on: bool) {
        if let Some(room) = self.flow.room.as_mut() { room.start_when_ready = on; }
    }
    pub fn room_stage(&self) -> Option<RoomStage> {
        let room = self.flow.room.as_ref()?;
        Some(if self.result.is_some() { RoomStage::Over }
            else if self.time >= DRAFT { RoomStage::Match }
            else if room.stage == Stage::Open { RoomStage::Open }
            else { RoomStage::Call })
    }
    fn people_on(&self, team: u8, but: Option<u8>) -> usize {
        self.players.iter().filter(|p| p.team == team && !p.is_bot && Some(p.seat) != but).count()
    }
    /// The sides a person may sit down on: Blue when people play together,
    /// the side with fewer people when they play in two teams, or the locked
    /// team when `team_lock` is set.
    fn sides_for(&self, mover: Option<u8>) -> Vec<u8> {
        self.sides_for_locked(mover, None)
    }
    fn sides_for_locked(&self, mover: Option<u8>, team_lock: Option<u8>) -> Vec<u8> {
        let lock = team_lock.or_else(|| {
            mover.and_then(|seat| {
                self.players
                    .iter()
                    .find(|p| p.seat == seat && !p.is_bot)
                    .and_then(|p| p.seating.team_lock)
            })
        });
        if let Some(team) = lock {
            return vec![team.min(1)];
        }
        if !self.flow.room.as_ref().is_some_and(|room| room.split) { return vec![0]; }
        let (blue, red) = (self.people_on(0, mover), self.people_on(1, mover));
        match blue.cmp(&red) {
            std::cmp::Ordering::Less => vec![0],
            std::cmp::Ordering::Greater => vec![1],
            std::cmp::Ordering::Equal => vec![0, 1],
        }
    }
    fn open_seat(&self, index: usize) -> bool {
        let p = &self.players[index];
        p.is_bot && p.seating.joining.is_none()
    }
    /// The seat the room offers a person and the code of the reason:
    /// `returning`, `played`, `only_open`, `team_needs` or `seat`.
    fn suggest(&self, seat: u8, prefer: &[u8], sides: &[u8]) -> Option<(usize, &'static str)> {
        let open = (0..self.players.len())
            .filter(|&index| (self.open_seat(index) || self.players[index].seat == seat)
                && sides.contains(&self.players[index].team))
            .collect::<Vec<_>>();
        let at = |team: u8, position: usize| open.iter().copied().find(|&index|
            self.players[index].team == team && self.players[index].position == Some(position));
        if self.time >= DRAFT {
            if let Some(index) = open.iter().copied()
                .find(|&index| self.players[index].seating.left_by == Some(seat)) {
                return Some((index, "returning"));
            }
        }
        if self.short {
            return open.iter().copied().min_by_key(|&index| {
                let p = &self.players[index];
                (sides.iter().position(|team| *team == p.team), p.slot)
            }).map(|index| (index, "seat"));
        }
        let side = self.side_size();
        for position in prefer.iter().map(|position| usize::from(*position)).filter(|p| *p < side) {
            if let Some(index) = sides.iter().find_map(|team| at(*team, position)) {
                return Some((index, "played"));
            }
        }
        if let [only] = open[..] { return Some((only, "only_open")); }
        (0..side).find_map(|position| sides.iter().find_map(|team| at(*team, position)))
            .map(|index| (index, "team_needs"))
    }
    fn late_join_closed(&self) -> bool {
        self.ending.is_some() || self.result.is_some()
            || self.crown_hp.iter().any(|hp| *hp < self.crown_max_hp() * JOIN_CLOSES)
    }
    /// Seats a member of the room. Before the start they have the seat at
    /// once; in a match they wait for the bot to be somewhere safe, and
    /// `Ok(true)` says so. `at` names a seat (team * 4 + slot) in place of
    /// the room's suggestion.
    pub fn join_seat(&mut self, who: &Contestant, prefer: &[u8], at: Option<u8>)
        -> Result<bool, SeatError> {
        self.join_seat_locked(who, prefer, at, None)
    }
    /// Like `join_seat`, optionally locking the player to `team_lock` (`Some(0)` or `Some(1)`).
    pub fn join_seat_locked(&mut self, who: &Contestant, prefer: &[u8], at: Option<u8>, team_lock: Option<u8>)
        -> Result<bool, SeatError> {
        if self.flow.room.is_none() || self.result.is_some() { return Err(SeatError::Started); }
        let team_lock = team_lock.map(|t| t.min(1));
        let drafting = self.time < DRAFT;
        let seated = self.players.iter().position(|p| p.seat == who.seat && !p.is_bot);
        if seated.is_some_and(|index| !drafting || self.players[index].seating.suggested.is_none()) {
            return Err(SeatError::Seated);
        }
        if !drafting && self.late_join_closed() { return Err(SeatError::Closed); }
        let sides = self.sides_for_locked(Some(who.seat), team_lock);
        let together = !self.flow.room.as_ref().is_some_and(|room| room.split);
        let side = self.side_size() as u8;
        let (index, reason) = match at {
            Some(target) => {
                let (team, slot) = (target / side, usize::from(target % side));
                let index = (0..self.players.len()).find(|&index| self.open_seat(index)
                    && self.players[index].team == team && self.players[index].slot == slot
                    && sides.contains(&team)).ok_or(SeatError::NotOpen)?;
                (index, None)
            }
            None => {
                let (index, reason) = self.suggest(who.seat, prefer, &sides)
                    .ok_or(SeatError::Full { together })?;
                (index, Some(reason))
            }
        };
        if let Some(own) = seated {
            // Suggested again, this time with what they like to play.
            if own != index {
                let target = self.players[index].team * side + self.players[index].slot as u8;
                let mut said = std::mem::take(&mut self.flow.said);
                self.take_seat(who.seat, usize::from(target), &mut said);
                self.flow.said = said;
            }
            if let Some(p) = self.players.iter_mut().find(|p| p.seat == who.seat) {
                p.seating.suggested = reason;
                if team_lock.is_some() {
                    p.seating.team_lock = team_lock;
                }
            }
            return Ok(false);
        }
        for p in &mut self.players {
            if p.seating.joining.is_some_and(|(seat, _)| seat == who.seat) {
                p.seating.joining = None;
                p.seating.joining_lock = None;
            }
        }
        if drafting {
            let mut said = std::mem::take(&mut self.flow.said);
            self.seat_now(index, who, reason, team_lock, &mut said);
            self.flow.said = said;
            return Ok(false);
        }
        let p = &mut self.players[index];
        p.seating.joining = Some((who.seat, 0.0));
        p.seating.joining_lock = team_lock;
        let waiting = json!({"kind":"crownfall_seat_joining","seat":who.seat,"bot_seat":p.seat,
            "team":p.team,"slot":p.slot,"champ":p.champ});
        self.flow.said.push(waiting);
        Ok(true)
    }
    /// A person takes a bot's seat over: its place always, and in a match
    /// its champion, level, gold and items as they are.
    fn seat_now(&mut self, index: usize, who: &Contestant, reason: Option<&'static str>,
        team_lock: Option<u8>, events: &mut Vec<Value>) {
        let drafting = self.time < DRAFT;
        let now = self.time;
        let bot_seat = self.players[index].seat;
        self.reseat(bot_seat, who.seat);
        let joined = self.flow.room.as_mut().map_or(0, |room| { room.joins += 1; room.joins });
        let my_team = self.players[index].team;
        let card = self.players[index].position.filter(|_| drafting).and_then(|position| {
            let valid = |champion: usize| {
                champion_allowed(position, champion)
                    && !self.is_champion_banned(champion)
                    && !self.draft_taken(index, champion)
                    && self.players[index].is_unlocked(champion)
            };
            let hovered_by_mate = |champion: usize| {
                self.players.iter().enumerate().any(|(other, mate)| {
                    other != index
                        && mate.team == my_team
                        && !mate.is_bot
                        && mate.champ == champion
                })
            };
            (0..CHAMPIONS.len())
                .find(|&champion| valid(champion) && !hovered_by_mate(champion))
                .or_else(|| (0..CHAMPIONS.len()).find(|&champion| valid(champion)))
        });
        let layout = self.layout();
        let p = &mut self.players[index];
        p.is_bot = false;
        p.phantom = false;
        p.pet = who.pet;
        p.away = false;
        p.minded = false;
        p.orders = Orders::default();
        p.seating = Seating { suggested: reason, joined, quiet: p.seating.quiet,
            team_lock, ..Seating::default() };
        if drafting {
            p.selected = false;
            if let Some(card) = card { Self::set_champion(p, card); }
            p.hp = p.stats().health;
            p.mana = p.stats().mana;
            let (x, z) = layout.draft_spawn(p.team, p.slot);
            p.runner = Runner::at(x, z).with_width(p.width);
        } else {
            p.back_until = now + BACK_IN_CONTROL_SECONDS;
        }
        events.push(json!({"kind":"crownfall_seat_joined","seat":who.seat,"team":p.team,
            "slot":p.slot,"position":p.position,"champ":p.champ,"late":!drafting,
            "reason":reason}));
    }
    /// Late joiners take their bots over where it is safe: out of champion
    /// and tower damage for a while, at the hut, or knocked out.
    pub(super) fn step_joins(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.flow.room.is_none() { return; }
        let layout = self.layout();
        for index in 0..self.players.len() {
            let p = &mut self.players[index];
            p.seating.quiet += dt;
            if p.tally.structures != p.seating.structures {
                p.seating.structures = p.tally.structures;
                p.seating.quiet = 0.0;
            }
            let Some((seat, waited)) = p.seating.joining.as_mut() else { continue };
            *waited += dt;
            let (seat, waited) = (*seat, *waited);
            let joining_lock = p.seating.joining_lock;
            let safe = p.respawn > 0.0 || layout.at_hut(p.team, p.runner.x, p.runner.z)
                || p.seating.quiet >= JOIN_QUIET || waited >= JOIN_WAIT;
            if !safe || p.busy { continue; }
            let who = Contestant { seat, pet: p.pet, body_width: p.width,
                ..Contestant::person(seat) };
            self.seat_now(index, &who, None, joining_lock, events);
        }
    }
    /// Champion and tower damage, dealt or taken, makes a bot unsafe to hand over.
    pub(super) fn note_fight(&mut self, to: usize, origin: Origin) {
        match origin {
            Origin::Champion(from) => {
                self.players[from].seating.quiet = 0.0;
                self.players[to].seating.quiet = 0.0;
            }
            Origin::Tower(_) => self.players[to].seating.quiet = 0.0,
            _ => {}
        }
    }
    /// The host's Start: Last call for anyone not locked in, or straight to
    /// the three seconds before the gates when everyone is.
    pub fn begin(&mut self) -> Result<(), SeatError> {
        self.begin_or_watch(false)
    }
    /// Starts the match; when `allow_empty` is true, permits an all-bot match
    /// with zero humans seated.
    pub fn begin_or_watch(&mut self, allow_empty: bool) -> Result<(), SeatError> {
        if self.time >= DRAFT { return Err(SeatError::Started); }
        match self.flow.room.as_ref().map(|room| room.stage) {
            None => return Err(SeatError::Started),
            Some(Stage::Call { .. }) => {
                if allow_empty {
                    if let Some(room) = self.flow.room.as_mut() { room.allow_empty = true; }
                }
                return Ok(());
            }
            Some(Stage::Open) => {}
        }
        if !allow_empty && !self.players.iter().any(|p| !p.is_bot) { return Err(SeatError::Nobody); }
        if let Some(room) = self.flow.room.as_mut() { room.allow_empty = allow_empty; }
        let mut said = std::mem::take(&mut self.flow.said);
        self.begin_call(&mut said);
        self.flow.said = said;
        Ok(())
    }
    fn last_call_seconds(&self) -> f32 {
        if self.short { LAST_CALL_RUSH } else { LAST_CALL_CLASH }
    }
    fn everyone_ready(&self) -> bool {
        self.players.iter().filter(|p| !p.is_bot).all(|p| p.selected || p.away)
    }
    fn begin_call(&mut self, events: &mut Vec<Value>) {
        let ready = self.everyone_ready();
        let seconds = self.last_call_seconds();
        if let Some(room) = self.flow.room.as_mut() {
            room.stage = if ready { Stage::Call { left: None, settle: Some(DRAFT_SETTLE) } }
                else { Stage::Call { left: Some(seconds), settle: None } };
            room.settled.clear();
        }
        events.push(if ready { json!({"kind":"crownfall_starting","seconds":DRAFT_SETTLE}) }
            else { json!({"kind":"crownfall_last_call","seconds":seconds}) });
        self.flow.bots_locked = true;
        self.settle_bots(events);
    }
    /// Bots pick when the call begins and again whenever a person's pick changes.
    fn settle_bots(&mut self, events: &mut Vec<Value>) {
        let picks = self.players.iter().filter(|p| !p.is_bot)
            .map(|p| (p.seat, p.champ, p.selected)).collect::<Vec<_>>();
        let Some(room) = self.flow.room.as_mut() else { return };
        if room.settled == picks { return; }
        room.settled = picks;
        self.lock_bot_picks(events);
    }
    /// The room's clock in place of the draft's: nothing runs until the
    /// host begins, then Last call, then three seconds once everyone is in.
    pub(super) fn room_clock(&mut self, before: f32, dt: f32, events: &mut Vec<Value>) -> f32 {
        // The match clock runs up to a hold short of the draft's end, so
        // whatever is timed off it in the practice yard keeps moving.
        let before = (before + dt).min(DRAFT - ROOM_HOLD);
        self.step_swaps(dt, events);
        let anyone = self.players.iter().any(|p| !p.is_bot);
        let allow_empty = self.flow.room.as_ref().is_some_and(|room| room.allow_empty);
        let ready = (anyone || allow_empty) && self.everyone_ready();
        let Some(stage) = self.flow.room.as_ref().map(|room| room.stage) else { return before };
        let Stage::Call { mut left, mut settle } = stage else {
            if anyone && ready && self.flow.room.as_ref().is_some_and(|room| room.start_when_ready)
                && self.players.iter().filter(|p| !p.is_bot).all(|p| p.selected) {
                self.begin_call(events);
            }
            return before;
        };
        if !anyone && !allow_empty && !self.flow.room.as_ref().is_some_and(|r| r.cross_lobby) {
            // Everyone got up again: the room is open until the host begins anew.
            self.flow.bots_locked = false;
            if let Some(room) = self.flow.room.as_mut() { room.stage = Stage::Open; }
            return before;
        }
        // Ranked alternating 3v3 Ban Phase runs before Champion Select picks.
        if self.ban_phase_active() {
            self.step_bans(dt, events);
            return before;
        }
        self.settle_bots(events);
        if ready {
            settle = Some(settle.unwrap_or(DRAFT_SETTLE) - dt);
        } else {
            settle = None;
            if left.is_none() {
                left = Some(self.last_call_seconds());
                events.push(json!({"kind":"crownfall_last_call","seconds":left}));
            }
        }
        if let Some(left) = left.as_mut() { *left -= dt; }
        let out_of_time = left.is_some_and(|left| left <= 0.0);
        if let Some(room) = self.flow.room.as_mut() { room.stage = Stage::Call { left, settle }; }
        if !out_of_time && !settle.is_some_and(|settle| settle <= 0.0) { return before; }
        // Whoever is still choosing plays the champion on their card, or the
        // first suited unlocked one a team mate has not locked.
        for index in 0..self.players.len() {
            if self.players[index].selected { continue; }
            let p = &self.players[index];
            let pick = if self.is_champion_banned(p.champ)
                || self.draft_taken(index, p.champ)
                || !p.is_unlocked(p.champ)
            {
                (0..CHAMPIONS.len())
                    .filter(|champion| {
                        !self.is_champion_banned(*champion)
                            && !self.draft_taken(index, *champion)
                            && p.is_unlocked(*champion)
                    })
                    .min_by_key(|champion| !p.position
                        .is_some_and(|position| champion_allowed(position, *champion)))
                    .unwrap_or(ROLE_DEFAULT[p.slot % ROLE_DEFAULT.len()])
            } else { p.champ };
            let p = &mut self.players[index];
            Self::set_champion(p, pick);
            p.selected = true;
            p.seating.suggested = None;
            events.push(json!({"kind":"crownfall_auto_pick","seat":p.seat,"champ":p.champ,
                "position":p.position}));
        }
        self.settle_bots(events);
        if let Some(room) = self.flow.room.as_mut() { room.swaps.clear(); }
        DRAFT
    }
    /// A dropped person's seat is held a minute in the open room, then it
    /// is a bot's again. Once the host has begun it is held for the match.
    pub(super) fn step_away(&mut self, dt: f32) {
        if self.time >= DRAFT
            || self.flow.room.as_ref().map(|room| room.stage) != Some(Stage::Open) { return; }
        let mut gone = Vec::new();
        for p in self.players.iter_mut().filter(|p| !p.is_bot) {
            p.seating.away_for = if p.away { p.seating.away_for + dt } else { 0.0 };
            if p.seating.away_for >= AWAY_HOLD { gone.push(p.seat); }
        }
        for seat in gone { self.vacate_seat(seat, "away"); }
    }
    /// The move a person asks for is refused when it would unbalance two
    /// teams of people, or leave Blue when people play together.
    pub(super) fn seat_move_allowed(&mut self, seat: u8, team: u8, events: &mut Vec<Value>) -> bool {
        let Some(split) = self.flow.room.as_ref().map(|room| room.split) else { return true };
        let Some(mover) = self.players.iter_mut().find(|p| p.seat == seat && !p.is_bot) else {
            return false;
        };
        mover.seating.suggested = None;
        let from = mover.team;
        let locked = mover.seating.team_lock;
        if from == team { return true; }
        if let Some(lock) = locked {
            if team != lock {
                events.push(json!({"kind":"crownfall_seat_refused","seat":seat,"why":"team_lock"}));
                return false;
            }
        }
        if !split {
            if team == 0 { return true; }
            events.push(json!({"kind":"crownfall_seat_refused","seat":seat,"why":"together"}));
            return false;
        }
        let mut people = [self.people_on(0, None), self.people_on(1, None)];
        let before = people[0].abs_diff(people[1]);
        people[usize::from(from)] -= 1;
        people[usize::from(team)] += 1;
        let after = people[0].abs_diff(people[1]);
        if after <= 1 || after < before { return true; }
        events.push(json!({"kind":"crownfall_seat_refused","seat":seat,"why":"balance",
            "blue":people[0],"red":people[1]}));
        false
    }
    /// The host's Teams setting. Going back to one side moves Red's people
    /// to Blue's bot seats in the order they sat down, or is refused.
    pub fn set_split(&mut self, split: bool) -> Result<(), SeatError> {
        if self.time >= DRAFT { return Err(SeatError::Started); }
        let Some(room) = self.flow.room.as_mut() else { return Err(SeatError::Started) };
        if room.cross_lobby && !split { return Err(SeatError::Started); }
        if room.split == split { return Ok(()); }
        if split {
            room.split = true;
            return Ok(());
        }
        let mut reds = self.players.iter().filter(|p| p.team == 1 && !p.is_bot)
            .map(|p| (p.seating.joined, p.seat, p.slot)).collect::<Vec<_>>();
        reds.sort_unstable();
        let open = (0..self.players.len())
            .filter(|&index| self.open_seat(index) && self.players[index].team == 0).count();
        if reds.len() > open { return Err(SeatError::Together { open, people: reds.len() }); }
        if let Some(room) = self.flow.room.as_mut() {
            room.split = false;
            room.swaps.clear();
        }
        let side = self.side_size();
        let mut said = std::mem::take(&mut self.flow.said);
        for (_, seat, slot) in reds {
            let free = |slot: usize| (0..self.players.len()).any(|index| self.open_seat(index)
                && self.players[index].team == 0 && self.players[index].slot == slot);
            let Some(target) = Some(slot).filter(|slot| free(*slot))
                .or_else(|| (0..side).find(|slot| free(*slot))) else { continue };
            self.take_seat(seat, target, &mut said);
        }
        self.flow.said = said;
        Ok(())
    }
    fn swap_busy(&self, seat: u8) -> bool {
        self.flow.room.as_ref().is_some_and(|room| room.swaps.iter()
            .any(|swap| swap.from == seat || swap.to == seat))
    }
    /// Swap requests between two people: asked, answered, cancelled, lapsed.
    fn step_swaps(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.flow.room.is_none() { return; }
        for index in 0..self.players.len() {
            let p = &self.players[index];
            if p.is_bot { continue; }
            let seat = p.seat;
            let command = p.orders.command;
            match command {
                Some(ArenaCommand::SwapAsk { seat: target }) => self.swap_ask(index, target, events),
                Some(ArenaCommand::SwapAnswer { yes }) => {
                    let Some(room) = self.flow.room.as_mut() else { continue };
                    let Some(at) = room.swaps.iter().position(|swap| swap.to == seat) else { continue };
                    let swap = room.swaps.remove(at);
                    if yes { self.swap_seats(swap.from, swap.to, events); }
                    else { self.swap_over(swap, "no", events); }
                }
                Some(ArenaCommand::SwapCancel) => {
                    let Some(room) = self.flow.room.as_mut() else { continue };
                    let Some(at) = room.swaps.iter().position(|swap| swap.from == seat) else { continue };
                    let swap = room.swaps.remove(at);
                    events.push(json!({"kind":"crownfall_swap_over","from":swap.from,
                        "to":swap.to,"why":"cancelled"}));
                }
                _ => {}
            }
        }
        let here = |seat: u8| self.players.iter().any(|p| p.seat == seat && !p.is_bot && !p.away);
        let Some(room) = self.flow.room.as_ref() else { return };
        let mut over = Vec::new();
        let mut kept = Vec::new();
        for mut swap in room.swaps.iter().copied() {
            swap.left -= dt;
            if !here(swap.from) { continue; }
            if !here(swap.to) { over.push((swap, "away")); }
            else if swap.left <= 0.0 { over.push((swap, "lapsed")); }
            else { kept.push(swap); }
        }
        let Some(room) = self.flow.room.as_mut() else { return };
        room.swaps = kept;
        for row in &mut room.declined { row.2 -= dt; }
        room.declined.retain(|row| row.2 > 0.0);
        for (swap, why) in over { self.swap_over(swap, why, events); }
    }
    fn swap_over(&mut self, swap: Swap, why: &'static str, events: &mut Vec<Value>) {
        if let Some(room) = self.flow.room.as_mut() {
            room.declined.push((swap.from, swap.to, SWAP_COOLDOWN));
        }
        events.push(json!({"kind":"crownfall_swap_over","from":swap.from,"to":swap.to,"why":why}));
    }
    fn swap_ask(&mut self, index: usize, target: u8, events: &mut Vec<Value>) {
        let seat = self.players[index].seat;
        let side = self.side_size() as u8;
        let (team, slot) = (target / side, usize::from(target % side));
        let Some(other) = self.players.iter().position(|p| p.team == team && p.slot == slot) else {
            return;
        };
        if other == index { return; }
        if self.players[other].is_bot {
            self.take_seat(seat, usize::from(target), events);
            return;
        }
        let to = self.players[other].seat;
        let locked_mismatch = self.players[index].seating.team_lock.is_some_and(|t| t != team)
            || self.players[other].seating.team_lock.is_some_and(|t| t != self.players[index].team);
        let cooling = self.flow.room.as_ref().and_then(|room| room.declined.iter()
            .find(|row| row.0 == seat && row.1 == to).map(|row| row.2));
        let why = if locked_mismatch { Some("team_lock") }
            else if self.swap_busy(seat) || self.swap_busy(to) { Some("busy") }
            else if self.players[other].away { Some("away") }
            else if cooling.is_some() { Some("cooldown") }
            else { None };
        if let Some(why) = why {
            events.push(json!({"kind":"crownfall_swap_refused","seat":seat,"to":to,"why":why,
                "seconds":cooling}));
            return;
        }
        if let Some(room) = self.flow.room.as_mut() {
            room.swaps.push(Swap { from: seat, to, left: SWAP_SECONDS });
        }
        events.push(json!({"kind":"crownfall_swap_asked","from":seat,"to":to,
            "seconds":SWAP_SECONDS}));
    }
    /// Two people trade places. Each keeps their pick unless a locked team
    /// mate on the new side holds it; then they choose again.
    fn swap_seats(&mut self, a: u8, b: u8, events: &mut Vec<Value>) {
        let (Some(first), Some(second)) = (self.players.iter().position(|p| p.seat == a),
            self.players.iter().position(|p| p.seat == b)) else { return };
        if self.players[first].seating.team_lock.is_some_and(|t| t != self.players[second].team)
            || self.players[second].seating.team_lock.is_some_and(|t| t != self.players[first].team)
        {
            return;
        }
        let place = |p: &Fighter| (p.team, p.slot, p.position);
        let (at_first, at_second) = (place(&self.players[first]), place(&self.players[second]));
        (self.players[first].team, self.players[first].slot, self.players[first].position) = at_second;
        (self.players[second].team, self.players[second].slot, self.players[second].position) = at_first;
        let start_gold = self.start_gold();
        let free_boots = self.is_crown_train();
        let layout = self.layout();
        for index in [first, second] {
            let held = self.players[index].selected
                && self.draft_taken(index, self.players[index].champ);
            let p = &mut self.players[index];
            p.seating.suggested = None;
            if held {
                Self::draft_unconfirm(p, start_gold, free_boots);
                events.push(json!({"kind":"crownfall_draft_taken","seat":p.seat,"team":p.team,
                    "champ":p.champ,"why":"swap"}));
            }
            let (x, z) = layout.draft_spawn(p.team, p.slot);
            p.runner = Runner::at(x, z).with_width(p.width);
        }
        events.push(json!({"kind":"crownfall_swap_done","from":a,"to":b}));
    }
    /// What the room adds to a seat's snapshot entry.
    pub(super) fn seating_view(&self, index: usize, player: &mut Value) {
        if self.flow.room.is_none() { return; }
        let p = &self.players[index];
        player["suggested"] = json!(p.seating.suggested.is_some());
        player["reason"] = json!(p.seating.suggested);
        player["joining"] = json!(p.seating.joining.map(|(seat, _)| seat));
        player["joining_in"] = json!(p.seating.joining.map(|(_, waited)| (JOIN_WAIT - waited).max(0.0)));
        player["joined"] = json!(p.seating.joined);
        player["away_left"] = json!((p.absent() && self.time < DRAFT
            && self.flow.room.as_ref().is_some_and(|room| room.stage == Stage::Open))
            .then(|| (AWAY_HOLD - p.seating.away_for).max(0.0)));
        if let Some(lock) = p.seating.team_lock {
            player["team_lock"] = json!(lock);
        }
    }
    /// The room's part of `draft_flow`.
    pub(super) fn room_view(&self, view: &mut Value) {
        let Some(room) = self.flow.room.as_ref() else { return };
        view["room"] = json!(true);
        view["open"] = json!(room.stage == Stage::Open);
        view["split"] = json!(room.split);
        view["cross_lobby"] = json!(room.cross_lobby);
        view["bot_skill"] = json!(self.players.iter().find(|p| p.is_bot).map(|p| p.skill));
        let (left, settle) = match room.stage {
            Stage::Call { left, settle } => (left, settle),
            Stage::Open => (None, None),
        };
        view["last_call"] = json!(left.filter(|_| settle.is_none()).map(|left| left.max(0.0)));
        view["ends_in"] = json!(settle.map(|settle| settle.max(0.0)));
        view["warn"] = json!(room.stage != Stage::Open);
        view["swaps"] = json!(room.swaps.iter().map(|swap| json!({"from":swap.from,
            "to":swap.to,"left":swap.left.max(0.0)})).collect::<Vec<_>>());
    }
    /// Whether a person could sit down in the running match right now.
    pub(super) fn late_join_view(&self) -> Value {
        if self.flow.room.is_none() || self.time < DRAFT { return Value::Null; }
        let sides = self.sides_for(None);
        let open = !self.late_join_closed() && (0..self.players.len())
            .any(|index| self.open_seat(index) && sides.contains(&self.players[index].team));
        json!({"open":open,"closed":self.late_join_closed(),"sides":sides})
    }
}

#[cfg(test)]
mod cross_lobby_seat_tests {
    use super::*;

    #[test]
    fn team_lock_constrains_join_move_and_swap() {
        let mut game = PetArena::new_format_room(KEYS[1], true, 0.7, 11);
        game.set_cross_lobby(true);
        assert_eq!(game.set_split(false), Err(SeatError::Started));

        // Seat 0 locked to Blue (0), Seat 1 locked to Red (1).
        assert_eq!(game.join_seat_locked(&Contestant::person(0), &[], None, Some(0)), Ok(false));
        assert_eq!(game.join_seat_locked(&Contestant::person(1), &[], None, Some(1)), Ok(false));
        assert_eq!(game.players.iter().find(|p| p.seat == 0).unwrap().team, 0);
        assert_eq!(game.players.iter().find(|p| p.seat == 1).unwrap().team, 1);

        // Cannot join explicit seat on wrong team.
        assert_eq!(game.join_seat_locked(&Contestant::person(2), &[], Some(4), Some(0)), Err(SeatError::NotOpen));
        assert_eq!(game.join_seat_locked(&Contestant::person(2), &[], Some(5), Some(1)), Ok(false));

        // Cannot move across teams, can move within own team.
        let mut events = Vec::new();
        assert!(!game.seat_move_allowed(0, 1, &mut events));
        assert!(events.iter().any(|e| e["kind"] == "crownfall_seat_refused" && e["why"] == "team_lock"));
        assert!(game.seat_move_allowed(0, 0, &mut events));

        game.take_seat(0, 2, &mut events);
        assert_eq!(game.players.iter().find(|p| p.seat == 0).unwrap().team, 0);
        assert_eq!(game.players.iter().find(|p| p.seat == 0).unwrap().slot, 2);

        // Swap across teams is refused.
        let red_seat = game.players.iter().find(|p| p.seat == 1).map(|p| p.team * 4 + p.slot as u8).unwrap();
        game.arena_action(0, ArenaAction::Command(ArenaCommand::SwapAsk { seat: red_seat }));
        let mut step_events = Vec::new();
        game.step(&[], 1.0 / 60.0, &mut step_events);
        assert!(step_events.iter().any(|e| e["kind"] == "crownfall_swap_refused" && e["why"] == "team_lock"));

        // start_last_call immediately enters Stage::Call.
        game.start_last_call();
        assert_eq!(game.room_stage(), Some(RoomStage::Call));
        assert!(matches!(game.flow.room.as_ref().unwrap().stage, Stage::Call { left: Some(_), settle: None }));
    }

    #[test]
    fn ranked_ban_phase_alternates_3v3_blocks_banned_picks_and_unranked_skips_bans() {
        // Unranked room skips ban phase completely.
        let mut casual = PetArena::new_format_room(KEYS[1], true, 0.7, 21);
        casual.join_seat_locked(&Contestant::person(0), &[], None, Some(0)).unwrap();
        casual.start_last_call();
        assert!(!casual.ban_phase_active());
        let casual_snap = casual.snapshot();
        assert_eq!(casual_snap["ranked"], false);
        assert_eq!(casual_snap["draft_phase"], "pick");
        assert!(casual_snap.get("bans").is_none());

        // Ranked room runs alternating 3v3 bans: Blue, Red, Blue, Red, Blue, Red.
        let mut ranked = PetArena::new_format_room(KEYS[1], true, 0.7, 23);
        ranked.set_cross_lobby(true);
        ranked.set_ranked(true);
        ranked.join_seat_locked(&Contestant::person(0), &[], None, Some(0)).unwrap();
        ranked.join_seat_locked(&Contestant::person(1), &[], None, Some(1)).unwrap();
        ranked.start_last_call();
        assert!(ranked.ban_phase_active());
        assert_eq!(ranked.snapshot()["draft_phase"], "ban");
        assert_eq!(ranked.snapshot()["ban_turn"], 0);

        let mut ev = Vec::new();
        // Picks are blocked during ban phase.
        ranked.arena_action(0, ArenaAction::Command(ArenaCommand::DraftConfirm { champion: 5 }));
        ranked.step(&[], 1.0 / 60.0, &mut ev);
        assert!(!ranked.players.iter().find(|p| p.seat == 0).unwrap().selected);

        // Wrong team (Red) cannot ban on Blue's turn (turn 0).
        ranked.arena_action(1, ArenaAction::Command(ArenaCommand::DraftBanConfirm { champion: 2 }));
        ranked.step(&[], 1.0 / 60.0, &mut ev);
        assert_eq!(ranked.snapshot()["ban_turn"], 0);

        // Execute 6 alternating bans: Blue(0), Red(1), Blue(2), Red(3), Blue(4), Red(5).
        let turns: [(u8, u8); 6] = [(0, 0), (1, 1), (0, 2), (1, 3), (0, 4), (1, 5)];
        for (idx, (seat, champ)) in turns.into_iter().enumerate() {
            ev.clear();
            ranked.arena_action(seat, ArenaAction::Command(ArenaCommand::DraftBanPreview { champion: champ }));
            ranked.step(&[], 1.0 / 60.0, &mut ev);
            assert_eq!(ranked.snapshot()["bans"][idx]["champion"], champ);
            ranked.arena_action(seat, ArenaAction::Command(ArenaCommand::DraftBanConfirm { champion: champ }));
            ranked.step(&[], 1.0 / 60.0, &mut ev);
            assert_eq!(ranked.snapshot()["ban_turn"], idx + 1);
            assert!(ranked.is_champion_banned(usize::from(champ)));
        }

        // After 6 bans, draft transitions to Champion Select ("pick").
        assert!(!ranked.ban_phase_active());
        assert_eq!(ranked.snapshot()["draft_phase"], "pick");

        // Trying to pick a banned champion (0) is rejected with `crownfall_draft_banned`.
        ev.clear();
        ranked.arena_action(0, ArenaAction::Command(ArenaCommand::DraftConfirm { champion: 0 }));
        ranked.step(&[], 1.0 / 60.0, &mut ev);
        assert!(!ranked.players.iter().find(|p| p.seat == 0).unwrap().selected);
        assert!(ev.iter().any(|e| e["kind"] == "crownfall_draft_banned" && e["champ"] == 0));

        // Picking an unbanned champion (6) succeeds!
        ev.clear();
        ranked.arena_action(0, ArenaAction::Command(ArenaCommand::DraftConfirm { champion: 6 }));
        ranked.step(&[], 1.0 / 60.0, &mut ev);
        assert!(ranked.players.iter().find(|p| p.seat == 0).unwrap().selected);
        assert_eq!(ranked.players.iter().find(|p| p.seat == 0).unwrap().champ, 6);
    }
}
