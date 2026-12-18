//! Bot drafting and decisions, and the guard that keeps bots out of towers.
use super::*;

const BOT_MANA_RESERVE: f32 = 0.6;
/// A Sharp bot keeps less back: it clears waves with its first ability
/// down to this share of its mana.
const BOT_SHARP_MANA_RESERVE: f32 = 0.45;
/// A Roamer with nothing else to clear waits this long for a camp to return.
const BOT_CAMP_WAIT: f32 = 6.0;
/// Seconds into a Clash, and into a Rush, from which bots in a group take
/// a tower without pets.
pub const BOT_PACK_FROM: f32 = 240.0;
pub const SHORT_BOT_PACK_FROM: f32 = 420.0;
pub const SHORT_RACE_HEALTH: f32 = 0.5;
/// A Roamer holds to a gank this long before it weighs it again: the walk
/// from a camp to a lane.
const BOT_GANK_LOCK: f32 = 10.0;
/// Enemy champions this near a team's exposed Crown call its bots home,
/// and a bot further than this from its hut recalls to get there.
const BOT_BASE_ALARM: f32 = 14.0;
const BOT_BASE_RECALL: f32 = 34.0;
/// The seconds before the Rift opens between which a worn bot recalls to
/// be fit for it.
const BOT_RIFT_PREPARE: (f32, f32) = (55.0, 32.0);
/// A bot at a tower under this share of its health finishes it rather
/// than answer the Rift.
const BOT_SIEGE_OVER_RIFT: f32 = 0.2;
/// How long before the Rift opens a bot sets out for it.
const BOT_RIFT_LEAD: f32 = 22.0;
/// A Sharp bot keeps its ultimate for the Rift from this long before it
/// opens.
pub(super) const BOT_ULTIMATE_FOR_RIFT: f32 = 45.0;

/// Behaviours `Tuning::bots_off` can switch off for a comparison.
pub const BOT_FARMS_AT_TOWER: u32 = 1;
pub const BOT_EASY_RIFT_LATE: u32 = 2;
pub const BOT_DODGES: u32 = 4;
pub const BOT_SHARP_SAVES_ULTIMATE: u32 = 8;
pub const BOT_WEAVES_RESETS: u32 = 16;
/// Seconds an Easy, a Steady and a Sharp bot needs to see a circle about
/// to land or a shot in the air before it moves out of the way.
pub const BOT_REACTION: [f32; 3] = [0.50, 0.20, 0.11];
/// How far outside a warned shape a bot wants to stand.
const BOT_DODGE_MARGIN: f32 = 0.3;

/// Crownfall's three bot difficulties.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BotTier { Easy, Steady, Sharp }
pub fn bot_tier(skill: f32) -> BotTier {
    if skill < 0.5 { BotTier::Easy } else if skill < 0.85 { BotTier::Steady } else { BotTier::Sharp }
}
/// An Easy bot uses one ability, then waits this long before the next.
pub const EASY_CAST_GAP: f32 = 1.6;
/// A team pushes a tower together while this many enemy champions are
/// down for at least `BOT_SIEGE_RESPAWN` more seconds.
const BOT_SIEGE_DOWN: usize = 2;
const BOT_SIEGE_RESPAWN: f32 = 7.0;
/// How far from the tower a bot answering a siege call falls in with the
/// ordinary tower rules.
const BOT_SIEGE_NEAR: f32 = 15.0;
/// A bot trades with its lane opponent when ahead by this share of health,
/// and gives ground when behind by `BOT_TRADE_BEHIND`.
const BOT_TRADE_AHEAD: f32 = 0.15;
const BOT_TRADE_BEHIND: f32 = 0.25;
const BOT_TRADE_LANE: f32 = 30.0;
/// Rush: the share of its health a bot needs to count toward a push, how
/// near a tower an enemy champion guards it, and the health under which a
/// bot nobody is on goes home.
const BOT_RUSH_FIT: f32 = 0.35;
const BOT_RUSH_GUARD: f32 = 16.0;
const BOT_RUSH_HOME: f32 = 0.42;

pub(super) fn bot_champion(role: usize, seed: u64) -> usize {
    let options: &[usize] = match role {
        0 => &[3, 7, HOOKBILL, CINDERCLAW, MIRETOAD, BOREALIS, IRONPAW, RIMEBULL,
            GRITFANG, KETTLESHELL, SNAPJAWS, HONEYGRIT, QUILLSTRIDE, PUFFGUARD, BUNKERCRAB, TUSKRAM],
        1 => &[0, 1, 5, FLINTFINCH, SLEETJAW, DUSKQUILL, VOLTRAM, TINKERTUSK, KESTREL, SOOTWHISKER,
            NIGHTLYNX, VESPERWING, GLASSVEIL, FLICKERFANG, SPITJET, PEBBLEPOP, SNAPCLAW],
        2 => &[2, 6, 9, STARWEAVER, RUMBLEHORN, CRAGBEAVER, ECHOJAY, SOOTBARREL, GOSSAMER,
            LOOMMOTH, CLOCKOWL, QUIRKYBILL],
        _ => &[4, 8, GLIMMERBELL, CHINCHIME, AXLBLOOM],
    };
    // Each role draws from its own bits, so smaller lobbies see every
    // combination of picks rather than a few that repeat in step.
    let mut value = seed.wrapping_add(0x9E3779B97F4A7C15);
    value = (value ^ value >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
    value = (value ^ value >> 27).wrapping_mul(0x94D049BB133111EB);
    value ^= value >> 31;
    options[(value >> (role * 16) & 0xFFFF) as usize % options.len()]
}
pub(super) fn bot_champion_for_position(position: usize, seed: u64) -> usize {
    let choices: Vec<usize> = (0..CHAMPIONS.len())
        .filter(|&c| champion_allowed(position, c))
        .collect();
    // Each seat draws from its own bits of the seed, so every combination
    // of picks turns up and a champion's results are not tied to a team mate's.
    let mut value = seed.wrapping_add(0xA24BAED4963EE407);
    if position >= 4 {
        value = value.wrapping_add(0x9E3779B97F4A7C15);
    }
    value = (value ^ value >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
    value = (value ^ value >> 27).wrapping_mul(0x94D049BB133111EB);
    value ^= value >> 31;
    let pick = choices[(value >> ((position % 4) * 16) & 0xFFFF) as usize % choices.len()];
    // Some champions suit multiple roles; one team never fields duplicates.
    if position > 0 {
        let taken: Vec<usize> = (0..position)
            .map(|pos| bot_champion_for_position(pos, seed))
            .collect();
        if taken.contains(&pick) {
            let at = choices.iter().position(|&champ| champ == pick).unwrap_or(0);
            for step in 1..choices.len() {
                let candidate = choices[(at + step) % choices.len()];
                if !taken.contains(&candidate) {
                    return candidate;
                }
            }
        }
    }
    pick
}
pub(super) fn bot_champion_for_team_position(position: usize, seed: u64, team: u8) -> usize {
    // Adjacent match seeds swap each role matchup between the two teams.
    let matchup = seed / 2;
    let side = u64::from(team) ^ (seed & 1);
    bot_champion_for_position(position, matchup.wrapping_add(side))
}
/// A Duel bot may play any champion. Adjacent match seeds swap the
/// matchup between the two sides.
pub(super) fn duel_bot_champion(seed: u64, team: u8) -> usize {
    let side = u64::from(team) ^ (seed & 1);
    let mut value = (seed / 2).wrapping_add(0xD1B54A32D192ED03);
    value = (value ^ value >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
    value = (value ^ value >> 27).wrapping_mul(0x94D049BB133111EB);
    value ^= value >> 31;
    (value >> (side * 16) & 0xFFFF) as usize % CHAMPIONS.len()
}
impl PetArena {
    pub(super) fn gank_score(&self, index: usize, enemy_index: usize) -> Option<f32> {
        let roamer = &self.players[index];
        if self.kind != 1 || roamer.position != Some(3)
            || self.time < DRAFT + 25.0
            || !self.short && self.rift_calls(BOT_RIFT_LEAD + 6.0)
            || roamer.respawn > 0.0 || roamer.busy
            || roamer.hp < roamer.stats().health * 0.55
            || roamer.mana < ability_spec(roamer.champ, 0).mana {
            return None;
        }
        let enemy = &self.players[enemy_index];
        let layout = self.layout();
        let off_lane = if layout.kind.is_yule_valley() {
            (0..layout.lane_count)
                .map(|lane| layout.lane_distance(lane, (enemy.runner.x, enemy.runner.z)))
                .fold(f32::INFINITY, f32::min)
                > 7.0
        } else {
            (enemy.runner.z - layout.lane_z(if enemy.runner.z < 0.0 { 0 } else { 1 }, enemy.runner.x)).abs() > 7.0
        };
        if enemy.team == roamer.team || !enemy.selected || enemy.respawn > 0.0
            || enemy.busy || self.hidden_from(index, enemy_index)
            || distance(roamer, enemy) > 40.0 { return None; }
        let foe_hp_share = enemy.hp / enemy.stats().health.max(1.0);
        let allies = self.players.iter().filter(|ally| ally.team == roamer.team
                && ally.seat != roamer.seat && ally.selected && ally.respawn <= 0.0
                && ally.hp > ally.stats().health * 0.4
                && distance(ally, enemy) < 15.0).count();
        let backup = self.players.iter().filter(|other| other.team == enemy.team
                && other.seat != enemy.seat && other.respawn <= 0.0
                && distance(other, enemy) < 12.0).count();
        let invading_own_side = layout.team_progress(roamer.team, (enemy.runner.x, enemy.runner.z)) < -2.0
            && distance(roamer, enemy) < 20.0
            && backup == 0
            && foe_hp_share < 0.80;
        let solo_pick = distance(roamer, enemy) < 17.0
            && backup == 0
            && foe_hp_share < 0.48
            && roamer.hp / roamer.stats().health.max(1.0) >= foe_hp_share + 0.15;
        if (off_lane || allies == 0) && !invading_own_side && !solo_pick { return None; }
        if backup > allies && !invading_own_side && !solo_pick { return None; }
        let tower_cover = self.towers.iter().any(|tower| tower.team == enemy.team
                && tower.hp > 0.0 && (tower.x-enemy.runner.x).hypot(tower.z-enemy.runner.z) < 8.0);
        if tower_cover { return None; }
        let vulnerable = 1.0 - enemy.hp / enemy.stats().health;
        let overextended = if layout.team_progress(roamer.team, (enemy.runner.x, enemy.runner.z)) < -4.0 {
            0.75
        } else {
            0.0
        };
        let travel = distance(roamer, enemy);
        Some(vulnerable * 1.5 + overextended + allies.min(2) as f32 * 0.5
            - backup as f32 * 0.45 - (travel / 60.0))
    }
    /// A camp standing on the Roamer's side is worth more than a middling gank.
    pub(super) fn bot_camp_waiting(&self, index: usize) -> bool {
        let layout = self.layout();
        let team = self.players[index].team;
        self.camps.iter().any(|camp| camp.kind == CampKind::Snowlings
            && layout.team_progress(team, (camp.x, camp.z)) < 0.0
            && camp.returns_at.is_none())
    }
    pub(super) fn best_gank(&self, index: usize) -> Option<usize> {
        let wanted = if self.bot_camp_waiting(index) { 1.5 } else { 0.95 };
        self.players.iter().enumerate()
            .filter_map(|(enemy, _)| self.gank_score(index, enemy)
                .filter(|score| *score >= wanted).map(|score| (enemy, score)))
            .max_by(|a,b| a.1.total_cmp(&b.1)).map(|(index,_)| index)
    }
    pub(super) fn bot_runewisp_waits_for_mark(&self, index: usize, target: usize) -> bool {
        let caster = &self.players[index];
        if caster.champ != 2 { return false; }
        let enemy = &self.players[target];
        if enemy.effects.find(EffectKind::Mark, Some(caster.seat), TAG_RUNE).is_some() {
            return false;
        }
        let w_flying = self.skillshots.iter().any(|shot|
            shot.owner == index && shot.slot == 1);
        let in_w_range = distance(caster, enemy) <= aimed_range(2, 1)
            && self.layout().line_clear((caster.runner.x, caster.runner.z),
                (enemy.runner.x, enemy.runner.z));
        let w_ready = caster.ranks[1] > 0 && caster.cooldown[1] <= 0.0
            && caster.mana >= ability_spec(2, 1).mana;
        w_flying || w_ready && in_w_range
    }
    pub(super) fn bot_needs_portal_catchup(&self, index: usize) -> bool {
        let roamer = &self.players[index];
        let side = self.side_size();
        if self.players.len() < side * 2 || roamer.position != Some(3)
            || !self.party_contests
            || self.crown_open(0) || self.crown_open(1) {
            return false;
        }
        let mut lane_levels = self.players.iter()
            .filter(|ally| ally.team == roamer.team && ally.position != Some(3))
            .map(|ally| ally.level).collect::<Vec<_>>();
        if lane_levels.len() != side - 1 { return false; }
        lane_levels.sort_unstable();
        lane_levels[lane_levels.len() / 2].saturating_sub(roamer.level) >= 3
    }
    /// Only a Roamer bot takes a portal, and only while its team has
    /// everyone up and nothing at home to answer.
    fn bot_portal_free(&self, index: usize) -> bool {
        let p = &self.players[index];
        self.party_contests && self.kind == 1 && !self.short && self.time >= DRAFT
            && p.position == Some(3) && p.selected && p.respawn <= 0.0 && !p.busy
            && self.portal_cd <= 0.0 && self.side_bout.is_none()
            && !self.rift.open && !self.crown_open(0) && !self.crown_open(1)
            && !self.base_threatened(p.team)
            && self.players.iter().all(|ally| ally.team != p.team || ally.in_play())
    }
    fn bot_may_open_portal(&self, team: u8) -> bool {
        self.portal_lapsed[team as usize]
            .is_none_or(|lapsed| self.time - lapsed >= PORTAL_BOT_RETRY)
    }
    /// An enemy is waiting and this bot can walk to its own pad in time.
    pub(super) fn bot_can_answer_portal(&self, index: usize) -> bool {
        let p = &self.players[index];
        let pad = self.layout().portals[p.team as usize];
        self.portal_queue.as_ref().is_some_and(|queue|
            self.players.iter().any(|other| other.seat == queue.seat && other.team != p.team)
                && (pad.0 - p.runner.x).hypot(pad.1 - p.runner.z) - 2.5
                    <= p.speed() * (queue.remaining - 1.0))
    }
    pub(super) fn bot_does(&self, behaviour: u32) -> bool {
        self.tuning.bots_off & behaviour == 0
    }
    /// Rush in overtime.
    fn racing(&self) -> bool {
        self.short_overtime()
    }
    fn pack_from(&self) -> f32 {
        if self.short { self.tuning.short_pack_from } else { self.tuning.pack_from }
    }
    /// A number from 0 to 1 that differs by match and by seat on a team,
    /// and is the same for the two champions sharing a seat: bots vary
    /// their timing by it, so two matches with the same draft differ and a
    /// mirrored match stays a mirror.
    pub(super) fn bot_quirk(&self, index: usize, salt: u64) -> f32 {
        let p = &self.players[index];
        let mut value = self.seed ^ (p.slot as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15)
            ^ salt.wrapping_mul(0xD6E8FEB86659FD93);
        value = (value ^ value >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
        value = (value ^ value >> 27).wrapping_mul(0x94D049BB133111EB);
        ((value ^ value >> 31) >> 40) as f32 / (1u64 << 24) as f32
    }
    /// Enemy champions (or on 5v5 Summit, enemy siege waves) are at a team's exposed last tower or Crown.
    pub(super) fn base_threatened(&self, team: u8) -> bool {
        if self.kind != 1 || self.short || self.time < DRAFT { return false; }
        let home = self.layout().crowns[usize::from(team)];
        let alarm = if self.map == MapKind::Summit { 28.0 } else { BOT_BASE_ALARM };
        let exposed = self.crown_open(1 - usize::from(team))
            || self.towers.iter().enumerate().any(|(tower, t)| t.team == team && t.tier == 2
                && t.hp > 0.0 && self.tower_open(tower));
        if !exposed { return false; }
        let champ_near = self.players.iter().any(|enemy| enemy.team != team && enemy.in_play()
            && (enemy.runner.x - home.0).hypot(enemy.runner.z - home.1) < alarm);
        if champ_near { return true; }
        if self.map == MapKind::Summit {
            let mut threat_pets = 0usize;
            for m in &self.minions {
                if m.team == team || m.hp <= 0.0 || m.camp.is_some() { continue; }
                let dx = m.x - home.0;
                let dz = m.z - home.1;
                if dx * dx + dz * dz < alarm * alarm {
                    if m.kind == PetKind::Plow { return true; }
                    threat_pets += 1;
                    if threat_pets >= 3 { return true; }
                }
            }
        }
        false
    }
    /// Enemy champions are at this team's exposed Crown (all modes, including Duel and Rush).
    pub(super) fn crown_under_attack(&self, team: u8) -> bool {
        if self.kind != 1 || self.time < DRAFT || !self.crown_open(1 - usize::from(team)) {
            return false;
        }
        let home = self.layout().crowns[usize::from(team)];
        self.players.iter().enumerate().any(|(other, enemy)| enemy.team != team
            && enemy.in_play() && !self.hidden_from_team(team, other)
            && (enemy.runner.x - home.0).hypot(enemy.runner.z - home.1) < BOT_BASE_ALARM)
    }
    /// A bot far from its threatened base goes home: by recall when nobody
    /// is on it, on foot otherwise. Close to home, the fight is picked
    /// further down.
    fn bot_defend_base(&self, index: usize) -> Option<Input> {
        let p = &self.players[index];
        if !p.in_play() || p.hp < p.stats().health * 0.25 {
            return None;
        }
        let layout = self.layout();
        let home = layout.huts[usize::from(p.team)];
        let away = (p.runner.x - home.0).hypot(p.runner.z - home.1);
        if self.short {
            if !self.crown_under_attack(p.team) {
                return None;
            }
            let enemy_crown = layout.crowns[1 - usize::from(p.team)];
            if self.crown_open(usize::from(p.team))
                && (enemy_crown.0 - p.runner.x).hypot(enemy_crown.1 - p.runner.z) < 18.0 {
                return None;
            }
            if away < 26.0 {
                return None;
            }
        } else if !self.base_threatened(p.team) || away < BOT_BASE_RECALL {
            return None;
        }
        let chased = self.players.iter().enumerate().any(|(other, enemy)| enemy.team != p.team
            && enemy.in_play() && !self.hidden_from(index, other) && distance(p, enemy) < 9.0);
        if !chased && !self.map.is_short() { return Some(Input { pitch: 0.6, ..Default::default() }); }
        let path = layout.bot_path(p, home);
        let (dx, dz) = (path.0 - p.runner.x, path.1 - p.runner.z);
        let gap = dx.hypot(dz).max(0.01);
        Some(Input { stick: Stick { x: dx / gap, z: dz / gap }, yaw: dx.atan2(dz),
            ..Default::default() })
    }
    /// Rush: the enemy tower a team takes now, which is the first one open
    /// while more of its fit champions are in the lane than the enemy has
    /// standing near that tower (they are down, or away at the hut).
    pub(super) fn bot_rush_push(&self, team: u8) -> Option<usize> {
        if self.kind != 1 || !self.short || self.time < DRAFT + MATCH_HOLD + 20.0 { return None; }
        let (index, tower) = self.towers.iter().enumerate()
            .filter(|(index, tower)| tower.team != team && tower.hp > 0.0 && self.tower_open(*index))
            .min_by_key(|(_, tower)| tower.tier)?;
        let mine = self.players.iter().filter(|p| p.team == team && p.in_play()
            && p.hp >= p.stats().health * BOT_RUSH_FIT && (p.runner.x - tower.x).abs() < 30.0).count();
        let guards = self.players.iter().enumerate().filter(|(guard, p)| p.team != team
            && p.in_play() && !self.hidden_from_team(team, *guard)
            && (p.runner.x - tower.x).hypot(p.runner.z - tower.z) < BOT_RUSH_GUARD).count();
        (mine >= self.side.min(2) && mine > guards).then_some(index)
    }
    /// Rush: enemy pets or a pushing enemy team are at this team's first
    /// standing tower.
    pub(super) fn bot_rush_alarm(&self, team: u8) -> bool {
        if self.kind != 1 || !self.short || self.time < DRAFT + MATCH_HOLD { return false; }
        let front = self.towers.iter().enumerate()
            .filter(|(index, tower)| tower.team == team && tower.hp > 0.0 && self.tower_open(*index))
            .min_by_key(|(_, tower)| tower.tier);
        let Some((index, tower)) = front else { return false };
        self.bot_rush_push(1 - team) == Some(index)
            && self.players.iter().enumerate().any(|(pusher, p)| p.team != team && p.in_play()
                && !self.hidden_from_team(team, pusher))
            || self.minions.iter().any(|m| m.team != team && m.hp > 0.0
                && (m.x - tower.x).hypot(m.z - tower.z) < TOWER_RANGE + 2.0)
    }
    /// The enemy tower a team should take together now, if any: with two
    /// enemies down, or one while its own pets are Surged, the most worn
    /// open tower.
    pub(super) fn bot_siege_call(&self, team: u8) -> Option<usize> {
        if self.kind != 1 || self.short || self.time < DRAFT + 120.0 || self.rift.open
            || self.base_threatened(team) {
            return None;
        }
        let down = self.players.iter().filter(|enemy| enemy.team != team && enemy.selected
            && enemy.respawn > BOT_SIEGE_RESPAWN).count();
        let standing = |side: u8| self.players.iter()
            .filter(|p| p.team == side && p.in_play()).count();
        if standing(team) < standing(1 - team) + 1 { return None; }
        let late_push_window = self.time >= DRAFT + 600.0 && down >= 1;
        if down < BOT_SIEGE_DOWN && !(down >= 1 && self.surging(team)) && !late_push_window {
            return None;
        }
        self.towers.iter().enumerate()
            .filter(|(index, tower)| tower.team != team && tower.hp > 0.0 && self.tower_open(*index))
            .min_by(|a, b| (a.1.hp / a.1.max_hp).total_cmp(&(b.1.hp / b.1.max_hp))
                .then(b.1.lane.cmp(&a.1.lane)))
            .map(|(index, _)| index)
    }
    /// A healthy bot far from the tower its team has called walks to it,
    /// along the lane and behind its own pets.
    pub(super) fn bot_siege(&mut self, index: usize) -> Option<Input> {
        let p = &self.players[index];
        if !p.in_play() || p.hp < p.stats().health * 0.5 { return None; }
        let tower_index = self.bot_siege_call(p.team)?;
        let tower = &self.towers[tower_index];
        let site = (tower.x, tower.z);
        let gap = (site.0 - p.runner.x).hypot(site.1 - p.runner.z);
        if gap < BOT_SIEGE_NEAR { return None; }
        let layout = self.layout();
        let path = tower.lane.map_or_else(|| layout.bot_path(p, site), |lane| layout.bot_lane_path(p, lane, site));
        let (dx, dz) = (path.0 - p.runner.x, path.1 - p.runner.z);
        let step = dx.hypot(dz).max(0.01);
        let input = Input { stick: Stick { x: dx / step, z: dz / step }, yaw: dx.atan2(dz),
            ..Default::default() };
        self.bot_ping(index, 1, site);
        Some(input)
    }
    /// The lane opponent a bot should trade with: one in reach, away from
    /// its tower, that the bot is ahead of on health (a Sharp bot also when
    /// its pets outnumber theirs).
    pub(super) fn bot_trade(&self, index: usize) -> Option<usize> {
        let p = &self.players[index];
        let tier = bot_tier(p.skill);
        // Trading is for the lanes, and for as long as the lanes matter:
        // once a last tower can be hit there is a base to break or to guard.
        let base_open = self.crown_open(0) || self.crown_open(1)
            || self.towers.iter().enumerate().any(|(tower, t)| t.tier == 2 && t.hp > 0.0
                && self.tower_open(tower));
        let in_base = if self.map == MapKind::Summit {
            self.layout().team_progress(p.team, (p.runner.x, p.runner.z)).abs() > 102.0
        } else if self.map == MapKind::Yuletide {
            self.layout().team_progress(p.team, (p.runner.x, p.runner.z)).abs() > BOT_TRADE_LANE
        } else {
            p.runner.x.abs() > BOT_TRADE_LANE
        };
        if tier == BotTier::Easy || p.position == Some(3) || in_base || base_open {
            return None;
        }
        let share = p.hp / p.stats().health;
        if share < 0.5 { return None; }
        let reach = p.stats().range.max(aimed_range(p.champ, 0)) + 1.5;
        let pets = |team: u8| self.minions.iter().filter(|m| m.team == team && m.hp > 0.0
            && (m.x - p.runner.x).hypot(m.z - p.runner.z) < 8.0).count();
        let (mine, theirs) = (pets(p.team), pets(1 - p.team));
        self.players.iter().enumerate()
            .filter(|(other, enemy)| enemy.team != p.team && enemy.in_play()
                && !self.hidden_from(index, *other) && distance(p, enemy) < reach)
            .filter(|(_, enemy)| !self.towers.iter().any(|tower| tower.team == enemy.team
                && tower.hp > 0.0
                && (tower.x - enemy.runner.x).hypot(tower.z - enemy.runner.z) < TOWER_RANGE + 1.0))
            .filter(|(_, enemy)| {
                let theirs_share = enemy.hp / enemy.stats().health;
                share >= theirs_share + BOT_TRADE_AHEAD && theirs <= mine + 2
                    || tier == BotTier::Sharp && mine >= theirs + 2 && share >= theirs_share
            })
            .min_by(|a, b| (a.1.hp / a.1.stats().health).total_cmp(&(b.1.hp / b.1.stats().health)))
            .map(|(other, _)| other)
    }
    /// The Roamer's work between ganks: clear the Snowling camps on its own
    /// side and the buff camps when it is fit for them.
    pub(super) fn bot_camps(&self, index: usize) -> Option<Input> {
        let p = &self.players[index];
        if p.position != Some(3) || !p.in_play() || self.camps.is_empty() { return None; }
        let health = p.hp / p.stats().health;
        let fighting_drake = self.camps.iter().any(|camp| {
            camp.kind == CampKind::Frostwyrm && camp.target == Some(p.seat)
        });
        let fighting = self.camps.iter().any(|camp| camp.target == Some(p.seat));
        if health < if fighting_drake { 0.48 } else if fighting { 0.3 } else { 0.5 } { return None; }
        let layout = self.layout();
        let at = (p.runner.x, p.runner.z);
        let gap_to = |row: &Camp| (row.x - at.0).hypot(row.z - at.1);
        let camp = self.camps.iter().enumerate()
            .filter(|(camp, row)| row.returns_at.is_none() && self.camp_creatures(*camp) > 0)
            .filter(|(_, row)| match row.kind {
                CampKind::Snowlings => layout.team_progress(p.team, (row.x, row.z)) < 0.0,
                CampKind::Frostwyrm => {
                    let allies_near = self.players.iter().filter(|a| {
                        a.team == p.team && a.in_play()
                            && (a.runner.x - row.x).hypot(a.runner.z - row.z) < 16.0
                    }).count();
                    // Never suicide solo into the Frostwyrm Glacier Drake raid boss!
                    p.level >= 7
                        && health >= 0.72
                        && (allies_near >= 3 || (allies_near >= 2 && p.level >= 10))
                }
                // Never try to solo Emberhorn/Tidecaller Buff Camps at level 3!
                _ => p.level >= 6 && health >= 0.75 || (row.target == Some(p.seat) && health >= 0.42),
            })
            .min_by(|a, b| gap_to(a.1).total_cmp(&gap_to(b.1)))
            .map(|(camp, _)| camp);
        let Some(camp) = camp else {
            // Nothing stands: wait by the camp that is about to come back.
            let next = self.camps.iter()
                .filter(|row| row.kind == CampKind::Snowlings
                    && layout.team_progress(p.team, (row.x, row.z)) < 0.0)
                .filter(|row| row.returns_at.is_some_and(|back| back - self.time
                    < BOT_CAMP_WAIT + gap_to(row) / p.speed().max(1.0)))
                .min_by(|a, b| a.returns_at.unwrap_or(0.0).total_cmp(&b.returns_at.unwrap_or(0.0))
                    .then(gap_to(a).total_cmp(&gap_to(b))))?;
            let site = if layout.kind == MapKind::Yuletide {
                // Wait right outside the open SE entrance of the Snowling lean-to shelter.
                (next.x + 2.4, next.z + 2.4)
            } else {
                let fwd = layout.team_forward(p.team);
                layout.walk_target((next.x + fwd.0 * 3.0, next.z + fwd.1 * 3.0))
            };
            let path = layout.bot_path(p, site);
            let (dx, dz) = (path.0 - at.0, path.1 - at.1);
            let step = dx.hypot(dz).max(0.01);
            let arrived = (site.0 - at.0).hypot(site.1 - at.1) < 1.0;
            return Some(Input {
                stick: if arrived { Stick::default() } else { Stick { x: dx / step, z: dz / step } },
                yaw: dx.atan2(dz),
                ..Default::default()
            });
        };
        let creature = self.minions.iter()
            .filter(|m| m.hp > 0.0 && m.camp.is_some_and(|(of, _)| usize::from(of) == camp))
            // The weakest one in reach, else the nearest: a creature is
            // solid, so one behind the others cannot be walked to through them.
            .min_by(|a, b| {
                let gap = |m: &Minion| (m.x - at.0).hypot(m.z - at.1);
                let reach = p.stats().range * 0.8;
                (gap(a) > reach).cmp(&(gap(b) > reach))
                    .then(if gap(a) > reach { gap(a).total_cmp(&gap(b)) } else { a.hp.total_cmp(&b.hp) })
                    .then(gap(a).total_cmp(&gap(b)))
            })?;
        let site = (creature.x, creature.z);
        let camp_center = (self.camps[camp].x, self.camps[camp].z);
        let gap = (site.0 - at.0).hypot(site.1 - at.1);
        let range = p.stats().range;
        let layout = self.layout();
        let clear = layout.line_clear(at, site) && layout.line_clear(at, camp_center);
        let walk_goal = if layout.line_clear(at, camp_center) { site } else { camp_center };
        let path = layout.bot_path(p, walk_goal);
        let (dx, dz) = (path.0 - at.0, path.1 - at.1);
        let step = dx.hypot(dz).max(0.01);
        let q_spec = active_ability_spec(p.champ, p.kit.feral, 0);
        let w_spec = active_ability_spec(p.champ, p.kit.feral, 1);
        let e_spec = active_ability_spec(p.champ, p.kit.feral, 2);
        let q_clear = gap < q_spec.range - 0.3 && p.cooldown[0] <= 0.0
            && layout.sight_clear(at, site);
        let w_clear = gap < w_spec.range - 0.3 && p.ranks[1] > 0 && p.cooldown[1] <= 0.0
            && p.mana > p.stats().mana * 0.30 && w_spec.damage[0] > 0.0
            && layout.sight_clear(at, site);
        let e_reach = e_spec.range.max(e_spec.blast);
        let e_clear = gap < e_reach - 0.2 && p.ranks[2] > 0 && p.cooldown[2] <= 0.0
            && p.mana > p.stats().mana * 0.30 && e_spec.damage[0] > 0.0
            && e_spec.dash <= 0.0 && layout.sight_clear(at, site);
        let vesper_e = p.champ == VESPERWING && p.kit.feral && p.ranks[2] > 0
            && p.cooldown[2] <= 0.0 && gap < e_spec.range - 0.3
            && p.mana > p.stats().mana * 0.35 && layout.sight_clear(at, site);
        let vesper_shift = p.champ == VESPERWING && p.cooldown[3] <= 0.0
            && !q_clear && !w_clear && !vesper_e && gap < 6.0
            && p.cooldown[0] > 0.8 && layout.sight_clear(at, site);
        Some(Input {
            stick: if gap > range * 0.8 || path != site || !clear {
                Stick { x: dx / step, z: dz / step }
            } else {
                Stick::default()
            },
            yaw: (site.0 - at.0).atan2(site.1 - at.1),
            arena_target: Some(ArenaTarget::Minion { id: creature.id }),
            fire: q_clear,
            jump: w_clear,
            crouch: e_clear || vesper_e,
            press: vesper_shift.then_some(crate::bout::Press::Both),
            ..Default::default()
        })
    }
    /// How long before the Rift opens a bot sets out for it. An Easy bot
    /// goes only once it has opened.
    pub(super) fn bot_rift_lead(&self, index: usize) -> f32 {
        let quirk = 4.0 * self.bot_quirk(index, 1);
        if bot_tier(self.players[index].skill) == BotTier::Easy && self.bot_does(BOT_EASY_RIFT_LATE) {
            return -quirk;
        }
        BOT_RIFT_LEAD + quirk
    }
    /// Rift duty: walk to the face-off circle shortly before it opens,
    /// stand in it to pull, and fight whoever comes into it.
    fn bot_rift(&self, index: usize, siege_opening: bool) -> Option<Input> {
        let p = &self.players[index];
        if self.kind != 1 || self.duel() || !p.in_play() || siege_opening
            || !self.rift_calls(self.bot_rift_lead(index)) {
            return None;
        }
        let layout = self.layout();
        let (rx, rz) = self.rift_pos();
        let to_rift = (p.runner.x - rx).hypot(p.runner.z - rz);
        let health = p.hp / p.stats().health;
        if health < if to_rift < RIFT_RADIUS { 0.3 } else { 0.5 } { return None; }
        let side = if p.team == 0 { -1.0 } else { 1.0 };
        let at_rift = |other: &Fighter, reach: f32| other.in_play()
            && (other.runner.x - rx).hypot(other.runner.z - rz) < reach;
        let allies = self.players.iter()
            .filter(|ally| ally.team == p.team && at_rift(ally, RIFT_RADIUS + 7.0)).count();
        let enemies = self.players.iter().enumerate().filter(|(other, enemy)|
            enemy.team != p.team && at_rift(enemy, RIFT_RADIUS + 3.0)
            && !self.hidden_from(index, *other)).collect::<Vec<_>>();
        // Badly outnumbered, a bot waits at its own edge for its team.
        let outnumbered = enemies.len() >= allies + 2;
        let station = if layout.kind.is_yule_valley() {
            let fwd = layout.team_forward(p.team);
            let back = if outnumbered { RIFT_RADIUS + 4.0 } else { 3.0 };
            let spread = (p.slot as f32 - (layout.team_size as f32 - 1.0) * 0.5) * 2.0;
            (rx - fwd.0 * back + fwd.1 * spread, rz - fwd.1 * back - fwd.0 * spread)
        } else {
            (rx + side * if outnumbered { RIFT_RADIUS + 4.0 } else { 3.0 },
                rz + (p.slot as f32 - (layout.team_size as f32 - 1.0) * 0.5) * 2.2)
        };
        let path = layout.bot_path(p, station);
        let (dx, dz) = (path.0 - p.runner.x, path.1 - p.runner.z);
        let gap = dx.hypot(dz).max(0.01);
        let arrived = (station.0 - p.runner.x).hypot(station.1 - p.runner.z) < 1.2;
        let walk = Input {
            stick: if arrived { Stick::default() } else { Stick { x: dx / gap, z: dz / gap } },
            yaw: dx.atan2(dz),
            ..Default::default()
        };
        let foe = enemies.iter().filter(|_| !outnumbered)
            .map(|(other, enemy)| (*other, *enemy, distance(p, enemy)))
            .filter(|(_, _, gap)| *gap < 10.0)
            .min_by(|a, b| a.2.total_cmp(&b.2));
        let Some((enemy_index, enemy, gap)) = foe else { return Some(walk) };
        let (dx, dz) = (enemy.runner.x - p.runner.x, enemy.runner.z - p.runner.z);
        let gap = gap.max(0.01);
        let range = p.stats().range;
        // A bot closes on an enemy inside the circle and does not follow
        // one out of it.
        let chase = self.bot_walks_up(index, gap, range * 0.78)
            && (enemy.runner.x - rx).hypot(enemy.runner.z - rz) < RIFT_RADIUS - 0.5;
        Some(Input {
            stick: if chase { Stick { x: dx / gap, z: dz / gap } } else { walk.stick },
            yaw: dx.atan2(dz),
            arena_target: Some(ArenaTarget::Champion { seat: enemy.seat }),
            fire: gap < aimed_range(p.champ, 0) - 0.3 && p.cooldown[0] <= 0.0
                && !self.bot_runewisp_waits_for_mark(index, enemy_index),
            jump: gap < 6.0 && p.cooldown[1] <= 0.0,
            crouch: !matches!(p.champ, 4 | 8) && chase && gap > 4.0 && p.cooldown[2] <= 0.0,
            press: (gap < 5.8 && p.cooldown[3] <= 0.0).then_some(crate::bout::Press::Both),
            ..Default::default()
        })
    }
    /// A Sharp bot away from the Rift with one about to open keeps its
    /// ultimate for the fight there.
    pub(super) fn bot_saves_ultimate(&self, index: usize) -> bool {
        let p = &self.players[index];
        let (rx, rz) = self.rift_pos();
        bot_tier(p.skill) == BotTier::Sharp && self.bot_does(BOT_SHARP_SAVES_ULTIMATE)
            && self.kind == 1 && !self.short && !self.rift.open
            && self.rift_calls(BOT_ULTIMATE_FOR_RIFT)
            && (p.runner.x - rx).hypot(p.runner.z - rz) > RIFT_RADIUS + 8.0
            && !self.base_threatened(p.team)
    }
    /// True when a multi-lane laner is pushed deep onto the enemy half of the map without backup
    /// while at least one enemy champion (especially the Roamer) is alive and unseen in fog.
    pub(super) fn bot_gank_exposed(&self, index: usize) -> bool {
        if self.kind != 1 || self.short || self.is_crown_train() {
            return false;
        }
        let p = &self.players[index];
        if !p.in_play() || p.position == Some(3) {
            return false;
        }
        let layout = self.layout();
        let at = (p.runner.x, p.runner.z);
        // Only exposed once across the river / midline onto the enemy's side of the map.
        if layout.team_progress(p.team, at) <= 2.0 {
            return false;
        }
        // Check distance from nearest standing friendly tower; safe if right near own tower.
        let nearest_own_tower = self.towers.iter()
            .filter(|t| t.team == p.team && t.hp > 0.0)
            .map(|t| (t.x - at.0).hypot(t.z - at.1))
            .fold(f32::INFINITY, f32::min);
        if nearest_own_tower <= 19.0 {
            return false;
        }
        let near_allies = self.players.iter()
            .filter(|a| a.team == p.team && a.in_play() && distance(p, a) < 12.0)
            .count();
        if near_allies >= 2 {
            return false;
        }
        // Any alive enemy currently unseen in fog (particularly an MIA Roamer) is a gank threat.
        self.players.iter().enumerate().any(|(other_i, foe)| {
            foe.team != p.team
                && foe.in_play()
                && self.hidden_from(index, other_i)
                && (foe.position == Some(3) || self.players.len() >= 8)
        })
    }
    /// Opportunistic kill check: prevents bots walking to Rift, portals, camps, or towers
    /// from passively strolling right past a killable or outmatched enemy champion.
    pub(super) fn bot_opportunistic_kill(&self, index: usize) -> Option<Input> {
        if self.kind != 1 || self.time < DRAFT {
            return None;
        }
        let p = &self.players[index];
        if !p.in_play() {
            return None;
        }
        let my_hp_share = p.hp / p.stats().health.max(1.0);
        if my_hp_share < 0.22 {
            return None;
        }
        let tier = bot_tier(p.skill);
        let range = p.stats().range;
        let gank_exposed = tier != BotTier::Easy && self.bot_gank_exposed(index);
        let spot_dist = if gank_exposed {
            range.max(7.2)
        } else {
            match tier {
                BotTier::Sharp => range.max(11.0),
                BotTier::Steady => range.max(9.5),
                BotTier::Easy => range.max(7.0),
            }
        };
        let finish_hp = if gank_exposed {
            0.28
        } else {
            match tier {
                BotTier::Sharp => 0.44,
                BotTier::Steady => 0.36,
                BotTier::Easy => 0.24,
            }
        };
        let near_allies = self.players.iter()
            .filter(|a| a.team == p.team && a.in_play() && distance(p, a) < 11.5)
            .count();
        let enemy_spot_radius = if self.short { 10.5 } else { 14.5 };
        let near_enemies = self.players.iter().enumerate()
            .filter(|(other_i, e)| e.team != p.team && e.in_play()
                && !self.hidden_from(index, *other_i) && distance(p, e) < enemy_spot_radius)
            .count();
        if !self.short && near_enemies > near_allies {
            return None;
        }
        let layout = self.layout();
        let from = (p.runner.x, p.runner.z);
        let (enemy_index, enemy) = self.players.iter().enumerate()
            .filter(|(other_i, other)| *other_i != index
                && other.team != p.team && other.in_play()
                && !other.effects.untouchable()
                && !self.hidden_from(index, *other_i))
            .filter(|(other_i, other)| {
                let d = distance(p, other);
                if d > spot_dist {
                    return false;
                }
                let foe_share = other.hp / other.stats().health.max(1.0);
                let other_at = (other.runner.x, other.runner.z);
                if self.target_behind_enemy_tower(index, other_at) {
                    return false;
                }
                let under_enemy_tower = self.towers.iter().any(|t| t.team == other.team
                    && t.hp > 0.0
                    && (t.x - other.runner.x).hypot(t.z - other.runner.z) < TOWER_RANGE + 0.2);
                if under_enemy_tower && !(foe_share < 0.18 && my_hp_share >= 0.55) {
                    return false;
                }
                let read = self.bot_read_fight(index, *other_i);
                let lethal_finish = tier != BotTier::Easy && read.finishes && d <= range.max(8.5);
                let desperate_finish = foe_share < 0.24 && my_hp_share >= foe_share + 0.06 && d <= range.max(6.5);
                if my_hp_share < 0.32 && !lethal_finish && !desperate_finish {
                    return false;
                }
                let killable = foe_share < finish_hp || lethal_finish;
                let ally_skirmish = tier != BotTier::Easy
                    && my_hp_share >= 0.42
                    && d <= range.max(12.5)
                    && self.players.iter().any(|ally| ally.team == p.team && ally.seat != p.seat
                        && ally.in_play() && distance(ally, other) < 11.5
                        && (ally.mind.focus == Some(other.seat) || self.time - ally.hurt_at < 2.0));
                let clear_advantage = tier != BotTier::Easy
                    && !gank_exposed
                    && d <= range.max(8.0)
                    && my_hp_share >= 0.54
                    && (my_hp_share >= foe_share + 0.16
                        || p.level >= other.level + 2
                        || near_allies > near_enemies
                        || read.odds >= 1.40);
                (killable || clear_advantage || ally_skirmish)
                    && layout.line_clear(from, (other.runner.x, other.runner.z))
            })
            .min_by(|a, b| {
                let sa = a.1.hp / a.1.stats().health.max(1.0);
                let sb = b.1.hp / b.1.stats().health.max(1.0);
                sa.total_cmp(&sb).then_with(|| distance(p, a.1).total_cmp(&distance(p, b.1)))
            })?;
        let dx = enemy.runner.x - p.runner.x;
        let dz = enemy.runner.z - p.runner.z;
        let dist = dx.hypot(dz).max(0.01);
        let foe_share = enemy.hp / enemy.stats().health.max(1.0);
        let hold = if foe_share < 0.40 {
            range * 0.66
        } else if is_melee(p.champ) {
            range * 0.78
        } else {
            range * 0.82
        };
        let stick = if dist > hold {
            Stick { x: dx / dist, z: dz / dist }
        } else if !is_melee(p.champ) && is_melee(enemy.champ) && dist < range * 0.56 {
            let (mut bx, mut bz) = (-dx / dist, -dz / dist);
            if layout.in_wall(from.0 + bx * 1.4, from.1 + bz * 1.4, 0.5) {
                let side = if p.team == 0 { 1.0 } else { -1.0 };
                let (t1x, t1z) = (-dz / dist * side, dx / dist * side);
                let (t2x, t2z) = (-t1x, -t1z);
                if !layout.in_wall(from.0 + t1x * 1.4, from.1 + t1z * 1.4, 0.5) {
                    bx = t1x; bz = t1z;
                } else if !layout.in_wall(from.0 + t2x * 1.4, from.1 + t2z * 1.4, 0.5) {
                    bx = t2x; bz = t2z;
                }
            }
            Stick { x: bx, z: bz }
        } else {
            Stick::default()
        };
        Some(Input {
            stick,
            yaw: dx.atan2(dz),
            arena_target: Some(ArenaTarget::Champion { seat: enemy.seat }),
            fire: dist < aimed_range(p.champ, 0) - 0.25 && p.cooldown[0] <= 0.0
                && !self.bot_runewisp_waits_for_mark(index, enemy_index),
            jump: dist < aimed_range(p.champ, 1).max(6.0) - 0.25 && p.cooldown[1] <= 0.0,
            crouch: !matches!(p.champ, 4 | 8) && dist > 3.5
                && dist < aimed_range(p.champ, 2).max(7.5) && p.cooldown[2] <= 0.0,
            press: (dist < aimed_range(p.champ, 3).max(6.0) - 0.25 && p.cooldown[3] <= 0.0)
                .then_some(crate::bout::Press::Both),
            ..Default::default()
        })
    }
    pub(super) fn bot_decide(&mut self, seat: u8, dt: f32) -> Input {
        if let Some(side) = self.side_bout.as_mut() {
            if side.seats.contains(&seat) {
                return side.game.bot_input(seat, dt);
            }
        }
        let Some(index) = self.players.iter().position(|p| p.seat == seat) else {
            return Input::default();
        };
        // Room requests bot input for a human only while that seat is
        // disconnected. Spend earned points so its temporary AI keeps pace.
        if self.kind == 1 && self.time >= DRAFT && !self.players[index].is_bot {
            Self::spend_bot_point(&mut self.players[index]);
        }
        if self.kind == 1 && self.time >= DRAFT
            && bot_tier(self.players[index].skill) != BotTier::Easy {
            self.forecast_wave();
        }
        let p = &self.players[index];
        if self.kind == 1 && self.time < DRAFT {
            return Input {
                yaw: p.champ as f32,
                // Only Room asks for bot input on an unselected human seat
                // after its connection drops; confirm its current pick.
                pitch: if p.is_bot { 0.0 } else { 1.0 },
                ..Default::default()
            };
        }
        if let Some(input) = self.bot_crown_train(index) {
            return input;
        }
        let p = &self.players[index];
        // Rally before the shop and recall decisions so healthy bots do not
        // spend the entire event channeling recall in a distant lane. Only a
        // siege that is about to pay keeps a bot from the Rift: an open
        // Crown, the last tower, or a tower nearly down.
        let siege_opening = self.kind == 1 && (self.crown_open(p.team as usize)
            || self.towers.iter().enumerate().any(|(tower_index, tower)|
                tower.team != p.team && tower.hp > 0.0 && self.tower_open(tower_index)
                    && (tower.x-p.runner.x).hypot(tower.z-p.runner.z) < 20.0
                    && (tower.tier == 2 || tower.hp < tower.max_hp * BOT_SIEGE_OVER_RIFT)
                    && (self.minions.iter().any(|minion| minion.team == p.team
                        && minion.hp > 0.0
                        && (minion.x-tower.x).hypot(minion.z-tower.z) <= 13.0)
                        || tower.hp <= self.structure_hit(index, tower.max_hp) * BACKDOOR_SHARE)));
        if let Some(input) = self.bot_defend_base(index) { return input; }
        if !self.base_threatened(p.team) {
            let closing_objective = siege_opening
                || self.crown_open(p.team as usize)
                || self.bot_rush_push(p.team).is_some()
                || self.bot_siege_call(p.team).is_some();
            if !closing_objective {
                if let Some(input) = self.bot_opportunistic_kill(index) {
                    return input;
                }
            }
            if let Some(input) = self.bot_answer_human_ping(index) {
                return input;
            }
            if let Some(input) = self.bot_rift(index, siege_opening) {
                if !self.rift.open { self.bot_ping(index, 1, self.rift_pos()); }
                return input;
            }
        }
        let p = &self.players[index];
        let portal_free = self.bot_portal_free(index);
        let portal_priority = portal_free && self.bot_may_open_portal(p.team)
            && (self.time < RIFT_UNLOCK - 70.0
                || self.bot_needs_portal_catchup(index));
        let party_trial_ready = self.can_ring_party_trial(index)
            && !self.base_threatened(p.team)
            && p.hp >= p.stats().health * 0.45
            && p.position == Some(3);
        let layout = self.layout();
        if self.kind == 1 && p.selected && p.respawn <= 0.0 && !p.busy {
            let hp_ratio = p.hp / p.stats().health;
            let mana_ratio = p.mana / p.stats().mana;
            let at_base = layout.at_hut(p.team, p.runner.x, p.runner.z);
            let threat = self.players.iter().any(|enemy| enemy.team != p.team
                && enemy.selected && enemy.respawn <= 0.0 && !enemy.busy
                && (enemy.runner.x-p.runner.x).hypot(enemy.runner.z-p.runner.z) < 10.0);
            // Rush: nobody leaves a push to shop, or a tower under attack.
            let pushing = self.bot_rush_push(p.team).is_some();
            let alarm = self.bot_rush_alarm(p.team);
            let can_shop = self.bot_wants_shop(index) && !pushing && !alarm;
            if at_base {
                // With the enemy at the last tower a bot leaves the hut at
                // half health; if the Crown itself is under attack, even sooner.
                let crown_under_attack = self.crown_under_attack(p.team);
                let rested = if crown_under_attack { hp_ratio >= 0.35 }
                    else if self.base_threatened(p.team) { hp_ratio >= 0.5 }
                    else if alarm { hp_ratio >= 0.7 }
                    else { hp_ratio >= 0.9 && mana_ratio >= 0.75 };
                if !rested {
                    return Input::default();
                }
            } else {
                let near_enemy_tower = self.towers.iter().any(|tower| tower.team != p.team
                    && tower.hp > 0.0
                    && (tower.x-p.runner.x).hypot(tower.z-p.runner.z) < 9.0);
                // With the Rift about to open a worn bot goes home while
                // there is still time to be back for it.
                let preparing = !self.short && !self.rift.open
                    && self.rift_calls(BOT_RIFT_PREPARE.0) && !self.rift_calls(BOT_RIFT_PREPARE.1)
                    && (hp_ratio < 0.65 || mana_ratio < 0.35);
                if self.time > DRAFT + 25.0 && !threat && !near_enemy_tower
                    && !portal_priority && !party_trial_ready && !self.racing()
                    && (can_shop || preparing || hp_ratio < 0.3 && p.flasks == 0
                        || p.position == Some(3) && hp_ratio < 0.45 && p.flasks == 0
                        || self.short && !self.racing() && hp_ratio < BOT_RUSH_HOME && p.flasks == 0
                        || hp_ratio < 0.34 && mana_ratio < 0.55
                        || mana_ratio < 0.12 && hp_ratio < 0.7) {
                    if !self.map.is_short() {
                        return Input { pitch: 0.6, ..Default::default() };
                    }
                }
            }
        }
        if self.kind == 1 && p.champ == 4 && p.selected
            && p.respawn <= 0.0 && !p.busy && p.cooldown[2] <= 0.0
            && p.mana >= ability_spec(p.champ, 2).mana {
            let reach = aimed_range(4, 2) - 0.3;
            let ally = self.players.iter().enumerate()
                .filter(|(i, ally)| *i != index && ally.team == p.team
                    && ally.selected && ally.respawn <= 0.0 && !ally.busy)
                .filter(|(_, ally)| {
                    let d = distance(p, ally);
                    d > 1.5 && d < reach
                        && ally.hp < ally.stats().health * 0.65
                        && self.time - ally.hurt_at < 4.0
                        && layout.line_clear((p.runner.x, p.runner.z),
                            (ally.runner.x, ally.runner.z))
                })
                .min_by(|(_, a), (_, b)| {
                    (a.hp / a.stats().health)
                        .total_cmp(&(b.hp / b.stats().health))
                });
            if let Some((_, ally)) = ally {
                let dx = ally.runner.x - p.runner.x;
                let dz = ally.runner.z - p.runner.z;
                let d = dx.hypot(dz);
                return Input { yaw: dx.atan2(dz), crouch: true, reach: d, ..Default::default() };
            }
        }
        // A roamer who is several levels behind needs the portal reward more
        // than another gank. Let the portal route below take precedence until
        // that gap closes; normal ganks still override early portal trips.
        if self.kind == 1 && p.position == Some(3) && p.respawn <= 0.0 && !p.busy
            && (p.hp < p.stats().health * 0.34
                || !(portal_priority && self.bot_needs_portal_catchup(index)) && !party_trial_ready) {
            let hp_ratio = p.hp / p.stats().health;
            if hp_ratio < 0.34 {
                let home = layout.huts[p.team as usize];
                let waypoint = layout.bot_path(p, home);
                let (dx,dz) = (waypoint.0-p.runner.x, waypoint.1-p.runner.z);
                let d = dx.hypot(dz).max(0.01);
                return Input { stick: Stick { x:dx/d, z:dz/d }, yaw:dx.atan2(dz), ..Default::default() };
            }
            let queued = self.portal_queue.as_ref().is_some_and(|queue| queue.seat == seat);
            let locked = p.gank_target.filter(|_| p.gank_until > self.time)
                .and_then(|target| self.players.iter().enumerate()
                    .find(|(other_index,other)| other.seat == target
                        && other.team != p.team
                        && self.gank_score(index, *other_index).is_some_and(|score| score >= 0.45))
                    .map(|(other_index,_)| other_index));
            // A camp it is in the middle of is finished first.
            let clearing = self.camps.iter().any(|camp| camp.target == Some(seat));
            let gank = if queued || clearing { None }
                else { locked.or_else(|| self.best_gank(index)) };
            if let Some(target_index) = gank {
                let enemy = &self.players[target_index];
                let enemy_seat = enemy.seat;
                let target = (enemy.runner.x, enemy.runner.z);
                let waypoint = layout.gank_waypoint(p, target);
                let (dx,dz) = (waypoint.0-p.runner.x, waypoint.1-p.runner.z);
                let dist = dx.hypot(dz).max(0.01);
                let enemy_dist = (target.0-p.runner.x).hypot(target.1-p.runner.z);
                let clear_shot = layout.line_clear(
                    (p.runner.x, p.runner.z), target);
                let gank_hold = if is_melee(p.champ) { p.stats().range * 0.85 } else { 4.2 };
                let input = Input {
                    stick: if self.bot_walks_up(index, enemy_dist, gank_hold) { Stick { x:dx/dist, z:dz/dist } }
                        else { Stick::default() },
                    yaw: (target.0-p.runner.x).atan2(target.1-p.runner.z),
                    arena_target: Some(ArenaTarget::Champion { seat: enemy_seat }),
                    pitch: 0.0,
                    fire: clear_shot && enemy_dist < aimed_range(p.champ, 0) - 0.3
                        && p.cooldown[0] <= 0.0
                        && !self.bot_runewisp_waits_for_mark(index, target_index),
                    jump: clear_shot && enemy_dist < aimed_range(p.champ, 1) - 0.3
                        && p.cooldown[1] <= 0.0,
                    crouch: enemy_dist > 5.0 && enemy_dist < 9.0 && p.cooldown[2] <= 0.0,
                    press: (clear_shot
                        && enemy_dist < aimed_range(p.champ, 3) - 0.3
                        && p.cooldown[3] <= 0.0)
                        .then_some(crate::bout::Press::Both),
                    reach: 0.0,
                };
                let lock_until = if p.gank_target == Some(enemy_seat)
                    && p.gank_until > self.time { p.gank_until } else { self.time + BOT_GANK_LOCK };
                self.players[index].gank_target = Some(enemy_seat);
                self.players[index].gank_until = lock_until;
                return input;
            }
        }
        let answering = portal_free && self.bot_can_answer_portal(index);
        if portal_priority || answering || party_trial_ready {
            let layout = self.layout();
            let pad = layout.portals[p.team as usize];
            let from = (p.runner.x, p.runner.z);
            let path = if layout.line_clear(from, pad) { layout.bot_path(p, pad) }
                else { layout.path_waypoint(from, pad) };
            let dx = path.0 - p.runner.x;
            let dz = path.1 - p.runner.z;
            let dist = dx.hypot(dz).max(0.01);
            // A nearby waypoint is not the portal; keep moving until the pad
            // itself is in interaction range.
            let pad_distance = (pad.0 - p.runner.x).hypot(pad.1 - p.runner.z);
            let queued = self.portal_queue.as_ref().is_some_and(|q| q.seat == seat);
            if party_trial_ready || portal_priority && self.portal_queue.is_none() || queued || answering {
                return Input {
                    stick: if pad_distance > 1.8 { Stick { x: dx / dist, z: dz / dist } } else { Stick::default() },
                    yaw: dx.atan2(dz),
                    pitch: if pad_distance < 2.5 && (!queued || party_trial_ready) { 1.4 } else { 0.0 },
                    ..Default::default()
                };
            }
        }
        if let Some(input) = self.bot_siege(index) { return input; }
        if let Some(input) = self.bot_camps(index) { return input; }
        let engage = self.bot_engage(index);
        let p = &self.players[index];
        if self.kind == 1 {
            let trade = self.bot_trade(index);
            let set_on = self.bot_set_on(index);
            let own_crown_open = self.crown_open(1 - p.team as usize);
            let home = layout.crowns[p.team as usize];
            let enemy_crown = layout.crowns[1 - p.team as usize];
            let racing_enemy_crown = self.crown_open(p.team as usize)
                && (enemy_crown.0 - p.runner.x).hypot(enemy_crown.1 - p.runner.z) < 16.0;
            let near_allies = self.players.iter().filter(|ally| ally.team == p.team
                && ally.in_play() && distance(p, ally) < 11.5).count();
            let foe_scan = if self.short { 10.5 } else { 14.5 };
            let near_enemies = self.players.iter().enumerate().filter(|(other_index, other)|
                other.team != p.team && other.in_play() && !self.hidden_from(index, *other_index)
                    && distance(p, other) < foe_scan).count();
            let near_my_pets = self.minions.iter().filter(|m| m.team == p.team && m.hp > 0.0
                && (m.x - p.runner.x).hypot(m.z - p.runner.z) < 8.5).count();
            let near_foe_pets = self.minions.iter().filter(|m| m.team != p.team && m.hp > 0.0
                && (m.x - p.runner.x).hypot(m.z - p.runner.z) < 8.5).count();
            let my_hp_share = p.hp / p.stats().health;
            let safe_scrap = self.short
                || (near_enemies <= near_allies && near_foe_pets <= near_my_pets + 2);
            let tier = bot_tier(p.skill);
            let gank_exposed = tier != BotTier::Easy && self.bot_gank_exposed(index);
            let detect_reach = if self.crown_open(p.team as usize)
                && (self.map != MapKind::Summit || racing_enemy_crown) {
                if self.crown_hp[1 - p.team as usize] < self.crown_max_hp() * 0.25 {
                    0.0
                } else {
                    4.5
                }
            } else if gank_exposed {
                p.stats().range.max(7.2)
            } else {
                p.stats().range.max(10.5)
            };
            let close_brawl_reach = if gank_exposed {
                p.stats().range.min(6.0)
            } else {
                p.stats().range.max(6.5)
            };
            let threat = self.players.iter().enumerate()
                .filter(|(other_index, other)| *other_index != index
                    && other.team != p.team && other.selected && other.respawn <= 0.0
                    && !other.busy && !self.hidden_from(index, *other_index)
                    && distance(p, other) < detect_reach)
                .filter(|(other_index, other)| {
                    let foe_share = other.hp / other.stats().health;
                    let numbers_ok = self.short || near_enemies <= near_allies;
                    let low_cut = if gank_exposed {
                        0.26
                    } else if tier == BotTier::Sharp {
                        0.42
                    } else {
                        0.34
                    };
                    // Never dive into a 2v1 gank for a 40% HP target; only take an outnumbered
                    // finish when the target is a 1-hit kill right inside attack reach.
                    let low_finish = (foe_share < low_cut && numbers_ok)
                        || (self.short && foe_share < low_cut && near_enemies <= near_allies + 1)
                        || (!self.short && foe_share < 0.16 && my_hp_share >= 0.45
                            && distance(p, other) <= p.stats().range + 0.5);
                    let early_ok = self.short || self.time >= DRAFT + 30.0;
                    let ally_helping = tier != BotTier::Easy
                        && numbers_ok
                        && my_hp_share >= 0.38
                        && self.players.iter().any(|ally| ally.team == p.team && ally.seat != p.seat
                            && ally.in_play() && distance(ally, other) < 11.5
                            && (ally.mind.focus == Some(other.seat) || self.time - ally.hurt_at < 2.0));
                    (p.last_hit == Some(*other_index) && p.effects.has(EffectKind::Reveal) && safe_scrap)
                        || low_finish
                        || ally_helping
                        || (trade == Some(*other_index) && numbers_ok && !gank_exposed)
                        || (set_on == Some(*other_index) && numbers_ok)
                        || (engage == Some(*other_index) && numbers_ok)
                        || (!racing_enemy_crown && early_ok
                            && numbers_ok
                            && (safe_scrap || (!gank_exposed && my_hp_share >= foe_share + 0.12))
                            && distance(p, other) < close_brawl_reach
                            && my_hp_share >= if self.short { 0.42 } else if gank_exposed { 0.58 } else { 0.48 }
                            && (self.short || my_hp_share >= foe_share + if gank_exposed { 0.10 } else { -0.05 })
                            && !(self.crown_open(p.team as usize)
                                && self.crown_hp[1 - p.team as usize] < self.crown_max_hp() * 0.15))
                })
                .filter(|(_, other)| {
                    let other_at = (other.runner.x, other.runner.z);
                    if self.target_behind_enemy_tower(index, other_at) {
                        return false;
                    }
                    let foe_share = other.hp / other.stats().health;
                    let dive_finish = tier != BotTier::Easy && foe_share < 0.18 && my_hp_share >= 0.55;
                    dive_finish || !self.towers.iter().any(|tower| tower.team == other.team
                        && tower.hp > 0.0
                        && (tower.x-other.runner.x).hypot(tower.z-other.runner.z)
                            < if self.short { 8.0 } else { TOWER_RANGE + 0.3 })
                })
                .min_by(|a, b| (engage != Some(a.0)).cmp(&(engage != Some(b.0)))
                    .then((set_on != Some(a.0)).cmp(&(set_on != Some(b.0))))
                    .then(distance(p, a.1).total_cmp(&distance(p, b.1))));
            // Enemy champions at the bot's own last tower or Crown are fought
            // before anything else: a defender does not stand by.
            let base_alarm = if self.map == MapKind::Summit { 28.0 } else { BOT_BASE_ALARM };
            let crown_intruder = if own_crown_open && !racing_enemy_crown
                && (self.short || (p.runner.x - home.0).hypot(p.runner.z - home.1) < BOT_BASE_RECALL + 6.0) {
                self.players.iter().enumerate()
                    .filter(|(other_index, other)| other.team != p.team && other.in_play()
                        && !self.hidden_from(index, *other_index)
                        && (other.runner.x - home.0).hypot(other.runner.z - home.1)
                            < base_alarm)
                    .min_by(|a, b| distance(p, a.1).total_cmp(&distance(p, b.1)))
            } else { None };
            let base_exposed = own_crown_open
                || self.towers.iter().enumerate().any(|(tower, t)| t.team == p.team
                    && t.tier >= 1 && t.hp > 0.0 && t.lane.is_none() && self.tower_open(tower));
            // Rush ends in a race for the Crowns, which a wall of defenders stalls.
            let base_intruder = if base_exposed && !self.short && p.hp >= p.stats().health * 0.25
                && (p.runner.x - home.0).hypot(p.runner.z - home.1) < BOT_BASE_RECALL + 6.0 {
                self.players.iter().enumerate()
                    .filter(|(other_index, other)| other.team != p.team && other.in_play()
                        && !self.hidden_from(index, *other_index)
                        && (other.runner.x - home.0).hypot(other.runner.z - home.1)
                            < base_alarm)
                    .min_by(|a, b| distance(p, a.1).total_cmp(&distance(p, b.1)))
            } else { None };
            let tower_intruder = if !racing_enemy_crown && p.hp >= p.stats().health * 0.35 {
                self.players.iter().enumerate()
                    .filter(|(other_index, other)| other.team != p.team && other.in_play()
                        && !self.hidden_from(index, *other_index)
                        && distance(p, other) < 11.0
                        && !self.towers.iter().any(|tower| tower.team == other.team
                            && tower.hp > 0.0
                            && (tower.x - other.runner.x).hypot(tower.z - other.runner.z) < 8.0)
                        && self.towers.iter().enumerate().any(|(ti, tower)| tower.team == p.team
                            && tower.hp > 0.0 && self.tower_open(ti)
                            && (tower.x - other.runner.x).hypot(tower.z - other.runner.z)
                                < TOWER_RANGE + 1.5
                            && (tower.x - p.runner.x).hypot(tower.z - p.runner.z) < 14.0))
                    .min_by(|a, b| distance(p, a.1).total_cmp(&distance(p, b.1)))
            } else { None };
            if let Some((enemy_index, enemy)) = crown_intruder.or(threat).or(base_intruder).or(tower_intruder) {
                let dx = enemy.runner.x - p.runner.x;
                let dz = enemy.runner.z - p.runner.z;
                let dist = dx.hypot(dz).max(0.01);
                let range = p.stats().range;
                let tier = bot_tier(p.skill);
                let foe_share = enemy.hp / enemy.stats().health.max(1.0);
                // Orb-walking trades instead of farming, which starves a one-lane Duel.
                let orb = !self.short && tier != BotTier::Easy && p.auto_cd > 0.18
                    && p.auto_windup <= 0.0 && p.kit.roost <= 0.0;
                let hold = if foe_share < 0.42 {
                    range * 0.66
                } else {
                    range * (0.78 + p.mind.spacing)
                };
                // Any ranged champion keeps firing while backing out of a melee or shorter-range threat.
                let shorter_foe = is_melee(enemy.champ) || enemy.stats().range + 1.5 < range;
                let carry_step = !is_melee(p.champ)
                    && p.kit.roost <= 0.0
                    && shorter_foe
                    && (dist < range * 0.56
                        // A Steady/Sharp ranged bot keeps a closing foe at reach between autos.
                        || orb && dist < range * if tier == BotTier::Sharp {
                            (0.84 + p.mind.spacing).min(0.90)
                        } else { 0.80 });
                let goal = (enemy.runner.x, enemy.runner.z);
                let from = (p.runner.x, p.runner.z);
                let stick = if !layout.line_clear(from, goal) {
                    let path = layout.bot_path(p, goal);
                    let (px, pz) = (path.0 - p.runner.x, path.1 - p.runner.z);
                    let pdist = px.hypot(pz).max(0.01);
                    Stick { x: px / pdist, z: pz / pdist }
                } else if crown_intruder.is_some() && dist > range {
                    Stick { x: dx / dist, z: dz / dist }
                } else if carry_step {
                    let (mut bx, mut bz) = (-dx / dist, -dz / dist);
                    // Wall-aware kiting: slide tangentially instead of backing into a wall.
                    if layout.in_wall(from.0 + bx * 1.4, from.1 + bz * 1.4, 0.5) {
                        let side = if p.team == 0 { 1.0 } else { -1.0 };
                        let (t1x, t1z) = (-dz / dist * side, dx / dist * side);
                        let (t2x, t2z) = (-t1x, -t1z);
                        if !layout.in_wall(from.0 + t1x * 1.4, from.1 + t1z * 1.4, 0.5) {
                            bx = t1x; bz = t1z;
                        } else if !layout.in_wall(from.0 + t2x * 1.4, from.1 + t2z * 1.4, 0.5) {
                            bx = t2x; bz = t2z;
                        }
                    }
                    Stick { x: bx, z: bz }
                } else if self.bot_walks_up(index, dist, hold) {
                    Stick { x: dx / dist, z: dz / dist }
                } else if orb && dist <= range * 0.9 {
                    if is_melee(p.champ) && dist > range * 0.72 {
                        Stick { x: dx / dist, z: dz / dist }
                    } else {
                        let mut side = if p.team == 0 { 1.0 } else { -1.0 };
                        let (mut sx, mut sz) = (-dz / dist * side * 0.65, dx / dist * side * 0.65);
                        if layout.in_wall(from.0 + sx * 1.4, from.1 + sz * 1.4, 0.5) {
                            side = -side;
                            sx = -dz / dist * side * 0.65;
                            sz = dx / dist * side * 0.65;
                        }
                        Stick { x: sx, z: sz }
                    }
                } else {
                    Stick::default()
                };
                return Input {
                    stick,
                    yaw: dx.atan2(dz),
                    arena_target: Some(ArenaTarget::Champion { seat: enemy.seat }),
                    fire: dist < aimed_range(p.champ, 0).max(range) && p.cooldown[0] <= 0.0
                        && !self.bot_runewisp_waits_for_mark(index, enemy_index),
                    jump: dist < aimed_range(p.champ, 1).max(6.0) && p.cooldown[1] <= 0.0,
                    crouch: !matches!(p.champ, 4 | 8)
                        && dist < aimed_range(p.champ, 2).max(6.0) && p.cooldown[2] <= 0.0,
                    press: (dist < aimed_range(p.champ, 3).max(6.0) && p.cooldown[3] <= 0.0)
                        .then_some(crate::bout::Press::Both),
                    ..Default::default()
                };
            }
            if self.crown_open(p.team as usize) {
                let layout = self.layout();
                let site = layout.crowns[1 - p.team as usize];
                let crown_dist = (site.0-p.runner.x).hypot(site.1-p.runner.z);
                // On 256m Summit, don't blindly zombie-march 220m past enemy waves into Crown backdoor
                // protection while abandoning our own base; push up with minions or finish when close/supported!
                let summit_push_crown = if self.map == MapKind::Summit {
                    let low_crown = self.crown_hp[1 - p.team as usize] < self.crown_max_hp() * 0.30;
                    let ally_wave_at_crown = self.minions.iter().any(|m| {
                        m.team == p.team && m.hp > 0.0
                            && (m.x - site.0).hypot(m.z - site.1) < 22.0
                    });
                    !self.base_threatened(p.team)
                        && ((crown_dist < 44.0 && (ally_wave_at_crown || low_crown))
                            || (crown_dist < 95.0 && ally_wave_at_crown))
                } else {
                    true
                };
                if summit_push_crown {
                    let path = layout.bot_path(p, site);
                    let dx = path.0 - p.runner.x;
                    let dz = path.1 - p.runner.z;
                    let dist = dx.hypot(dz).max(0.01);
                    let range = p.stats().range;
                    return Input {
                        stick: if crown_dist > range * 0.75 || path != site {
                            Stick { x: dx / dist, z: dz / dist }
                        } else { Stick::default() },
                        yaw: (site.0-p.runner.x).atan2(site.1-p.runner.z),
                        arena_target: Some(ArenaTarget::Crown),
                        fire: crown_dist < 8.0 && p.cooldown[0] <= 0.0,
                        crouch: !matches!(p.champ, 4 | 8) && crown_dist > 5.0 && p.cooldown[2] <= 0.0,
                        press: (crown_dist < 6.5 && p.cooldown[3] <= 0.0)
                            .then_some(crate::bout::Press::Both),
                        ..Default::default()
                    };
                }
            }
            let range = p.stats().range;
            let no_close_enemy = !self.players.iter().enumerate().any(|(other, enemy)|
                enemy.team != p.team && enemy.in_play()
                && !self.hidden_from(index, other) && distance(p, enemy) < 6.5);
            let in_reach = self.minions.iter()
                // Only the Roamer starts a camp; anyone hits back at one
                // that has turned on it.
                .filter(|m| m.team != p.team && m.hp > 0.0 && m.camp.is_none_or(|(camp, _)|
                    self.camps[usize::from(camp)].target == Some(p.seat)))
                .filter(|m| {
                    // A bot walks up to pets its own wave is fighting, or a
                    // safe solo lane wave when no enemy champion or tower threatens it.
                    let dx = m.x - p.runner.x;
                    let dz = m.z - p.runner.z;
                    let max_r = range.max(BOT_FARM_REACH);
                    let d2 = dx * dx + dz * dz;
                    if d2 >= max_r * max_r {
                        return false;
                    }
                    let gap = d2.sqrt();
                    // A pet behind a wall is not in reach however near it is.
                    if !layout.line_clear((p.runner.x, p.runner.z), (m.x, m.z)) {
                        return false;
                    }
                    let tower_r_sq = (TOWER_RANGE + 0.4) * (TOWER_RANGE + 0.4);
                    let in_blocked_tower = self.towers.iter().enumerate().any(|(ti, tower)| {
                        if tower.team == p.team || tower.hp <= 0.0 {
                            return false;
                        }
                        let tdx = tower.x - m.x;
                        let tdz = tower.z - m.z;
                        (tdx * tdx + tdz * tdz < tower_r_sq
                            || self.point_behind_tower(p.team, tower, (m.x, m.z), (p.runner.x, p.runner.z)))
                            && !self.bot_may_enter(index, ti)
                    });
                    if in_blocked_tower && gap >= range {
                        return false;
                    }
                    let safe_solo = m.camp.is_none() && no_close_enemy && !in_blocked_tower;
                    gap < range || gap < BOT_FARM_REACH && (safe_solo
                        || self.minions.iter().any(|ally| {
                            if ally.team != p.team || ally.hp <= 0.0 {
                                return false;
                            }
                            let adx = ally.x - m.x;
                            let adz = ally.z - m.z;
                            adx * adx + adz * adz < 6.8 * 6.8
                        }))
                })
                .collect::<Vec<_>>();
            if let Some((tower_index, tower)) = self.towers.iter().enumerate().find(|(i, tower)|
                tower.team != p.team && tower.tier == 2 && tower.hp > 0.0 && self.tower_open(*i)
                    && (self.map != MapKind::Summit
                        || (tower.x - p.runner.x).hypot(tower.z - p.runner.z) < 62.0)
                    && (self.bot_may_enter(index, *i)
                        || in_reach.is_empty() && self.minions.iter().any(|m| m.team == p.team
                            && m.hp > 0.0 && (m.x - tower.x).hypot(m.z - tower.z) < 16.0))) {
                let site = (tower.x, tower.z);
                let path = self.layout().bot_path(p, site);
                let (dx, dz) = (path.0-p.runner.x, path.1-p.runner.z);
                let dist = dx.hypot(dz).max(0.01);
                let tower_dist = (site.0-p.runner.x).hypot(site.1-p.runner.z);
                return Input {
                    stick: if tower_dist > range * 0.78 || path != site {
                        Stick { x: dx / dist, z: dz / dist }
                    } else { Stick::default() },
                    yaw: (site.0-p.runner.x).atan2(site.1-p.runner.z),
                    arena_target: Some(ArenaTarget::Tower { index: tower_index as u8 }),
                    fire: tower_dist < range && p.cooldown[0] <= 0.0,
                    ..Default::default()
                };
            }
            // A minion wave at a tower is the window to siege it. Farming a
            // nearby enemy minion forever otherwise stalls the lane push.
            let rush = self.bot_rush_push(p.team).is_some();
            let late_push = self.time >= DRAFT + self.pack_from() || rush;
            let wave_reach = if late_push { TOWER_RANGE + 1.5 } else { TOWER_RANGE + 0.6 };
            let approach_reach = if late_push { 22.0 } else { 18.0 };
            let hp_ratio = p.hp / p.stats().health;
            if let Some((tower_index, tower)) = self.towers.iter().enumerate()
                .filter(|(i,tower)| tower.team != p.team && tower.hp > 0.0 && self.tower_open(*i))
                .filter(|(i,tower)| {
                    let can_finish = late_push
                        && tower.hp <= self.structure_hit(index, tower.max_hp) * BACKDOOR_SHARE;
                    let fit = hp_ratio >= 0.35 || self.racing()
                        || tower.hp <= tower.max_hp * 0.06 || can_finish;
                    fit && (can_finish || rush && self.tower_takes_hits_in_full(*i)
                        || self.minions.iter().any(|m| m.team == p.team && m.hp > 0.0 && {
                            let md = (m.x-tower.x).hypot(m.z-tower.z);
                            md < TOWER_RANGE - 0.4
                                || (md < wave_reach && m.aggro.is_none() && m.chase.is_none())
                        }))
                })
                .filter(|(_,tower)| (tower.x-p.runner.x).hypot(tower.z-p.runner.z) < approach_reach)
                // Kept out of the tower's range by the guard, a bot farms the
                // pets in its reach rather than stand at the edge.
                .filter(|(i, _)| in_reach.is_empty() || !self.bot_does(BOT_FARMS_AT_TOWER)
                    || self.bot_may_enter(index, *i))
                .min_by(|(_,a),(_,b)| (a.x-p.runner.x).hypot(a.z-p.runner.z)
                    .total_cmp(&(b.x-p.runner.x).hypot(b.z-p.runner.z))) {
                let site = (tower.x,tower.z);
                let path = tower.lane.map_or_else(|| layout.bot_path(p, site),
                    |lane| layout.bot_lane_path(p, lane, site));
                let (dx,dz) = (path.0-p.runner.x,path.1-p.runner.z);
                let dist = dx.hypot(dz).max(0.01);
                let tower_dist = (site.0-p.runner.x).hypot(site.1-p.runner.z);
                return Input {
                    stick: if tower_dist > range * 0.78 || path != site {
                        Stick { x: dx/dist, z: dz/dist }
                    } else { Stick::default() },
                    yaw: (site.0-p.runner.x).atan2(site.1-p.runner.z),
                    arena_target: Some(ArenaTarget::Tower { index: tower_index as u8 }),
                    fire: tower_dist < range && p.cooldown[0] <= 0.0,
                    ..Default::default()
                };
            }
            // With an enemy champion down a bot presses: it clears the
            // wave rather than wait on a last hit.
            let standing = |team: u8| self.players.iter()
                .filter(|other| other.team == team && other.in_play()).count();
            let pressing = standing(p.team) > standing(1 - p.team) || rush;
            let choice = if bot_tier(p.skill) == BotTier::Easy {
                in_reach.iter()
                    .min_by(|a, b| {
                        // Secure a last hit before starting a fresh minion.
                        a.hp.total_cmp(&b.hp).then_with(||
                            (a.x - p.runner.x).hypot(a.z - p.runner.z)
                                .total_cmp(&(b.x - p.runner.x).hypot(b.z - p.runner.z)))
                    })
                    .map(|minion| (*minion, BotPick::Free))
            } else {
                self.bot_last_hit(index, &in_reach, pressing)
            };
            if let Some((minion, pick)) = choice {
                let own_pets = self.minions.iter().filter(|m| m.team == p.team && m.hp > 0.0
                    && (m.x - p.runner.x).hypot(m.z - p.runner.z) < BOT_FARM_REACH + 2.0).count();
                let at_home = self.towers.iter().any(|tower| tower.team == p.team
                    && tower.hp > 0.0 && in_reach.iter().any(|m|
                        (m.x - tower.x).hypot(m.z - tower.z) < TOWER_RANGE + 1.0));
                let enemy_in_lane = self.players.iter().enumerate().any(|(other, foe)|
                    foe.team != p.team && foe.in_play()
                    && !self.hidden_from(index, other)
                    && distance(p, foe) < 13.5);
                // Hold the wave (last-hit only instead of mindlessly shoving) during early laning
                // when an enemy champion is contesting; after 6 minutes shove waves to pressure towers!
                let hold_wave = pick == BotPick::Free
                    && !self.short
                    && self.time < DRAFT + 360.0
                    && bot_tier(p.skill) != BotTier::Easy
                    && !pressing && !late_push && !at_home
                    && enemy_in_lane
                    && in_reach.len() <= own_pets + 1
                    && minion.camp.is_none();
                let waiting = pick == BotPick::Stand || hold_wave;
                let dx = minion.x - p.runner.x;
                let dz = minion.z - p.runner.z;
                let dist = dx.hypot(dz).max(0.01);
                let stats = p.stats();
                // A step or a cast during the wind-up would cancel the swing.
                let swinging = p.auto_windup > 0.0;
                // A wave that outnumbers the bot's own, or has reached its
                // tower, has to go whoever gets the gold.
                let clearing = pressing || at_home || in_reach.len() >= own_pets + 2;
                // An ability is aimed at the weakest pet, which it finishes.
                let weakest = in_reach.iter().min_by(|a, b| a.hp.total_cmp(&b.hp))
                    .map_or(dx.atan2(dz), |m| (m.x - p.runner.x).atan2(m.z - p.runner.z));
                // A hit timed to finish a pet is walked to without dawdling:
                // unsteered altogether, the walk shook from tick to tick.
                let timed = pick != BotPick::Free;
                let walks = if hold_wave { false }
                    else if waiting { dist > range * 0.85 }
                    else if timed { dist > range * 0.8 }
                    else { self.bot_walks_up(index, dist, range * 0.8) };
                let target_id = if hold_wave {
                    BOT_NO_PET
                } else if waiting {
                    in_reach.iter()
                        .filter(|m| {
                            let hit = stats.attack
                                + if m.camp.is_none() { PET_LAST_HIT_BONUS } else { 0.0 };
                            m.id != minion.id
                                && (m.x - p.runner.x).hypot(m.z - p.runner.z) <= range
                                && m.hp > hit * 2.6
                        })
                        .max_by(|a, b| a.hp.total_cmp(&b.hp))
                        .map_or(BOT_NO_PET, |m| m.id)
                } else {
                    minion.id
                };
                let hold_stick = if hold_wave {
                    if dist < range * 0.88 {
                        Stick { x: -dx / dist * 0.7, z: -dz / dist * 0.7 }
                    } else if dist > range * 1.15 {
                        Stick { x: dx / dist * 0.6, z: dz / dist * 0.6 }
                    } else {
                        let mirror = if p.team == 0 { 1.0 } else { -1.0 };
                        let mut weave = if (self.time * 1.8 + p.slot as f32 * 1.7).sin() >= 0.0 {
                            0.65 * mirror
                        } else {
                            -0.65 * mirror
                        };
                        let (mut wx, mut wz) = (-dz / dist * weave, dx / dist * weave);
                        if layout.in_wall(p.runner.x + wx * 1.4, p.runner.z + wz * 1.4, 0.45) {
                            weave = -weave;
                            wx = -dz / dist * weave;
                            wz = dx / dist * weave;
                        }
                        Stick { x: wx, z: wz }
                    }
                } else {
                    Stick::default()
                };
                let input = Input {
                    stick: if hold_wave && !swinging {
                        hold_stick
                    } else if walks && !swinging {
                        Stick { x: dx / dist, z: dz / dist }
                    } else {
                        Stick::default()
                    },
                    yaw: if pick == BotPick::Finish { dx.atan2(dz) } else { weakest },
                    arena_target: Some(ArenaTarget::Minion { id: target_id }),
                    // Mana spent on pets is mana missing from the next fight, but bots still
                    // clear waves cleanly instead of falling behind in CS and gold.
                    fire: pick != BotPick::Finish && !swinging && p.cooldown[0] <= 0.0
                        && (clearing || bot_tier(p.skill) == BotTier::Easy
                            || in_reach.iter().any(|m| m.hp <= BOT_ABILITY_FINISHES))
                        && p.mana >= stats.mana
                        * if bot_tier(p.skill) == BotTier::Sharp { BOT_SHARP_MANA_RESERVE - 0.05 }
                            else { 0.52 },
                    ..Default::default()
                };
                if timed { self.players[index].mind.urgent_until = self.time + 0.05; }
                return input;
            }
            let team_slot = self.players[..index].iter()
                .filter(|ally| ally.team == p.team).count();
            let preferred_lane = if self.short {
                SHORT_LANE
            } else if let Some(lane) = p.position.and_then(position_lane) {
                lane
            } else if p.position == Some(3) && layout.lane_count >= 3 {
                2
            } else if self.players.len() >= 4 && p.position.is_none() && team_slot == 0 {
                0
            } else if self.players.len() >= 6 && p.position.is_none() && team_slot == 2 && layout.lane_count >= 3 {
                2
            } else { 1 };
            let enemy = 1 - p.team;
            if let Some((tower_index, tower)) = self.towers.iter().enumerate()
                .filter(|(i, t)| t.team == enemy && t.hp > 0.0 && self.tower_open(*i))
                .min_by_key(|(_, t)| (if t.lane == Some(preferred_lane) { 0 } else { 1 }, t.tier)) {
                let path = tower.lane.map_or_else(|| layout.bot_path(p, (tower.x,tower.z)),
                    |lane| layout.bot_lane_path(p, lane, (tower.x,tower.z)));
                let (dx, dz) = (path.0 - p.runner.x, path.1 - p.runner.z);
                let dist = dx.hypot(dz).max(0.01);
                let range = p.stats().range;
                let tower_dist = (tower.x-p.runner.x).hypot(tower.z-p.runner.z);
                let wave_cover = hp_ratio >= 0.35
                    && self.minions.iter().any(|m| m.team == p.team && m.hp > 0.0
                        && (m.x-tower.x).hypot(m.z-tower.z) < TOWER_RANGE - 0.4);
                // With no pets at the tower a bot waits with its wave, or
                // at its own tower when the lane is empty, and farms what
                // comes rather than standing outside the enemy tower.
                if let (false, Some(lane)) = (wave_cover, tower.lane) {
                    let (front_minion, post) = if layout.kind.is_yule_valley() {
                        let dir = if p.team == 0 { 1.0_f32 } else { -1.0_f32 };
                        let front_minion = self.minions.iter()
                            .filter(|m| m.team == p.team && m.hp > 0.0 && m.lane == lane)
                            .max_by(|a, b| {
                                (layout.lane_progress(lane, (a.x, a.z)) * dir)
                                    .total_cmp(&(layout.lane_progress(lane, (b.x, b.z)) * dir))
                            });
                        let post = self.towers.iter()
                            .filter(|t| t.team == p.team && t.hp > 0.0 && t.lane == Some(lane))
                            .max_by(|a, b| {
                                (layout.lane_progress(lane, (a.x, a.z)) * dir)
                                    .total_cmp(&(layout.lane_progress(lane, (b.x, b.z)) * dir))
                            })
                            .map_or_else(
                                || layout.lane_point(lane, if p.team == 0 { 0.10 } else { 0.90 }),
                                |t| {
                                    let next_t = (layout.lane_progress(lane, (t.x, t.z))
                                        + dir * 0.025).clamp(0.0, 1.0);
                                    layout.lane_point(lane, next_t)
                                },
                            );
                        (front_minion, post)
                    } else {
                        let forward = if p.team == 0 { 1.0 } else { -1.0 };
                        let front_minion = self.minions.iter()
                            .filter(|m| m.team == p.team && m.hp > 0.0 && m.lane == lane)
                            .max_by(|a, b| (a.x * forward).total_cmp(&(b.x * forward)));
                        let post = self.towers.iter()
                            .filter(|t| t.team == p.team && t.hp > 0.0 && t.lane == Some(lane))
                            .max_by(|a, b| (a.x * forward).total_cmp(&(b.x * forward)))
                            .map_or((-forward * 31.0, layout.lane_z(lane, -forward * 31.0)),
                                |t| (t.x + forward * 3.0, layout.lane_z(lane, t.x + forward * 3.0)));
                        (front_minion, post)
                    };
                    let front = front_minion
                        .filter(|m| hp_ratio >= 0.35
                            || (m.x - tower.x).hypot(m.z - tower.z) >= TOWER_RANGE + 1.5)
                        .map(|m| {
                        let stalled_foe = (tower_dist >= TOWER_RANGE + 1.5).then(|| {
                            self.minions.iter()
                                .filter(|em| em.team != p.team && em.hp > 0.0 && em.lane == lane
                                    && (em.x - m.x).hypot(em.z - m.z) < 6.8)
                                .min_by(|a, b| (a.x - m.x).hypot(a.z - m.z)
                                    .total_cmp(&(b.x - m.x).hypot(b.z - m.z)))
                                .map(|em| (em.x, em.z))
                        }).flatten();
                        if let Some(foe_at) = stalled_foe {
                            foe_at
                        } else if layout.kind.is_yule_valley() {
                            let dir = if p.team == 0 { 1.0_f32 } else { -1.0_f32 };
                            let cushion = if tier != BotTier::Easy && self.bot_gank_exposed(index) {
                                0.042
                            } else {
                                0.014
                            };
                            let t = (layout.lane_progress(lane, (m.x, m.z)) - dir * cushion)
                                .clamp(0.0, 1.0);
                            layout.lane_point(lane, t)
                        } else {
                            let forward = if p.team == 0 { 1.0 } else { -1.0 };
                            (m.x - forward * 1.5, m.z)
                        }
                    });
                    let site = front.map(|s| {
                        let d = (s.0 - tower.x).hypot(s.1 - tower.z);
                        let safe = TOWER_RANGE + 0.35;
                        if self.bot_behind_tower(p.team, tower, s) || d < 0.5 {
                            self.safe_tower_standoff(p.team, tower)
                        } else if d < safe {
                            (tower.x + (s.0 - tower.x) / d * safe,
                             tower.z + (s.1 - tower.z) / d * safe)
                        } else {
                            s
                        }
                    }).unwrap_or(post);
                    let path = layout.bot_lane_path(p, lane, site);
                    let (dx, dz) = (path.0 - p.runner.x, path.1 - p.runner.z);
                    let path_dist = dx.hypot(dz).max(0.01);
                    let gap = (site.0 - p.runner.x).hypot(site.1 - p.runner.z);
                    let stick = if front.is_some() {
                        if path != site {
                            Stick { x: dx / path_dist, z: dz / path_dist }
                        } else if gap > 0.6 {
                            let scale = (gap / 2.2).clamp(0.45, 1.0);
                            Stick { x: dx / path_dist * scale, z: dz / path_dist * scale }
                        } else {
                            Stick::default()
                        }
                    } else if self.bot_walks_up(index, gap, 1.6) {
                        Stick { x: dx / path_dist, z: dz / path_dist }
                    } else {
                        Stick::default()
                    };
                    return Input {
                        stick,
                        yaw: dx.atan2(dz),
                        arena_target: None,
                        ..Default::default()
                    };
                }
                if !wave_cover && !self.bot_may_enter(index, tower_index) && tower_dist < TOWER_RANGE + 2.3 {
                    if tower_dist < TOWER_RANGE + 0.8 {
                        let standoff = self.safe_tower_standoff(p.team, tower);
                        let (sx, sz) = (standoff.0 - p.runner.x, standoff.1 - p.runner.z);
                        let slen = sx.hypot(sz);
                        let (away_x, away_z) = if self.bot_behind_tower(p.team, tower, (p.runner.x, p.runner.z))
                            || tower_dist < 0.01
                        {
                            if slen > 0.01 { (sx / slen, sz / slen) }
                            else { (if p.team == 0 { -1.0 } else { 1.0 }, 0.0) }
                        } else {
                            ((p.runner.x - tower.x) / tower_dist, (p.runner.z - tower.z) / tower_dist)
                        };
                        return Input {
                            stick: Stick { x: away_x, z: away_z },
                            yaw: (tower.x - p.runner.x).atan2(tower.z - p.runner.z),
                            arena_target: Some(ArenaTarget::Tower { index: tower_index as u8 }),
                            fire: tower_dist >= TOWER_RANGE && tower_dist < range && p.cooldown[0] <= 0.0,
                            ..Default::default()
                        };
                    }
                    return Input {
                        stick: Stick::default(),
                        yaw: (tower.x - p.runner.x).atan2(tower.z - p.runner.z),
                        arena_target: Some(ArenaTarget::Tower { index: tower_index as u8 }),
                        fire: tower_dist < range && p.cooldown[0] <= 0.0,
                        ..Default::default()
                    };
                }
                return Input {
                    stick: if tower_dist > range * 0.78 || path != (tower.x, tower.z) {
                        Stick { x: dx / dist, z: dz / dist }
                    } else { Stick::default() },
                    yaw: (tower.x-p.runner.x).atan2(tower.z-p.runner.z),
                    arena_target: Some(ArenaTarget::Tower { index: tower_index as u8 }),
                    fire: tower_dist < range && p.cooldown[0] <= 0.0,
                    ..Default::default()
                };
            }
        }
        let target = self
            .players
            .iter()
            .enumerate()
            .filter(|(i, o)| {
                *i != index
                    && o.respawn <= 0.0
                    && o.stocks > 0
                    && (self.kind == 0 || !self.hidden_from(index, *i))
                    && (self.kind == 0 || o.team != p.team)
            })
            .min_by(|a, b| distance(p, a.1).total_cmp(&distance(p, b.1)))
            .map(|(_, o)| o);
        let Some(target) = target else {
            return Input::default();
        };
        let dx = target.runner.x - p.runner.x;
        let dz = target.runner.z - p.runner.z;
        let dist = dx.hypot(dz).max(0.01);
        let yaw = dx.atan2(dz);
        let bot_phase = if self.kind == 1 && self.players.len() >= 4 {
            p.role as u32
        } else {
            u32::from(seat)
        };
        let ready =
            ((self.time * 10.0) as u32 + bot_phase * 17 + (self.seed as u32).wrapping_mul(37)) % 10
                < (3.0 + p.skill * 7.0) as u32;
        let ult_target = if matches!(p.champ, 1 | MIRETOAD) {
            dist < aimed_range(p.champ, 3)
                && (p.champ != 1 || target.hp < target.stats().health * 0.8)
        } else { dist < 6.0 };
        Input {
            stick: if dist > if self.kind == 0 { 1.7 } else { 4.0 } {
                Stick {
                    x: dx / dist,
                    z: dz / dist,
                }
            } else {
                Stick::default()
            },
            yaw,
            fire: ready && dist < if self.kind == 0 { 2.0 } else { 8.0 } && p.cooldown[0] <= 0.0,
            jump: (self.kind == 1 && dist < if p.champ == 7 {
                    aimed_range(7, 1)
                } else { 5.0 } && p.cooldown[1] <= 0.0)
                || (self.kind == 0 && p.runner.x.hypot(p.runner.z) > 7.0 && p.cooldown[2] <= 0.0),
            crouch: (self.kind == 1 && !matches!(p.champ, 4 | 8)
                    && dist > 5.0 && p.cooldown[2] <= 0.0)
                || (self.kind == 0 && dist < 2.5 && self.time % 4.0 < 1.1),
            press: (self.kind == 1 && ult_target && p.cooldown[3] <= 0.0)
                .then_some(crate::bout::Press::Both),
            ..Default::default()
        }
    }
    /// Mana is scarce: with no enemy champion about, a bot below `BOT_MANA_RESERVE`
    /// of its pool keeps its abilities for a fight and farms with basic attacks.
    /// A number from 0 to 1 for a pet where it stands, the same for the pet
    /// that mirrors it on the other team, so both sides misread alike.
    fn pet_quirk(&self, m: &Minion) -> f32 {
        let mut value = self.seed ^ u64::from(m.max_hp.to_bits()).wrapping_mul(0x9E3779B97F4A7C15)
            ^ (((m.x.abs() * 2.0).round() as u64) << 20) ^ ((m.z * 2.0).round() as i64 as u64);
        value = (value ^ value >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
        value = (value ^ value >> 27).wrapping_mul(0x94D049BB133111EB);
        ((value ^ value >> 31) >> 40) as f32 / (1u64 << 24) as f32
    }
    /// A Steady or Sharp bot about to hit a champion picks the weakest one
    /// its attack already reaches, rather than whoever stands in front.
    pub(super) fn bot_focus(&self, seat: u8, mut input: Input) -> Input {
        if self.kind != 1 || self.time < DRAFT { return input; }
        let Some(ArenaTarget::Champion { seat: chosen }) = input.arena_target else { return input };
        let Some(index) = self.players.iter().position(|p| p.seat == seat) else { return input };
        let p = &self.players[index];
        if !p.in_play() || bot_tier(p.skill) == BotTier::Easy || p.auto_windup > 0.0 {
            return input;
        }
        let Some(first) = self.players.iter().find(|enemy| enemy.seat == chosen) else {
            return input;
        };
        let range = self.attack_range(index);
        let tier = bot_tier(p.skill);
        let guarded = |enemy: &Fighter| self.towers.iter().any(|tower| tower.team == enemy.team
            && tower.hp > 0.0
            && (tower.x - enemy.runner.x).hypot(tower.z - enemy.runner.z) < TOWER_RANGE + 0.8);
        // Priority score for Steady and Sharp bots: lower is better. Favors killable targets,
        // CC'd foes, and squishy carries/casters/enchanters over healthy Frontline tanks.
        let priority_hp = |enemy: &Fighter| {
            let ehp = enemy.hp + enemy.effects.shield();
            let class_weight = if tier == BotTier::Sharp {
                match CHAMPION_STATS[enemy.champ % CHAMPIONS.len()].class {
                    Class::Carry | Class::Assassin => 0.72,
                    Class::Caster | Class::Support => 0.78,
                    Class::Control => 0.85,
                    Class::Skirmisher => 0.95,
                    Class::Frontline => 1.15,
                }
            } else {
                match CHAMPION_STATS[enemy.champ % CHAMPIONS.len()].class {
                    Class::Carry | Class::Assassin => 0.82,
                    Class::Caster | Class::Support => 0.86,
                    Class::Control => 0.90,
                    Class::Skirmisher => 0.96,
                    Class::Frontline => 1.10,
                }
            };
            let cc_bonus = if enemy.effects.cannot_move() {
                if tier == BotTier::Sharp { 0.85 } else { 0.90 }
            } else {
                1.0
            };
            // Focus down a snowballed / fed carry or assassin before they wipe the team.
            let threat_bonus = if enemy.streak >= 5 {
                0.55
            } else if enemy.streak >= 3 || enemy.level >= p.level + 2 {
                0.66
            } else {
                1.0
            };
            ehp * class_weight * cc_bonus * threat_bonus
        };
        let first_score = priority_hp(first);
        let weakest = self.players.iter().enumerate()
            .filter(|(other, enemy)| enemy.team != p.team && enemy.in_play()
                && enemy.seat != chosen && !self.hidden_from(index, *other)
                && !enemy.effects.untouchable() && distance(p, enemy) < range
                && (guarded(first) || !guarded(enemy))
                && (enemy.hp < first.hp * BOT_FOCUS_SHARE
                    || priority_hp(enemy) < first_score * BOT_FOCUS_SHARE))
            .min_by(|a, b| priority_hp(a.1).total_cmp(&priority_hp(b.1)));
        if let Some((_, enemy)) = weakest {
            input.arena_target = Some(ArenaTarget::Champion { seat: enemy.seat });
            input.yaw = (enemy.runner.x - p.runner.x).atan2(enemy.runner.z - p.runner.z);
        }
        input
    }
    /// Respond to pings from human teammates (`fall_back`, `help`, `on_my_way`, `look`):
    /// - `fall_back` (kind 3): nearby ally bots disengage back toward safety.
    /// - `help` / `on_my_way` / `look` (kind 0..=2): up to the 2 nearest healthy ally bots
    ///   acknowledge with `on_my_way` and rotate to fight/assist at the pinged location.
    pub(super) fn bot_answer_human_ping(&mut self, index: usize) -> Option<Input> {
        if self.kind != 1 || self.time < DRAFT {
            return None;
        }
        let p = &self.players[index];
        if !p.in_play() {
            return None;
        }
        let team = p.team;
        let hp_ratio = p.hp / p.stats().health.max(1.0);
        let px = p.runner.x;
        let pz = p.runner.z;
        let layout = self.layout();
        let pings = self.active_human_pings(team);
        if pings.is_empty() {
            return None;
        }

        // 1. Respect human `fall_back` (kind 3) pings within 22u: pull back toward safety.
        if let Some(&(_, _, fx, fz)) = pings
            .iter()
            .find(|&&(_, kind, x, z)| kind == 3 && (x - px).hypot(z - pz) <= 22.0)
        {
            if !self.crown_under_attack(team) {
                let _ = self.bot_keeps_retreating(index, true);
                let home = layout.huts[team as usize];
                let p = &self.players[index];
                let wp = layout.bot_path(p, home);
                let (dx, dz) = (wp.0 - px, wp.1 - pz);
                let d = dx.hypot(dz).max(0.01);
                return Some(Input {
                    stick: Stick { x: dx / d, z: dz / d },
                    yaw: (fx - px).atan2(fz - pz),
                    ..Default::default()
                });
            }
        }

        // 2. Rally/assist human `help` (2), `on_my_way` (1), or `look` (0) pings.
        if hp_ratio < 0.42 || layout.at_hut(team, px, pz) {
            return None;
        }
        let max_reach = if p.position == Some(3) || p.slot >= 3 {
            65.0
        } else {
            48.0
        };
        let &(sender_seat, _, tx, tz) = pings
            .iter()
            .find(|&&(_, kind, x, z)| matches!(kind, 0 | 1 | 2) && (x - px).hypot(z - pz) <= max_reach)?;

        // Only the 2 nearest healthy ally bots rotate so the whole map isn't abandoned.
        let mut candidates: Vec<(usize, f32)> = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, mate)| {
                mate.team == team
                    && mate.is_bot
                    && mate.in_play()
                    && mate.hp / mate.stats().health.max(1.0) >= 0.42
                    && !layout.at_hut(team, mate.runner.x, mate.runner.z)
                    && (mate.runner.x - tx).hypot(mate.runner.z - tz) <= 65.0
            })
            .map(|(i, mate)| (i, (mate.runner.x - tx).hypot(mate.runner.z - tz)))
            .collect();
        candidates.sort_by(|a, b| a.1.total_cmp(&b.1));
        if !candidates.iter().take(2).any(|(i, _)| *i == index) {
            return None;
        }

        let dist_to_ping = (tx - px).hypot(tz - pz);
        if dist_to_ping > 10.0 {
            self.bot_ping(index, 1, (tx, tz));
        }

        // If an enemy is visible near the ping, focus and fight them (favoring whoever is on the pinging ally).
        let sender_pos = self
            .players
            .iter()
            .find(|mate| mate.seat == sender_seat && mate.in_play())
            .map(|mate| (mate.runner.x, mate.runner.z));
        let p = &self.players[index];
        let foe = self
            .players
            .iter()
            .enumerate()
            .filter(|(ei, e)| {
                e.team != team
                    && e.in_play()
                    && !e.effects.untouchable()
                    && !self.hidden_from(index, *ei)
                    && (e.runner.x - tx).hypot(e.runner.z - tz) <= 12.0
                    && (e.runner.x - px).hypot(e.runner.z - pz) <= 14.0
            })
            .min_by(|(_, a), (_, b)| {
                let score = |e: &Fighter| {
                    let near_sender = sender_pos
                        .map(|(sx, sz)| (e.runner.x - sx).hypot(e.runner.z - sz))
                        .unwrap_or(10.0);
                    let hp_share = e.hp / e.stats().health.max(1.0);
                    near_sender * 0.5 + hp_share * 6.0
                };
                score(a).total_cmp(&score(b))
            });

        if let Some((ei, enemy)) = foe {
            let (dx, dz) = (enemy.runner.x - px, enemy.runner.z - pz);
            let gap = dx.hypot(dz).max(0.01);
            let range = p.stats().range;
            let hold = if is_melee(p.champ) { range * 0.78 } else { range * 0.85 };
            let stick = if gap > hold {
                Stick { x: dx / gap, z: dz / gap }
            } else if gap < range * 0.52 && !is_melee(p.champ) {
                Stick { x: -dx / gap, z: -dz / gap }
            } else {
                Stick::default()
            };
            return Some(Input {
                stick,
                yaw: dx.atan2(dz),
                arena_target: Some(ArenaTarget::Champion { seat: enemy.seat }),
                fire: gap < aimed_range(p.champ, 0) - 0.3
                    && p.cooldown[0] <= 0.0
                    && !self.bot_runewisp_waits_for_mark(index, ei),
                jump: gap < 6.5 && p.cooldown[1] <= 0.0,
                crouch: !matches!(p.champ, 4 | 8) && gap > 3.5 && gap < 8.5 && p.cooldown[2] <= 0.0,
                press: (gap < 6.0 && p.cooldown[3] <= 0.0).then_some(crate::bout::Press::Both),
                ..Default::default()
            });
        }

        let wp = layout.bot_path(p, (tx, tz));
        let (dx, dz) = (wp.0 - px, wp.1 - pz);
        let d = dx.hypot(dz).max(0.01);
        Some(Input {
            stick: if dist_to_ping > 3.0 {
                Stick { x: dx / d, z: dz / d }
            } else {
                Stick::default()
            },
            yaw: dx.atan2(dz),
            ..Default::default()
        })
    }
    /// Team regroup guard: stops bots from trickling 1-by-1 into an outnumbered objective fight
    /// when reinforcements are spawning or walking up right behind them.
    pub(super) fn bot_regroup_input(&self, index: usize, objective: (f32, f32)) -> Option<Input> {
        let p = &self.players[index];
        if self.side_size() < 3
            || bot_tier(p.skill) == BotTier::Easy
            || !p.in_play()
            || self.crown_open(p.team as usize)
            || self.base_threatened(p.team)
        {
            return None;
        }
        let team = p.team;
        let px = p.runner.x;
        let pz = p.runner.z;
        let to_obj = (objective.0 - px).hypot(objective.1 - pz);
        // Only stage while approaching the fight zone (not already brawling inside it or way back in base).
        if !(10.5..=30.0).contains(&to_obj) {
            return None;
        }
        // Never stall if an enemy is already in our face.
        let enemy_close = self.players.iter().enumerate().any(|(ei, e)| {
            e.team != team
                && e.in_play()
                && !self.hidden_from(index, ei)
                && (e.runner.x - px).hypot(e.runner.z - pz) < 11.0
        });
        if enemy_close {
            return None;
        }

        let visible_enemies = self
            .players
            .iter()
            .enumerate()
            .filter(|(ei, e)| {
                e.team != team
                    && e.in_play()
                    && !self.hidden_from(index, *ei)
                    && (e.runner.x - objective.0).hypot(e.runner.z - objective.1) <= 15.0
            })
            .count();
        // On Crown Train, the HUD escort counter is public information for both teams.
        let enemies_at_obj = if self.is_crown_train() {
            let hud_escorts = usize::from(self.train.escort_counts[1 - team as usize]);
            // Also count escorts currently inside the Train radius if escort_counts hasn't ticked yet.
            let live_escorts = self
                .players
                .iter()
                .filter(|e| {
                    e.team != team
                        && e.in_play()
                        && (e.runner.x - self.train.x).hypot(e.runner.z - self.train.z)
                            <= TRAIN_ESCORT_RADIUS
                })
                .count();
            visible_enemies.max(hud_escorts).max(live_escorts)
        } else {
            visible_enemies
        };
        let allies_at_obj = self
            .players
            .iter()
            .filter(|a| {
                a.team == team
                    && a.seat != p.seat
                    && a.in_play()
                    && a.hp / a.stats().health.max(1.0) >= 0.35
                    && (a.runner.x - objective.0).hypot(a.runner.z - objective.1) <= 15.0
            })
            .count();
        // Outnumbered even if we walk in alone (e.g. 1v2, 1v3, 2v4).
        if enemies_at_obj < allies_at_obj + 2 {
            return None;
        }

        // Wait only if at least one healthy ally is actually walking up behind us or about to respawn.
        let layout = self.layout();
        let home = layout.huts[team as usize];
        let my_home_dist = (home.0 - px).hypot(home.1 - pz);
        let reinforcement_soon = self.players.iter().any(|a| {
            if a.team != team || a.seat == p.seat {
                return false;
            }
            if a.respawn > 0.0 {
                return a.respawn <= 4.5 && my_home_dist <= 75.0;
            }
            a.in_play()
                && a.hp / a.stats().health.max(1.0) >= 0.45
                && (a.runner.x - objective.0).hypot(a.runner.z - objective.1) > 13.0
                && (a.runner.x - px).hypot(a.runner.z - pz) <= 32.0
                && (home.0 - a.runner.x).hypot(home.1 - a.runner.z) < my_home_dist + 4.0
        });
        if !reinforcement_soon {
            return None;
        }

        // Hold a safe staging point ~14.5u toward our home from the objective (within vision edge).
        let (hx, hz) = (home.0 - objective.0, home.1 - objective.1);
        let hd = hx.hypot(hz).max(0.01);
        let stage = (objective.0 + hx / hd * 14.5, objective.1 + hz / hd * 14.5);
        let stage_gap = (stage.0 - px).hypot(stage.1 - pz);
        let stick = if stage_gap > 2.2 {
            let wp = layout.bot_path(p, stage);
            let (dx, dz) = (wp.0 - px, wp.1 - pz);
            let d = dx.hypot(dz).max(0.01);
            Stick { x: dx / d, z: dz / d }
        } else {
            Stick::default()
        };
        Some(Input {
            stick,
            yaw: (objective.0 - px).atan2(objective.1 - pz),
            ..Default::default()
        })
    }
    /// A Steady or Sharp bot hitting a tower, or trading with a healthy
    /// champion while healthy itself, breaks off for one attack when that
    /// attack lands a last hit.
    pub(super) fn bot_take_last_hit(&self, seat: u8, mut input: Input) -> Input {
        if self.kind != 1 || self.time < DRAFT || input.pitch != 0.0 { return input; }
        let Some(index) = self.players.iter().position(|p| p.seat == seat) else { return input };
        let p = &self.players[index];
        let swinging_elsewhere = p.auto_windup > 0.0
            && !matches!(p.auto_windup_target, Some(ShotLock::Minion(_)));
        if !p.in_play() || bot_tier(p.skill) == BotTier::Easy || p.kit.casting.is_some()
            || swinging_elsewhere {
            return input;
        }
        let free = match input.arena_target {
            Some(ArenaTarget::Tower { index }) => self.towers.get(usize::from(index))
                .is_some_and(|tower| tower.tier < 2),
            // Not while answering a champion who has just hit it.
            Some(ArenaTarget::Champion { seat }) => p.hp >= p.stats().health * 0.5
                && self.players.iter().enumerate().find(|(_, enemy)| enemy.seat == seat)
                    .is_some_and(|(other, enemy)| p.last_hit != Some(other)
                        && enemy.hp >= enemy.stats().health * 0.5),
            _ => false,
        };
        if !free { return input; }
        let range = self.attack_range(index);
        let beside = self.minions.iter().filter(|m| m.team != p.team && m.hp > 0.0
            && m.camp.is_none() && (m.x - p.runner.x).hypot(m.z - p.runner.z) <= range * 0.95)
            .collect::<Vec<_>>();
        if let Some((minion, BotPick::Finish)) = self.bot_last_hit(index, &beside, true) {
            let dx = minion.x - p.runner.x;
            let dz = minion.z - p.runner.z;
            let gap = dx.hypot(dz).max(0.01);
            if gap > range * 0.85 {
                input.stick = Stick { x: dx / gap, z: dz / gap };
            }
            input.yaw = dx.atan2(dz);
            input.arena_target = Some(ArenaTarget::Minion { id: minion.id });
            input.fire = false;
            input.jump = false;
            input.crouch = false;
            input.press = None;
        }
        input
    }
    /// Which pet in reach a Steady or Sharp bot attacks, or stands by so its attack is ready when that pet can be finished. The
    /// bot reckons each pet's health at the moment its own hit would land
    /// from the shots in the air and the timers of the pets fighting it.
    fn bot_last_hit<'a>(&'a self, index: usize, pets: &[&'a Minion], pressing: bool)
        -> Option<(&'a Minion, BotPick)> {
        let p = &self.players[index];
        if let Some(ShotLock::Minion(id)) = p.auto_windup_target {
            if let Some(minion) = pets.iter().find(|m| m.id == id) {
                return Some((*minion, BotPick::Finish));
            }
        }
        let stats = p.stats();
        let interval = stats.attack_interval();
        let range = self.attack_range(index);
        let misjudge = if bot_tier(p.skill) == BotTier::Sharp { BOT_SHARP_MISJUDGE }
            else { BOT_STEADY_MISJUDGE };
        let lands = |m: &Minion| {
            let (dx, dz) = (m.x - p.runner.x, m.z - p.runner.z);
            let gap = dx.hypot(dz);
            let walk = (gap - range * 0.8).max(0.0) / stats.move_speed.max(0.1);
            let turn = {
                use std::f32::consts::{PI, TAU};
                turn_seconds(p.champ, (dx.atan2(dz) - p.facing + PI).rem_euclid(TAU) - PI)
            };
            // A shot leaves from in front of the champion and lands on the
            // pet's edge, not its middle.
            p.auto_cd.max(walk).max(turn) + attack_wind_up(p.champ, interval)
                + CHAMPION_STATS[p.champ].projectile_speed.map_or(0.0, |speed|
                    (gap.min(range) - ATTACK_MUZZLE - PET_SHOT_REACH).max(0.0) / speed)
        };
        let health = |m: &Minion, seconds: f32| m.hp - self.pet_wear(m.id, seconds);
        let auto_damage = |m: &Minion| stats.attack
            + if m.camp.is_none() { PET_LAST_HIT_BONUS } else { 0.0 };
        // The swing has to be right a tick either side of when it lands.
        let finish = pets.iter().filter(|m| {
            let at = lands(m) + (self.pet_quirk(m) - 0.5) * 2.0 * misjudge;
            health(m, at + BOT_TIMING_SLACK) > 0.0
                && health(m, at - BOT_TIMING_SLACK) <= auto_damage(m)
        }).max_by(|a, b| a.kind.stats().gold.cmp(&b.kind.stats().gold)
            .then(b.hp.total_cmp(&a.hp)));
        if let Some(minion) = finish { return Some((*minion, BotPick::Finish)); }
        // A pet the wave will finish before a second attack could land is
        // worth standing by for.
        let slipping = pets.iter()
            .filter(|m| !pressing && m.camp.is_none()
                && (m.x - p.runner.x).hypot(m.z - p.runner.z) <= range * 1.1
                && health(m, lands(m)) > 0.0
                && health(m, lands(m)) <= auto_damage(m) * 2.2
                && health(m, lands(m) + interval) <= 0.0)
            .min_by(|a, b| a.hp.total_cmp(&b.hp));
        if let Some(minion) = slipping { return Some((*minion, BotPick::Stand)); }
        pets.iter().max_by(|a, b| health(a, lands(a) + interval)
            .total_cmp(&health(b, lands(b) + interval))).map(|minion| (*minion, BotPick::Free))
    }
    /// A bot that has had its tier's reaction time walks out of an enemy
    /// circle before it lands and out of the path of an enemy shot, when it
    /// can still get clear.
    pub(super) fn bot_dodge(&mut self, seat: u8, mut input: Input) -> Input {
        if self.kind != 1 || self.time < DRAFT || input.pitch != 0.0
            || !self.bot_does(BOT_DODGES) {
            return input;
        }
        let Some(index) = self.players.iter().position(|p| p.seat == seat) else { return input };
        let p = &self.players[index];
        if !p.in_play() || p.effects.cannot_move() || p.kit.casting.is_some() { return input; }
        let tier = tier_row(p.skill);
        // Each warning is noticed a little sooner or later than the last,
        // and now and then not at all.
        let noticed = |born: f32| {
            let salt = u64::from(born.to_bits());
            (self.bot_noise(index, salt, 1000.0) >= BOT_UNSEEN[tier])
                .then(|| BOT_REACTION[tier] * (0.8 + 0.4 * self.bot_noise(index, salt ^ 0x51, 1000.0)))
        };
        let me = (p.runner.x, p.runner.z);
        let pace = p.speed().max(0.1);
        let layout = self.layout();
        let hostile = |owner: usize| self.players[owner].team != p.team;
        let non_hazard = |kind: ZoneKind| matches!(kind,
            ZoneKind::Sanctuary | ZoneKind::Thicket | ZoneKind::LeyConduit | ZoneKind::Sunbell
            | ZoneKind::Moonbeam | ZoneKind::Tailwind | ZoneKind::GrandElixir
            | ZoneKind::AuroraVeil | ZoneKind::NorthernLights | ZoneKind::ClockTurret
            | ZoneKind::SoundMirror | ZoneKind::WaterPuddle | ZoneKind::DustBath
            | ZoneKind::HearthRing | ZoneKind::BreezeRibbon | ZoneKind::OrbitingStars
            | ZoneKind::MirrorClone | ZoneKind::HiveTitan | ZoneKind::MothShadow
            | ZoneKind::BansheeClone | ZoneKind::BansheeHaunt | ZoneKind::SpringBumper
            | ZoneKind::BuriedBone | ZoneKind::SnowPile | ZoneKind::InkPuddle);
        // Wall-aware radial exit from a circular zone at `(zx, zz)`.
        let clear_exit = |zx: f32, zz: f32| -> (f32, f32) {
            let (dx, dz) = (me.0 - zx, me.1 - zz);
            let gap = dx.hypot(dz);
            let (rx, rz) = if gap > 0.05 {
                (dx / gap, dz / gap)
            } else {
                (if p.team == 0 { -1.0 } else { 1.0 }, 0.0)
            };
            if !layout.in_wall(me.0 + rx * 1.4, me.1 + rz * 1.4, 0.45) {
                return (rx, rz);
            }
            let s = std::f32::consts::FRAC_1_SQRT_2;
            let sign = if p.team == 0 { 1.0 } else { -1.0 };
            let alts = [
                ((rx - rz * sign) * s, (rz + rx * sign) * s),
                ((rx + rz * sign) * s, (rz - rx * sign) * s),
                (-rz * sign, rx * sign),
                (rz * sign, -rx * sign),
            ];
            alts.into_iter()
                .find(|&(ax, az)| !layout.in_wall(me.0 + ax * 1.4, me.1 + az * 1.4, 0.45))
                .unwrap_or((rx, rz))
        };
        let circle = self.zones.iter()
            .filter(|zone| hostile(zone.owner) && zone.delay > 0.0
                && !non_hazard(zone.kind)
                && noticed(zone.born).is_some_and(|reaction| self.time - zone.born >= reaction))
            .find_map(|zone| {
                let gap = (me.0 - zone.x).hypot(me.1 - zone.z);
                let short = zone.radius + BOT_DODGE_MARGIN - gap;
                if short <= 0.0 || short / pace > zone.delay { return None; }
                if !self.point_visible_to_team(p.team, zone.x, zone.z) { return None; }
                Some(clear_exit(zone.x, zone.z))
            });
        // Steady and Sharp bots also step out of active damaging/CC ground zones
        // (Whiteout, ArcStorm, Caldera, Whirlpool, AcidPool, MagmaPool, etc.)
        // unless they are one hit from finishing an enemy or an open Crown.
        let one_hit_kill = matches!(input.arena_target, Some(ArenaTarget::Crown))
            || matches!(input.arena_target, Some(ArenaTarget::Champion { seat: foe_seat })
                if self.players.iter().any(|e| e.seat == foe_seat && e.in_play()
                    && distance(p, e) <= self.attack_range(index)
                    && e.hp <= p.stats().attack * 1.4));
        let active_hazard = || {
            if tier == 0 || one_hit_kill { return None; }
            self.zones.iter()
                .filter(|zone| hostile(zone.owner) && zone.delay <= 0.0 && zone.left > 0.25
                    && !non_hazard(zone.kind)
                    && noticed(zone.born).is_some_and(|reaction| self.time - zone.born >= reaction))
                .find_map(|zone| {
                    let gap = (me.0 - zone.x).hypot(me.1 - zone.z);
                    if gap >= zone.radius + 0.15 { return None; }
                    if !self.point_visible_to_team(p.team, zone.x, zone.z) { return None; }
                    Some(clear_exit(zone.x, zone.z))
                })
        };
        let shot = || self.skillshots.iter()
            .filter(|shot| hostile(shot.owner) && shot.lock.is_none() && shot.bobber.is_none()
                && noticed(shot.born).is_some_and(|reaction| self.time - shot.born >= reaction))
            .find_map(|shot| {
                let speed = shot.vx.hypot(shot.vz);
                if speed < 0.1 { return None; }
                let (ux, uz) = (shot.vx / speed, shot.vz / speed);
                let (rx, rz) = (me.0 - shot.x, me.1 - shot.z);
                let along = rx * ux + rz * uz;
                let side = rx * uz - rz * ux;
                let short = shot.radius + SKILLSHOT_CHAMPION_RADIUS + BOT_DODGE_MARGIN - side.abs();
                if along < 0.0 || along > shot.remaining + shot.radius + SKILLSHOT_CHAMPION_RADIUS
                    || short <= 0.0
                    || short / pace > along / speed
                    || !self.point_visible_to_team(p.team, shot.x, shot.z) {
                    return None;
                }
                let mut sign = if side.abs() < 1.0e-4 {
                    if p.team == 0 { 1.0 } else { -1.0 }
                } else if side > 0.0 {
                    1.0
                } else {
                    -1.0
                };
                if layout.in_wall(me.0 + uz * sign * 1.2, me.1 - ux * sign * 1.2, 0.45)
                    && !layout.in_wall(me.0 - uz * sign * 1.2, me.1 + ux * sign * 1.2, 0.45) {
                    sign = -sign;
                }
                Some((uz * sign, -ux * sign))
            });
        if let Some((x, z)) = circle.or_else(shot).or_else(active_hazard) {
            input.stick = Stick { x, z };
            self.players[index].mind.urgent_until = self.time + 0.1;
        }
        input
    }
    pub(super) fn bot_mana_discipline(&self, seat: u8, mut input: Input) -> Input {
        if self.kind != 1 || self.time < DRAFT { return input; }
        let Some(index) = self.players.iter().position(|p| p.seat == seat) else { return input };
        let p = &self.players[index];
        let reserve = if bot_tier(p.skill) == BotTier::Sharp { BOT_SHARP_MANA_RESERVE }
            else { BOT_MANA_RESERVE };
        // Rush: a push spends what it has on the wave in the way.
        let reserve = if self.bot_rush_push(p.team).is_some() { 0.25 } else { reserve };
        if p.mana >= p.stats().mana * reserve { return input; }
        let fighting = matches!(input.arena_target, Some(ArenaTarget::Champion { .. }))
            || self.players.iter().enumerate().any(|(other, enemy)| enemy.team != p.team
                && enemy.in_play() && !self.hidden_from(index, other) && distance(p, enemy) < 9.0);
        if fighting { return input; }
        input.fire = false;
        if !(p.champ == FLINTFINCH && p.kit.roost > 0.0) {
            input.press = None;
        }
        if !matches!(p.champ, 4 | 8 | GLIMMERBELL | BOREALIS) {
            input.jump = false;
            input.crouch = false;
        }
        input
    }
    /// A bot steers in straight lines and its roads run through the towers.
    /// One that walks into a standing tower's base goes round it on the side
    /// it already leans to.
    pub(super) fn bot_round_towers(&self, seat: u8, mut input: Input) -> Input {
        if self.kind != 1 || self.time < DRAFT { return input; }
        let Some(p) = self.players.iter().find(|p| p.seat == seat) else { return input };
        let (sx, sz) = (input.stick.x, input.stick.z);
        let push = sx.hypot(sz);
        if push < 0.1 { return input; }
        // Rush's one road also runs through both Crowns, and a bot back
        // from its hut would stand against its own until the match ended.
        let layout = self.layout();
        let crowns = layout.crowns.iter().zip(self.crown_hp)
            .filter(|&(_, hp)| (self.short || self.map.is_yule_valley()) && hp > 0.0)
            .map(|(at, _)| (at.0, at.1, CROWN_FOOTPRINT));
        let towers = self.towers.iter().filter(|tower| tower.hp > 0.0)
            .map(|tower| (tower.x, tower.z, TOWER_FOOTPRINT));
        for (x, z, footprint) in towers.chain(crowns) {
            let (dx, dz) = (x - p.runner.x, z - p.runner.z);
            let gap = dx.hypot(dz);
            if gap > footprint + 0.5 || gap < 0.001 || sx * dx + sz * dz <= 0.0 { continue; }
            let (tx, tz) = (dz / gap, -dx / gap);
            let lean = sx * tx + sz * tz;
            // Dead on, both teams pass on the same side of the map.
            let side = if lean.abs() > 1.0e-4 * push { lean.signum() }
                else if tz != 0.0 { tz.signum() }
                else { -(tx * p.runner.x).signum() };
            input.stick = Stick { x: tx * side * push, z: tz * side * push };
            break;
        }
        input
    }
    /// Whether the guard lets a bot stand inside an enemy tower's range:
    /// its pets are taking the shots, the tower is about to fall, a knock-out
    /// is certain, or enough of its team is there to take the tower without pets.
    pub(super) fn bot_may_enter(&self, index: usize, tower_index: usize) -> bool {
        let p = &self.players[index];
        let tower = &self.towers[tower_index];
        let hp_ratio = p.hp / p.stats().health;
        let bold = p.skill >= 0.9;
        // From four minutes in, three healthy champions together (the whole
        // side in smaller formats) may take a tower without pets once minions
        // clear its backdoor shield (or at <= 8% HP, or in Rush where
        // short_backdoor >= 1.0); whoever drops to half health steps out.
        let backdoor_ok = !self.tower_backdoor(tower_index)
            || tower.hp <= tower.max_hp * 0.08
            || (self.short && self.tuning.short_backdoor >= 1.0);
        let pack = backdoor_ok && self.time >= DRAFT + self.pack_from() && self.players.iter().filter(|ally|
            ally.team == p.team && ally.selected && ally.respawn <= 0.0 && !ally.busy
            && distance(ally, p) < 9.0
            && ally.hp >= ally.stats().health * 0.5).count()
            >= self.players.iter().filter(|ally| ally.team == p.team).count().clamp(2, 3);
        // One or two a side cannot gather a group, so late on a healthy bot
        // may trade with a tower by itself or the match stalls.
        let lone_push = (backdoor_ok || self.short) && self.time >= DRAFT + self.pack_from()
            && self.players.iter().filter(|ally| ally.team == p.team).count() < 3;
        let cover = self.minions.iter().any(|m| m.team == p.team && m.hp > m.max_hp * 0.25
            && (m.x - tower.x).hypot(m.z - tower.z) < TOWER_RANGE - 0.4);
        // Rush: two champions whose hits the tower takes in full go in on
        // a tower nobody is guarding; in a Duel, the one champion.
        let escorted = self.bot_rush_push(p.team) == Some(tower_index)
            && self.players.iter().filter(|ally| ally.team == p.team && ally.in_play()
                && distance(ally, p) < 9.0 && ally.hp >= ally.stats().health * 0.5).count()
                >= self.side.min(2)
            && (self.tower_takes_hits_in_full(tower_index) || self.duel());
        let targeted = tower.target == Some(TowerTarget::Champion(p.seat));
        let falling = tower.hp <= tower.max_hp * 0.06
            || tower.hp <= self.structure_hit(index, tower.max_hp) * BACKDOOR_SHARE;
        // Three ramping tower shots must leave the bot standing, and the
        // enemy must be one hit from going down and within reach.
        let stats = p.stats();
        let minutes = (self.time - DRAFT) / 60.0;
        let three_shots = (0..3).map(|shot| tower_shot_damage(minutes, shot)).sum::<f32>()
            * mitigation(stats.armor, 0.0);
        let certain = p.hp > three_shots * 1.15 && hp_ratio >= 0.7
            && self.players.iter().any(|enemy|
                enemy.team != p.team && enemy.selected && enemy.respawn <= 0.0 && !enemy.busy
                && distance(enemy, p) < 4.5
                && enemy.hp <= stats.attack * mitigation(enemy.stats().armor, 0.0)
                    * if bold { 1.5 } else { 1.0 });
        cover && !targeted && hp_ratio >= 0.35 || falling && hp_ratio > 0.3 || certain
            || pack && hp_ratio >= 0.5 || lone_push && hp_ratio >= 0.6
            || escorted && hp_ratio >= 0.5
    }
    /// Whether `at` lies past `tower` toward the enemy base from `team`'s
    /// perspective. Uses lane progress on lane towers so curved/horizontal/vertical
    /// side lanes (such as Summit bottom lane) are exact instead of diagonal.
    pub(super) fn bot_behind_tower(&self, team: u8, tower: &Tower, at: (f32, f32)) -> bool {
        let layout = self.layout();
        let dir = if team == 0 { 1.0_f32 } else { -1.0_f32 };
        if let Some(lane) = tower.lane {
            if layout.lane_distance(lane, at) < 18.0 {
                let at_t = layout.lane_progress(lane, at);
                let tower_t = layout.lane_progress(lane, (tower.x, tower.z));
                return (at_t - tower_t) * dir > 0.004;
            }
        }
        layout.team_progress(team, at) > layout.team_progress(team, (tower.x, tower.z)) + 0.8
    }
    /// Whether `target_at` is shielded behind a standing enemy lane `tower`
    /// while the bot at `from` is still on the near side of that tower.
    fn point_behind_tower(&self, team: u8, tower: &Tower, target_at: (f32, f32), from: (f32, f32)) -> bool {
        let Some(lane) = tower.lane else { return false };
        let layout = self.layout();
        (tower.x - target_at.0).hypot(tower.z - target_at.1) < 22.0
            && layout.lane_distance(lane, target_at) < 16.0
            && !self.bot_behind_tower(team, tower, from)
            && self.bot_behind_tower(team, tower, target_at)
    }
    /// Whether `target_at` sits behind any standing enemy lane tower that the
    /// bot itself has not already passed.
    fn target_behind_enemy_tower(&self, index: usize, target_at: (f32, f32)) -> bool {
        let p = &self.players[index];
        let from = (p.runner.x, p.runner.z);
        self.towers.iter().any(|tower| {
            tower.team != p.team && tower.hp > 0.0
                && self.point_behind_tower(p.team, tower, target_at, from)
        })
    }
    /// A clear standoff spot strictly on `team`'s own side of `tower`, outside
    /// `TOWER_RANGE + 1.1`, following the lane centerline for lane towers.
    pub(super) fn safe_tower_standoff(&self, team: u8, tower: &Tower) -> (f32, f32) {
        let layout = self.layout();
        let standoff = TOWER_RANGE + 1.1;
        if let Some(lane) = tower.lane {
            let dir = if team == 0 { 1.0_f32 } else { -1.0_f32 };
            let tt = layout.lane_progress(lane, (tower.x, tower.z));
            let mut fallback = (tower.x, tower.z);
            for step in 1..=20 {
                let t = (tt - dir * (step as f32 * 0.008)).clamp(0.0, 1.0);
                let pt = layout.lane_point(lane, t);
                let dist = (pt.0 - tower.x).hypot(pt.1 - tower.z);
                if dist >= standoff {
                    fallback = pt;
                    if !layout.in_wall(pt.0, pt.1, 0.55) && layout.in_bounds(pt) {
                        return pt;
                    }
                }
            }
            if (fallback.0 - tower.x).hypot(fallback.1 - tower.z) >= standoff {
                return fallback;
            }
        }
        let home = layout.huts[usize::from(team)];
        let (hx, hz) = (home.0 - tower.x, home.1 - tower.z);
        let hlen = hx.hypot(hz).max(0.01);
        (tower.x + hx / hlen * standoff, tower.z + hz / hlen * standoff)
    }
    /// Bots stay out of enemy tower range unless their pets are taking the
    /// shots, the tower is about to fall or a kill is certain; caught inside,
    /// they walk out and do not turn back for a moment.
    pub(super) fn bot_tower_guard(&mut self, seat: u8, mut input: Input) -> Input {
        if self.kind != 1 || self.time < DRAFT || !self.bot_tower_guard_on {
            return input;
        }
        let Some(index) = self.players.iter().position(|p| p.seat == seat) else { return input };
        let p = &self.players[index];
        if !p.selected || p.respawn > 0.0 || p.busy { return input; }
        let at = (p.runner.x, p.runner.z);
        let hp_ratio = p.hp / p.stats().health;
        let stick = (input.stick.x, input.stick.z);
        let moving = stick.0.hypot(stick.1) > 0.1;
        let urgent = self.players[index].mind.urgent_until > self.time;
        let mut flee: Option<usize> = None;
        let mut block: Option<(usize, f32, f32, f32)> = None;
        for (tower_index, tower) in self.towers.iter().enumerate()
            .filter(|(_, tower)| tower.team != p.team && tower.hp > 0.0) {
            let gap = (tower.x - at.0).hypot(tower.z - at.1);
            if gap > TOWER_RANGE + 3.0 || self.bot_may_enter(index, tower_index) { continue; }
            if gap < TOWER_RANGE {
                flee = Some(tower_index);
            } else if moving || self.players[index].tower_flee_until > self.time {
                let next = (at.0 + stick.0 * 1.2, at.1 + stick.1 * 1.2);
                let after = (tower.x - next.0).hypot(tower.z - next.1);
                if after < gap && after < TOWER_RANGE + 0.6 && !(urgent && after >= TOWER_RANGE)
                    && block.is_none_or(|(_, _, _, best)| gap < best) {
                    block = Some((tower_index, tower.x, tower.z, gap));
                }
            }
        }
        if let Some(tower_index) = flee {
            let layout = self.layout();
            let tower = &self.towers[tower_index];
            let (dx, dz) = (at.0 - tower.x, at.1 - tower.z);
            let gap = dx.hypot(dz).max(0.01);
            let (rx, rz) = (dx / gap, dz / gap);
            let standoff = self.safe_tower_standoff(p.team, tower);
            let (hx, hz) = (standoff.0 - at.0, standoff.1 - at.1);
            let hlen = hx.hypot(hz).max(0.01);
            let (hx, hz) = (hx / hlen, hz / hlen);
            let behind = self.bot_behind_tower(p.team, tower, at);
            let radial_clear = !layout.in_wall(at.0 + rx * 2.2, at.1 + rz * 2.2, 0.65)
                && layout.in_bounds((at.0 + rx * 4.0, at.1 + rz * 4.0));
            let (fx, fz) = if !behind && (rx * hx + rz * hz) >= 0.35 && radial_clear {
                (rx, rz)
            } else {
                let s = std::f32::consts::FRAC_1_SQRT_2;
                let candidates = [
                    (hx, hz),
                    (rx, rz),
                    ((rx - rz) * s, (rz + rx) * s),
                    ((rx + rz) * s, (rz - rx) * s),
                    (-rz, rx),
                    (rz, -rx),
                    ((hx - hz) * s, (hz + hx) * s),
                    ((hx + hz) * s, (hz - hx) * s),
                ];
                let mut best = (hx, hz);
                let mut best_score = f32::NEG_INFINITY;
                for (nx, nz) in candidates {
                    let near = (at.0 + nx * 2.5, at.1 + nz * 2.5);
                    let far = (at.0 + nx * 5.0, at.1 + nz * 5.0);
                    let blocked = layout.in_wall(near.0, near.1, 0.65)
                        || !layout.in_bounds(far);
                    let deeper_behind = !behind && self.bot_behind_tower(p.team, tower, near);
                    let score = 2.0 * (nx * hx + nz * hz) + 0.8 * (nx * rx + nz * rz)
                        - if blocked { 6.0 } else { 0.0 }
                        - if deeper_behind { 4.0 } else { 0.0 };
                    if score > best_score {
                        best_score = score;
                        best = (nx, nz);
                    }
                }
                best
            };
            let unperch = if p.champ == FLINTFINCH && p.kit.roost > 0.0 { input.press } else { None };
            self.players[index].tower_flee_until = self.time + 2.5;
            self.players[index].mind.urgent_until = self.time + 0.1;
            return Input { stick: Stick { x: fx, z: fz }, yaw: input.yaw,
                press: unperch, ..Default::default() };
        }
        // Enemy pets with no allied pets about will turn on the bot: back off
        // toward its own side until its wave arrives, still free to cast.
        let p = &self.players[index];
        let close = |m: &Minion, range: f32| m.hp > 0.0
            && (m.x - at.0).hypot(m.z - at.1) < range;
        let hunted = self.minions.iter().filter(|m| m.team == 1 - p.team
            && (m.chase == Some(p.seat) || close(m, PET_AGGRO + 1.2))).count();
        // A lone pet is fair game; two or more, or one when hurt, is not.
        // A healthy bot at an open Crown keeps hitting it through the pets
        // that spawn beside it.
        let layout = self.layout();
        let home_crown = layout.crowns[usize::from(p.team)];
        let defending_crown = self.crown_under_attack(p.team)
            && (home_crown.0 - at.0).hypot(home_crown.1 - at.1) < 16.0;
        let guarding_exposed_crown = defending_crown
            || self.crown_open(1 - usize::from(p.team))
                && (home_crown.0 - at.0).hypot(home_crown.1 - at.1) < 14.0;
        let crown = layout.crowns[1 - p.team as usize];
        let finishing = self.crown_open(p.team as usize) && hp_ratio >= 0.5
            && (crown.0 - at.0).hypot(crown.1 - at.1) < 14.0;
        // Do not abandon a guaranteed kill-confirm on an enemy champion right in front of us
        // because of two lane minions or a generic low-HP retreat check.
        let finishing_champ = match input.arena_target {
            Some(ArenaTarget::Champion { seat: foe_seat }) => {
                self.players.iter().enumerate()
                    .find(|(other_i, foe)| foe.seat == foe_seat && foe.team != p.team
                        && foe.in_play() && !foe.effects.untouchable()
                        && !self.hidden_from(index, *other_i))
                    .is_some_and(|(other_i, foe)| {
                        let d = distance(p, foe);
                        let foe_share = foe.hp / foe.stats().health.max(1.0);
                        let under_tower = self.towers.iter().any(|t| t.team == foe.team && t.hp > 0.0
                            && (t.x - foe.runner.x).hypot(t.z - foe.runner.z) < TOWER_RANGE + 0.3);
                        !under_tower
                            && d <= p.stats().range.max(6.5) + 2.0
                            && ((foe_share < 0.26 && hp_ratio >= 0.18)
                                || (hp_ratio >= 0.22 && self.bot_read_fight(index, other_i).finishes))
                    })
            }
            _ => false,
        };
        // In Rush's overtime a healthy bot wades through the pets.
        let wading = self.racing() && hp_ratio >= self.tuning.short_race_health;
        if (hunted >= 2 || hunted == 1 && hp_ratio < 0.5) && input.pitch == 0.0 && !finishing
            && !finishing_champ && !wading && !guarding_exposed_crown
            && !self.minions.iter().any(|m| m.team == p.team && close(m, 6.0)) {
            let home = layout.huts[p.team as usize];
            let path = layout.bot_path(p, home);
            let (dx, dz) = (path.0 - at.0, path.1 - at.1);
            let gap = dx.hypot(dz).max(0.01);
            input.stick = Stick { x: dx / gap, z: dz / gap };
            if !matches!(input.arena_target, Some(ArenaTarget::Minion { .. })) {
                input.arena_target = None;
            }
            return input;
        }
        if let Some((tower_index, tx, tz, gap)) = block {
            let tower = &self.towers[tower_index];
            let behind_tower = self.bot_behind_tower(p.team, tower, at);
            let in_tower_lane = tower.lane.is_some_and(|lane| layout.lane_distance(lane, at) < 15.0);
            let target_under_tower = match input.arena_target {
                Some(ArenaTarget::Tower { index: target }) => usize::from(target) == tower_index,
                Some(ArenaTarget::Minion { id }) => self.minions.iter().any(|m| {
                    m.id == id && m.hp > 0.0
                        && ((m.x - tx).hypot(m.z - tz) < TOWER_RANGE + 0.8
                            || self.bot_behind_tower(p.team, tower, (m.x, m.z)))
                }),
                Some(ArenaTarget::Champion { seat: foe_seat }) => self.players.iter().any(|foe| {
                    foe.seat == foe_seat && foe.in_play()
                        && ((foe.runner.x - tx).hypot(foe.runner.z - tz) < TOWER_RANGE + 0.8
                            || self.bot_behind_tower(p.team, tower, (foe.runner.x, foe.runner.z)))
                }),
                None => in_tower_lane,
                _ => false,
            };
            let approaching_wave = self.minions.iter().any(|m| m.team == p.team && m.hp > m.max_hp * 0.25
                && m.chase.is_none() && m.aggro.is_none()
                && (m.x - tx).hypot(m.z - tz) < TOWER_RANGE + 1.4
                && !self.minions.iter().any(|enemy| enemy.team != p.team && enemy.hp > 0.0
                    && (enemy.x - m.x).hypot(enemy.z - m.z) < 7.5));
            let (rx, rz) = if gap > 0.01 { ((at.0 - tx) / gap, (at.1 - tz) / gap) }
                else { (if p.team == 0 { -1.0 } else { 1.0 }, 0.0) };
            let backoff_stick = || {
                let standoff = self.safe_tower_standoff(p.team, tower);
                let (bx, bz) = (standoff.0 - tx, standoff.1 - tz);
                let blen = bx.hypot(bz).max(0.01);
                let (bx, bz) = (bx / blen, bz / blen);
                // If radial points cleanly back toward our side of the tower, step straight out;
                // otherwise guide back along the tower's own-team backoff axis so we never slide
                // sideways behind the tower.
                if rx * bx + rz * bz < 0.35 {
                    Stick { x: bx, z: bz }
                } else {
                    Stick { x: rx, z: rz }
                }
            };
            if target_under_tower && !behind_tower {
                let wait_gap = TOWER_RANGE + 0.9;
                if !approaching_wave || gap < wait_gap - 0.15 || hp_ratio < 0.35 {
                    input.stick = backoff_stick();
                } else if gap <= wait_gap + 0.15 {
                    input.stick = Stick::default();
                }
                return input;
            }
            let radial = stick.0 * rx + stick.1 * rz;
            let (tx_dir, tz_dir) = (stick.0 - radial * rx, stick.1 - radial * rz);
            let t_len = tx_dir.hypot(tz_dir);
            let push = stick.0.hypot(stick.1).min(1.0);
            let tangent_clear = |dir: (f32, f32)| -> bool {
                let near = (at.0 + dir.0 * 2.5, at.1 + dir.1 * 2.5);
                let far = (at.0 + dir.0 * 5.0, at.1 + dir.1 * 5.0);
                !layout.in_wall(near.0, near.1, 0.65)
                    && layout.in_bounds(far)
                    && (behind_tower || !self.bot_behind_tower(p.team, tower, near))
            };
            if t_len > 0.15 {
                let cand = (tx_dir / t_len, tz_dir / t_len);
                let alt = (-cand.0, -cand.1);
                if tangent_clear(cand) {
                    input.stick = Stick { x: cand.0 * push, z: cand.1 * push };
                } else if tangent_clear(alt) {
                    input.stick = Stick { x: alt.0 * push, z: alt.1 * push };
                } else if !behind_tower {
                    input.stick = backoff_stick();
                } else {
                    input.stick = Stick { x: cand.0 * push, z: cand.1 * push };
                }
            } else {
                let (t1, t2) = ((-rz, rx), (rz, -rx));
                let goal = layout.huts[usize::from(p.team)];
                let (gx, gz) = (goal.0 - at.0, goal.1 - at.1);
                let d1 = t1.0 * gx + t1.1 * gz;
                let d2 = t2.0 * gx + t2.1 * gz;
                let c1 = tangent_clear(t1);
                let c2 = tangent_clear(t2);
                if !c1 && !c2 && !behind_tower {
                    input.stick = backoff_stick();
                    return input;
                }
                let slide = if c1 != c2 {
                    if c1 { t1 } else { t2 }
                } else if (d1 - d2).abs() > 1.0e-3 {
                    if d1 >= d2 { t1 } else { t2 }
                } else if t1.1.abs() > 1.0e-3 {
                    if t1.1 > 0.0 { t1 } else { t2 }
                } else if t1.0 * (-at.0) >= t2.0 * (-at.0) {
                    t1
                } else {
                    t2
                };
                input.stick = Stick { x: slide.0 * push, z: slide.1 * push };
            }
            return input;
        }
        // Outnumbered or hurt with an enemy close: fall back under the nearest
        // friendly tower and fight from there.
        let p = &self.players[index];
        let foe_radius = if self.short { 9.0 } else { 15.0 };
        let ally_radius = if self.short { 9.0 } else { 11.5 };
        let near_foe = |other: &Fighter| other.selected && other.respawn <= 0.0 && !other.busy
            && distance(other, p) < foe_radius;
        let near_ally = |other: &Fighter| other.selected && other.respawn <= 0.0 && !other.busy
            && distance(other, p) < ally_radius;
        let enemies = self.players.iter().enumerate().filter(|(other, enemy)|
            enemy.team != p.team && near_foe(enemy) && !self.hidden_from(index, *other)).count();
        let allies = self.players.iter().filter(|ally| ally.team == p.team && near_ally(ally)).count();
        let hurt = hp_ratio < 0.4 && (enemies > 0 || hunted > 0);
        // A Steady or Sharp bot well behind its opponent on health gives
        // ground instead of trading on.
        let tier = bot_tier(p.skill);
        let engaged = p.mind.engage.is_some() && p.mind.engage_until > self.time;
        // A Sharp bot goes by its reading of the fight instead.
        let behind_reach = if p.mind.retreat_until + 1.5 > self.time { 9.5 } else { 7.0 };
        let behind = tier == BotTier::Steady && !engaged && hp_ratio < 0.6
            && !self.crown_open(usize::from(p.team))
            && self.players.iter().enumerate().any(|(other, enemy)| enemy.team != p.team
                && enemy.in_play() && !self.hidden_from(index, other)
                && distance(enemy, p) < behind_reach
                && enemy.hp / enemy.stats().health > hp_ratio + BOT_TRADE_BEHIND);
        // In Rush's overtime nobody backs out of a fight: it is settled by
        // who is left standing.
        let home_crown = layout.crowns[usize::from(p.team)];
        let defending_crown = self.crown_under_attack(p.team)
            && (home_crown.0 - at.0).hypot(home_crown.1 - at.1) < 16.0;
        let outnumbered = if self.short { enemies > allies + 1 } else { enemies > allies };
        // A 2v1 gank immediately breaks an active 1v1 engage lock, and only yields to a true
        // instant 1-tap finish right in attack reach (never a chase).
        let instant_gank_finish = finishing_champ && matches!(
            input.arena_target,
            Some(ArenaTarget::Champion { seat: foe_seat }) if self.players.iter().any(|foe|
                foe.seat == foe_seat && foe.team != p.team && foe.in_play()
                && distance(p, foe) <= p.stats().range + 0.5
                && foe.hp / foe.stats().health.max(1.0) < 0.14
                && hp_ratio >= 0.45)
        );
        let suppress_retreat = if outnumbered && !self.short {
            instant_gank_finish
        } else {
            finishing_champ
        };
        let backing_off = input.pitch == 0.0 && !self.racing() && !defending_crown && !suppress_retreat
            && self.bot_keeps_retreating(index, hurt && (!engaged || outnumbered) || behind
                || outnumbered
                || (tier != BotTier::Easy && !engaged && self.bot_outmatched(index)));
        if backing_off && outnumbered && !self.short {
            self.players[index].mind.engage = None;
        }
        let p = &self.players[index];
        if backing_off {
            // Find nearest standing friendly tower at ANY distance on large maps (fixing the old
            // <18u cap that left overextended laners walking forward into ganks!), or fall back
            // toward the home Crown/hut if closer or no towers remain.
            let shelter = self.towers.iter().filter(|tower| tower.team == p.team && tower.hp > 0.0)
                .map(|tower| (tower.x, tower.z, (tower.x - at.0).hypot(tower.z - at.1)))
                .min_by(|a, b| a.2.total_cmp(&b.2));
            let crown_gap = (home_crown.0 - at.0).hypot(home_crown.1 - at.1);
            if let Some((tx, tz, gap)) = shelter.filter(|(_, _, gap)| !hurt && *gap <= crown_gap + 6.0) {
                if gap > 4.0 {
                    let path = layout.bot_path(p, (tx, tz));
                    let (dx, dz) = (path.0 - at.0, path.1 - at.1);
                    let step = dx.hypot(dz).max(0.01);
                    input.stick = Stick { x: dx / step, z: dz / step };
                    input.arena_target = None;
                } else if self.players.iter().enumerate().any(|(other, enemy)|
                    enemy.team != p.team && enemy.in_play()
                    && !self.hidden_from(index, other) && distance(enemy, p) < 11.5) {
                    let next = (at.0 + input.stick.x * 0.6, at.1 + input.stick.z * 0.6);
                    if (next.0 - tx).hypot(next.1 - tz) > 4.0 && gap > 0.01 {
                        let (rx, rz) = ((at.0 - tx) / gap, (at.1 - tz) / gap);
                        let radial = input.stick.x * rx + input.stick.z * rz;
                        if radial > 0.0 {
                            let (tx_dir, tz_dir) = (input.stick.x - radial * rx, input.stick.z - radial * rz);
                            let t_len = tx_dir.hypot(tz_dir);
                            input.stick = if t_len > 0.15 {
                                Stick { x: tx_dir / t_len * 0.6, z: tz_dir / t_len * 0.6 }
                            } else {
                                Stick::default()
                            };
                        }
                    }
                }
            } else {
                let target = if !hurt && crown_gap > 4.5 {
                    home_crown
                } else {
                    layout.huts[p.team as usize]
                };
                let path = layout.bot_path(p, target);
                let (dx, dz) = (path.0 - at.0, path.1 - at.1);
                let gap = dx.hypot(dz).max(0.01);
                if gap > 1.5 {
                    input.stick = Stick { x: dx / gap, z: dz / gap };
                    input.arena_target = None;
                }
            }
        }
        input
    }
}

/// How a bot buys at a difficulty: Easy stops after a few finished items,
/// Sharp picks its third item by what the enemy holds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BotBuying {
    pub finished_cap: usize,
    pub adaptive: bool,
    pub beacons: bool,
}
pub fn bot_buying(skill: f32) -> BotBuying {
    if skill < 0.5 {
        BotBuying { finished_cap: 3, adaptive: false, beacons: false }
    } else {
        BotBuying { finished_cap: INVENTORY_SLOTS, adaptive: skill >= 0.85, beacons: skill >= 0.55 }
    }
}
/// A bot goes home to shop with at least this much, so one trip buys more
/// than a single part.
const BOT_SHOP_MINIMUM: u16 = 450;
/// A pet id no pet has: aiming at it holds a bot's basic attack.
const BOT_NO_PET: u32 = u32::MAX;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BotPick {
    /// This attack lands the last hit.
    Finish,
    /// Hold the attack: a pet is about to come within one.
    Stand,
    Free,
}
/// How far off, in seconds, a bot's sense of when its hit will land can
/// be. Steady lands ~75-80% of last hits and Sharp ~90%+.
const BOT_STEADY_MISJUDGE: f32 = 0.14;
const BOT_SHARP_MISJUDGE: f32 = 0.0;
const BOT_TIMING_SLACK: f32 = 0.035;
/// A bot leaves the champion it picked for another in reach with less than
/// this share of the first one's health.
const BOT_FOCUS_SHARE: f32 = 0.75;
/// A Steady or Sharp bot spends its first ability on a wave when a pet is
/// this low so it secures last hits and shoves waves cleanly.
const BOT_ABILITY_FINISHES: f32 = 95.0;
/// How far a bot walks to a pet its wave is fighting.
const BOT_FARM_REACH: f32 = 10.0;

impl PetArena {
    /// The finished items and boots a bot is building, in order.
    fn bot_build_order(&self, index: usize) -> Vec<usize> {
        let p = &self.players[index];
        let build_pos = if self.duel() && p.position.is_none() {
            let [pri, sec] = champion_positions(p.champ);
            if pri == 2 { Some(sec) } else { Some(pri) }
        } else {
            p.position
        };
        let build = recommended_build(p.champ, build_pos);
        let mut core = build.core;
        if bot_buying(p.skill).adaptive {
            let enemy_items = |class: &str| self.players.iter().filter(|other| other.team != p.team)
                .flat_map(|other| other.items.iter()).filter(|slot| **slot > 0)
                .filter(|slot| ITEMS[usize::from(**slot) - 1].tier == ItemTier::Finished
                    && ITEMS[usize::from(**slot) - 1].class == class).count();
            let healer = self.players.iter().any(|other| other.team != p.team
                && matches!(other.champ, 4 | 8 | GLIMMERBELL | CHINCHIME | AXLBLOOM));
            let team_wound = self.players.iter().any(|other| other.team == p.team
                && (holds(&other.items, BITTERROOT) || other.position == Some(2)
                    && other.seat != p.seat));
            let wants_tank_swap = matches!(
                CHAMPION_STATS[p.champ % CHAMPIONS.len()].class,
                Class::Frontline | Class::Skirmisher | Class::Support | Class::Control
            );
            core[2] = if healer && !team_wound && p.position.is_none_or(|seat| seat == 2) {
                BITTERROOT
            } else if wants_tank_swap && enemy_items("Attack") > enemy_items("Spell") { STONEHIDE_PLATE }
                else if wants_tank_swap && enemy_items("Spell") > enemy_items("Attack") { SPELLBREAK_SHROUD }
                else { core[2] };
            if core[..2].contains(&core[2]) || core[3..].contains(&core[2]) {
                core[2] = build.core[2];
            }
        }
        vec![core[0], core[1], build.boots, core[2], core[3], core[4]]
    }
    /// What the bot is working toward: the first piece of its build it
    /// does not hold.
    fn bot_target(&self, index: usize) -> Option<usize> {
        let p = &self.players[index];
        let cap = bot_buying(p.skill).finished_cap;
        self.bot_build_order(index).into_iter().find(|item| !holds(&p.items, *item))
            .filter(|item| ITEMS[*item].tier != ItemTier::Finished
                || finished_count(&p.items) < cap)
    }
    /// The mid-tier part of an item, when it has one that is not held yet.
    fn bot_missing_mid(&self, index: usize, target: usize) -> Option<usize> {
        let held = &self.players[index].items;
        ITEMS[target].builds_from.iter().copied()
            .find(|part| ITEMS[*part].tier == ItemTier::Mid && !holds(held, *part))
    }
    /// The price of the bot's next step: the mid-tier item on the way to
    /// its target, or the target once that is held.
    fn bot_step_price(&self, index: usize) -> Option<u16> {
        let target = self.bot_target(index)?;
        let held = &self.players[index].items;
        let step = self.bot_missing_mid(index, target).unwrap_or(target);
        Some(item_remaining_cost(step, held))
    }
    /// Whether a bot should go home to buy: it holds the price of its next
    /// step and its wave is past the middle of the lane, or it is carrying
    /// twice that.
    pub(super) fn bot_wants_shop(&self, index: usize) -> bool {
        let p = &self.players[index];
        if !self.bot_shop_on { return false; }
        let Some(price) = self.bot_step_price(index) else { return false };
        let price = price.max(BOT_SHOP_MINIMUM);
        if p.gold < price { return false; }
        let layout = self.layout();
        let lane = if self.short { Some(SHORT_LANE) } else { p.position.and_then(position_lane) };
        let wave_forward = lane.is_none_or(|lane| self.minions.iter().any(|m| m.team == p.team
            && m.lane == lane && m.hp > 0.0 && layout.team_progress(p.team, (m.x, m.z)) > 0.0));
        wave_forward || p.gold >= price.saturating_mul(2)
    }
    fn bot_buy_one(&mut self, index: usize, events: &mut Vec<Value>) -> bool {
        let Some(target) = self.bot_target(index) else {
            let p = &self.players[index];
            if p.elixir_left <= 10.0 && p.gold >= ITEMS[ELIXIR_FURY].cost {
                let elixir = match CHAMPION_STATS[p.champ % CHAMPIONS.len()].class {
                    Class::Frontline => ELIXIR_IRON,
                    Class::Control | Class::Support => ELIXIR_SORCERY,
                    _ => {
                        if CHAMPION_STATS[p.champ % CHAMPIONS.len()].damage_mix == DamageMix::Magic {
                            ELIXIR_SORCERY
                        } else {
                            ELIXIR_FURY
                        }
                    }
                };
                return self.buy(index, elixir, events);
            }
            return false;
        };
        let p = &self.players[index];
        let plan = purchase_plan(target, &p.items);
        if p.gold >= plan.cost
            && matches!(self.buy_block_for(index, target), Some(BuyBlock::Room | BuyBlock::Flex))
        {
            // Out of room for the last pieces: flasks/vials go first, then starter, then spare beacon if bag full.
            let room_only = self.buy_block_for(index, target) == Some(BuyBlock::Room);
            let spare = p.items.iter().position(|slot| {
                usize::from(*slot) == FLASK + 1 || usize::from(*slot) == MANA_VIAL + 1
            })
                .or_else(|| p.items.iter().position(|slot| *slot > 0
                    && ITEMS[usize::from(*slot) - 1].tier == ItemTier::Starter))
                .or_else(|| room_only.then(|| p.items.iter().position(|slot| {
                    usize::from(*slot) == SIGHT_BEACON + 1
                })).flatten());
            return spare.is_some_and(|slot| self.sell(index, slot, events));
        }
        if self.buy(index, target, events) { return true; }
        let mid = self.bot_missing_mid(index, target);
        if mid.is_some_and(|mid| self.buy(index, mid, events)) { return true; }
        let p = &self.players[index];
        let booted = p.items.iter().any(|slot| *slot > 0
            && ITEMS[usize::from(*slot) - 1].tier == ItemTier::Boots);
        let underway = p.items.iter().any(|slot| *slot > 0
            && matches!(ITEMS[usize::from(*slot) - 1].tier, ItemTier::Mid | ItemTier::Finished));
        if !booted && underway && self.buy(index, TRAIL_BOOTS, events) { return true; }
        let parts = mid.map(|mid| ITEMS[mid].builds_from).unwrap_or(&[]).iter()
            .chain(ITEMS[target].builds_from.iter()).copied()
            .filter(|part| matches!(ITEMS[*part].tier, ItemTier::Component | ItemTier::Boots))
            .collect::<Vec<_>>();
        for part in parts {
            // A part already held for this step is not bought twice over.
            let held = self.players[index].items.iter()
                .filter(|slot| usize::from(**slot) == part + 1).count();
            let wanted = mid.map(|mid| ITEMS[mid].builds_from).unwrap_or(&[]).iter()
                .chain(ITEMS[target].builds_from.iter()).filter(|other| **other == part).count();
            let free = self.players[index].items.iter().filter(|slot| **slot == 0).count();
            if held < wanted && free > 1 && self.buy(index, part, events) { return true; }
        }
        let p = &self.players[index];
        let free = p.items.iter().filter(|slot| **slot == 0).count();
        if self.time >= DRAFT + 90.0 && !self.short && bot_buying(p.skill).beacons
            && p.beacon_charges == 0 && (holds(&p.items, SIGHT_BEACON) || free > 1)
            && self.buy(index, SIGHT_BEACON, events)
        {
            return true;
        }
        let p = &self.players[index];
        p.flasks < 2 && finished_count(&p.items) < 2
            && (holds(&p.items, FLASK) || p.items.iter().filter(|slot| **slot == 0).count() > 2)
            && self.buy(index, FLASK, events)
    }
    /// Bots, and seats a bot is minding, shop at the fountain and use what
    /// they carry.
    pub(super) fn bot_shopping(&mut self, events: &mut Vec<Value>) {
        if self.time < DRAFT + MATCH_HOLD || !self.bot_shop_on { return; }
        let now = self.time;
        let mut planned_spells: Vec<(usize, u8, f32, f32)> = Vec::new();
        for index in 0..self.players.len() {
            let p = &self.players[index];
            if !(p.is_bot || now - p.minded_at < 0.5) { continue; }
            let knocked_out = p.selected && p.respawn > 0.0 && !p.busy;
            if !knocked_out && !p.in_play() { continue; }
            if !p.shopped && p.at_fountain { self.give_start(index, events); }
            if knocked_out || self.players[index].at_fountain {
                for _ in 0..8 {
                    if !self.bot_buy_one(index, events) { break; }
                }
                self.players[index].undo = None;
                continue;
            }
            let p = &self.players[index];
            let stats = p.stats();
            let (hp, mana) = (p.hp / stats.health, p.mana / stats.mana);
            let at = (p.runner.x, p.runner.z);
            let team = p.team;
            let nearest = self.players.iter().filter(|other| other.team != team && other.in_play())
                .map(|other| (other.runner.x - at.0).hypot(other.runner.z - at.1))
                .fold(f32::MAX, f32::min);
            let enemy_near = |reach: f32| nearest < reach;
            if p.flasks > 0 && (hp < 0.55 || (hp < 0.68 && enemy_near(9.5)) || mana < 0.2) {
                self.use_flask(index, events);
            }
            let p = &self.players[index];
            if p.mana_vials > 0 && mana < 0.35 {
                self.use_mana_vial(index, events);
            }
            let ally_near = |reach: f32| self.players.iter().enumerate()
                .any(|(other_i, other)| other_i != index && other.team == team
                    && other.in_play()
                    && (other.runner.x - at.0).hypot(other.runner.z - at.1) < reach);
            let nearest_enemy_yaw = self.players.iter()
                .filter(|other| other.team != team && other.in_play())
                .min_by(|a, b| {
                    let da = (a.runner.x - at.0).hypot(a.runner.z - at.1);
                    let db = (b.runner.x - at.0).hypot(b.runner.z - at.1);
                    da.total_cmp(&db)
                })
                .map(|other| (other.runner.x - at.0).atan2(other.runner.z - at.1));
            for slot in 0..INVENTORY_SLOTS {
                let p = &self.players[index];
                let raw = p.items[slot];
                if raw == 0 || p.item_cds[slot] > 0.0 { continue; }
                let item = usize::from(raw) - 1;
                if !ITEMS[item].active() { continue; }
                let on_cd = p.cooldown[..3].iter().filter(|cd| **cd > 0.5).count();
                let wanted = match ITEMS[item].effect {
                    Some(ItemEffect::AmberShell) => hp < 0.42 && enemy_near(8.0),
                    Some(ItemEffect::WindCharm) => enemy_near(9.5),
                    Some(ItemEffect::ChronoLocket) => enemy_near(9.5) && (on_cd >= 2 || mana < 0.6),
                    Some(ItemEffect::TitansHearth) => enemy_near(6.0) && (hp < 0.75 || ally_near(6.0)),
                    Some(ItemEffect::SunbellLantern) => enemy_near(8.0) && (ally_near(7.0) || hp < 0.8),
                    Some(ItemEffect::Frostbreak) => p.effects.cannot_move() || p.effects.cannot_cast()
                        || (p.effects.slow() >= 0.25 && enemy_near(7.5)),
                    Some(ItemEffect::GaleStep) => enemy_near(9.0) && hp > 0.35,
                    Some(ItemEffect::MirrorAegis) => enemy_near(8.5) && hp < 0.75,
                    Some(ItemEffect::RimeSiphon) => enemy_near(RIME_SIPHON_RANGE - 0.5),
                    _ => false,
                };
                if wanted {
                    let yaw = nearest_enemy_yaw.unwrap_or(p.facing);
                    self.use_active_slot(index, slot, yaw, 0.0, events);
                    break;
                }
            }
            for (slot, yaw, reach) in self.plan_bot_spells(index) {
                planned_spells.push((index, slot, yaw, reach));
            }
            let p = &self.players[index];
            if bot_buying(p.skill).beacons && p.beacon_charges > 0 && !p.effects.cannot_cast() {
                let lit = |spot: (f32, f32)| self.beacons.iter().any(|beacon| beacon.team == team
                    && (beacon.x - spot.0).hypot(beacon.z - spot.1) < 6.0);
                let layout = self.layout();
                let pile = layout.brush.iter().copied().find(|pile|
                    (pile.0 - at.0).hypot(pile.1 - at.1) < BEACON_REACH && !lit(*pile));
                // A laner with both charges watches the side of the lane the
                // pond is on.
                let flank = if layout.kind.is_yule_valley() {
                    (p.beacon_charges >= BEACON_MAX_CHARGES
                        && layout.team_progress(team, at) > -6.0
                        && (0..layout.lane_count)
                            .map(|lane| layout.lane_distance(lane, at))
                            .fold(f32::INFINITY, f32::min) < 5.0)
                        .then(|| {
                            let d = at.0.hypot(at.1).max(1.0);
                            let step = BEACON_REACH - 0.5;
                            (at.0 - at.0 / d * step, at.1 - at.1 / d * step)
                        })
                        .filter(|spot| !lit(*spot))
                } else {
                    let forward = if team == 0 { 1.0 } else { -1.0 };
                    (p.beacon_charges >= BEACON_MAX_CHARGES && at.0 * forward > -6.0
                        && at.1.abs() > layout.boards_z.1 + 3.0)
                        .then(|| (at.0, at.1 - at.1.signum() * (BEACON_REACH - 0.5)))
                        .filter(|spot| !lit(*spot))
                };
                if let Some(spot) = pile.or(flank) {
                    self.place_beacon(index, spot.0, spot.1, events);
                }
            }
        }
        // Apply planned Rift Spells after all bots evaluated the same snapshot,
        // eliminating Blue-vs-Red index order bias (e.g. simultaneous Mute/Scorch).
        for (index, slot, yaw, reach) in planned_spells {
            self.cast_planned_spell(index, slot, yaw, reach, events);
        }
    }
}
