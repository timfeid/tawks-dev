//! How a bot plays each champion's kit: which ability it uses on whom,
//! and where it aims it. One ability a tick, since a tick has one aim.
use super::*;

/// The least of the attack timer an attack reset has to save before a Sharp
/// bot spends one on it.
const BOT_WEAVE_SAVES: f32 = 0.25;

/// What a bot casts this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
struct BotCast {
    slot: usize,
    yaw: f32,
    reach: f32,
}

impl PetArena {
    fn bot_ready(&self, index: usize, slot: usize) -> bool {
        self.cast_block(index, slot).is_none()
    }
    /// Duskquill on a camp: Pluck once the quills in its creatures would
    /// finish one, or there are four of them to pull.
    fn bot_pluck_camp(&self, index: usize) -> bool {
        let p = &self.players[index];
        if p.champ != DUSKQUILL || !self.bot_ready(index, 1) { return false; }
        let reach = ability_spec(DUSKQUILL, 1).range;
        let per = quill_damage(p.ranks[1].max(1), &p.stats());
        let quilled = self.pet_quills.iter().filter(|row| row.seat == p.seat)
            .filter_map(|row| self.minions.iter().find(|m| m.id == row.id && m.hp > 0.0
                && m.camp.is_some()
                && (m.x - p.runner.x).hypot(m.z - p.runner.z) <= reach)
                .map(|m| (m, row.count)))
            .collect::<Vec<_>>();
        let share = self.camp_damage_share(index);
        quilled.iter().map(|(_, count)| count).sum::<f32>() >= 4.0
            || quilled.iter().any(|(m, count)| per * count * share >= m.hp)
    }
    fn bot_aim(&self, index: usize, slot: usize, at: (f32, f32)) -> BotCast {
        let p = &self.players[index];
        let (dx, dz) = (at.0 - p.runner.x, at.1 - p.runner.z);
        BotCast { slot, yaw: dx.atan2(dz), reach: dx.hypot(dz).max(0.05) }
    }
    /// Aimed straight away from a point, as far as the ability goes.
    fn bot_aim_away(&self, index: usize, slot: usize, from: (f32, f32)) -> BotCast {
        let p = &self.players[index];
        let (dx, dz) = (p.runner.x - from.0, p.runner.z - from.1);
        BotCast { slot, yaw: dx.atan2(dz), reach: aimed_range(p.champ, slot) }
    }
    fn bot_enemies_near(&self, index: usize, at: (f32, f32), radius: f32) -> usize {
        let team = self.players[index].team;
        self.players.iter().enumerate().filter(|(other, p)| p.team != team && p.in_play()
            && !self.hidden_from(index, *other)
            && (p.runner.x - at.0).hypot(p.runner.z - at.1) < radius).count()
    }
    /// The ally a heal, shield or guard should go to: within `range`,
    /// preferring the one with the least health, and only one that needs it.
    fn bot_ally_in_need(&self, index: usize, range: f32, below: f32, attacked: bool)
        -> Option<usize> {
        let p = &self.players[index];
        let layout = self.layout();
        self.players.iter().enumerate()
            .filter(|(_, ally)| ally.team == p.team && ally.in_play()
                && distance(p, ally) <= range
                && layout.line_clear((p.runner.x, p.runner.z), (ally.runner.x, ally.runner.z)))
            .filter(|(_, ally)| ally.hp < ally.stats().health * below
                && (!attacked || self.time - ally.hurt_at < 1.5))
            .min_by(|a, b| (a.1.hp / a.1.stats().health)
                .total_cmp(&(b.1.hp / b.1.stats().health)))
            .map(|(ally, _)| ally)
    }
    /// What a support does for its team whether or not it is in a fight.
    fn bot_support(&self, index: usize) -> Option<BotCast> {
        let p = &self.players[index];
        let at = |other: usize| (self.players[other].runner.x, self.players[other].runner.z);
        match p.champ {
            4 => {
                if self.bot_ready(index, 3) {
                    if let Some(ally) = self.bot_ally_in_need(index, aimed_range(4, 3), 0.62, true) {
                        let aat = at(ally);
                        let hurt = self.players.iter().filter(|other| other.team == p.team
                            && other.in_play()
                            && (other.runner.x - aat.0).hypot(other.runner.z - aat.1) < 4.5
                            && other.hp < other.stats().health * 0.72).count();
                        if hurt >= 2 || self.players[ally].hp < self.players[ally].stats().health * 0.42 {
                            return Some(self.bot_aim(index, 3, aat));
                        }
                    }
                }
                if self.bot_ready(index, 1) {
                    let range = aimed_range(4, 1);
                    if let Some(ally) = self.bot_ally_in_need(index, range, 0.85, false) {
                        return Some(self.bot_aim(index, 1, at(ally)));
                    }
                }
                None
            }
            8 => {
                let ally = self.bot_ready(index, 1)
                    .then(|| self.bot_ally_in_need(index, aimed_range(8, 1), 0.9, true))??;
                Some(self.bot_aim(index, 1, at(ally)))
            }
            HOOKBILL => {
                // Rescue a critically hurt ally with E (Sea Buoy hook), or peel with W (Anchor Yank stun-pull).
                if self.bot_ready(index, 2) {
                    if let Some(ally) = self.bot_ally_in_need(index, aimed_range(HOOKBILL, 2), 0.48, false) {
                        return Some(self.bot_aim(index, 2, at(ally)));
                    }
                }
                self.bot_beak_peel(index)
            }
            GLIMMERBELL => {
                if self.bot_ready(index, 3) {
                    let hurt = self.players.iter().filter(|ally| ally.team == p.team
                        && ally.in_play() && distance(p, ally) < 4.4
                        && ally.hp < ally.stats().health * 0.60
                        && self.time - ally.hurt_at < 3.0).count();
                    if hurt >= 2 { return Some(self.bot_aim(index, 3, at(index))); }
                }
                if self.bot_ready(index, 2) {
                    if let Some(ally) = self.bot_ally_in_need(index, aimed_range(GLIMMERBELL, 2),
                        0.70, false) {
                        return Some(self.bot_aim(index, 2, at(ally)));
                    }
                }
                if self.bot_ready(index, 1) {
                    if let Some(ally) = self.bot_ally_in_need(index, aimed_range(GLIMMERBELL, 1),
                        0.85, false) {
                        return Some(self.bot_aim(index, 1, at(ally)));
                    }
                }
                None
            }
            SOOTWHISKER => {
                if self.bot_ready(index, 3) {
                    let hurt = self.players.iter().filter(|ally| ally.team == p.team
                        && ally.in_play() && distance(p, ally) < 4.5
                        && ally.hp < ally.stats().health * 0.55
                        && self.time - ally.hurt_at < 3.0).count();
                    if hurt >= 2 { return Some(self.bot_aim(index, 3, at(index))); }
                }
                None
            }
            BOREALIS => {
                if self.bot_ready(index, 3) {
                    let hurt = self.players.iter().filter(|ally| ally.team == p.team
                        && ally.in_play() && distance(p, ally) < 5.2
                        && ally.hp < ally.stats().health * 0.65
                        && self.time - ally.hurt_at < 3.0).count();
                    if hurt >= 2 { return Some(self.bot_aim(index, 3, at(index))); }
                }
                if self.bot_ready(index, 1) {
                    if let Some(ally) = self.bot_ally_in_need(index, aimed_range(BOREALIS, 1),
                        0.85, true) {
                        return Some(self.bot_aim(index, 1, at(ally)));
                    }
                }
                None
            }
            NIGHTLYNX => {
                if self.bot_ready(index, 1) {
                    if let Some(ally) = self.bot_ally_in_need(index, aimed_range(NIGHTLYNX, 1),
                        0.65, true).filter(|&a| a != index) {
                        if distance(p, &self.players[ally]) > 1.5
                            || self.players[ally].hp < self.players[ally].stats().health * 0.55 {
                            return Some(self.bot_aim(index, 1, at(ally)));
                        }
                    }
                }
                None
            }
            RIMEBULL => {
                if self.bot_ready(index, 1) {
                    let hurt_ally = self.players.iter().any(|ally| ally.team == p.team
                        && ally.seat != p.seat && ally.in_play()
                        && distance(p, ally) <= 5.5
                        && ally.hp < ally.stats().health * 0.72
                        && self.time - ally.hurt_at < 3.0);
                    if hurt_ally {
                        return Some(self.bot_aim(index, 1, at(index)));
                    }
                }
                if self.bot_ready(index, 3) {
                    if let Some(foe) = self.players.iter().enumerate()
                        .filter(|(_, e)| e.team != p.team && e.in_play()
                            && distance(p, e) < aimed_range(RIMEBULL, 3) - 1.0)
                        .min_by(|a, b| distance(p, a.1).total_cmp(&distance(p, b.1)))
                        .map(|(i, _)| i)
                    {
                        let cluster = self.players.iter().filter(|e| e.team != p.team
                            && e.in_play() && distance(&self.players[foe], e) <= 4.5).count();
                        if cluster >= 2 {
                            return Some(self.bot_aim(index, 3, at(foe)));
                        }
                    }
                }
                None
            }
            CHINCHIME => {
                if self.bot_ready(index, 3) {
                    let hurt = self.players.iter().filter(|ally| ally.team == p.team
                        && ally.in_play() && distance(p, ally) < 4.5
                        && ally.hp < ally.stats().health * 0.65
                        && self.time - ally.hurt_at < 3.0).count();
                    if hurt >= 2 { return Some(self.bot_aim(index, 3, at(index))); }
                }
                if self.bot_ready(index, 1) {
                    if let Some(ally) = self.bot_ally_in_need(index, aimed_range(CHINCHIME, 1),
                        0.80, false) {
                        return Some(self.bot_aim(index, 1, at(ally)));
                    }
                }
                None
            }
            AXLBLOOM => {
                if self.bot_ready(index, 3) {
                    if let Some(ally) = self.bot_ally_in_need(index, aimed_range(AXLBLOOM, 3).max(5.0),
                        0.56, true) {
                        return Some(self.bot_aim(index, 3, at(ally)));
                    }
                    let hurt = self.players.iter().filter(|ally| ally.team == p.team
                        && ally.in_play() && distance(p, ally) < 4.5
                        && ally.hp < ally.stats().health * 0.50
                        && self.time - ally.hurt_at < 2.5).count();
                    if hurt >= 2 { return Some(self.bot_aim(index, 3, at(index))); }
                }
                if self.bot_ready(index, 1) {
                    if let Some(ally) = self.bot_ally_in_need(index, aimed_range(AXLBLOOM, 1),
                        0.80, false) {
                        return Some(self.bot_aim(index, 1, at(ally)));
                    }
                }
                None
            }
            _ => None,
        }
    }
    /// Beak Slam to peel: an enemy champion in reach of the slam that is on
    /// a hurt ally, or on Hookbill himself, and is not already held.
    fn bot_beak_peel(&self, index: usize) -> Option<BotCast> {
        if !self.bot_ready(index, 2) { return None; }
        let p = &self.players[index];
        let reach = aimed_range(HOOKBILL, 2) - 0.3;
        let hurt = |ally: &Fighter| ally.hp < ally.stats().health * 0.7
            && self.time - ally.hurt_at < 1.5;
        let foe = self.players.iter().enumerate()
            .filter(|(other, enemy)| enemy.team != p.team && enemy.in_play()
                && !self.hidden_from(index, *other) && distance(p, enemy) <= reach
                && enemy.effects.held() < 0.2
                && self.layout().line_clear((p.runner.x, p.runner.z),
                    (enemy.runner.x, enemy.runner.z))
                && self.players.iter().any(|ally| ally.team == p.team && ally.in_play()
                    && hurt(ally) && distance(ally, enemy) < 3.0))
            .min_by(|a, b| distance(p, a.1).total_cmp(&distance(p, b.1)))
            .map(|(other, _)| other)?;
        Some(self.bot_aim(index, 2, (self.players[foe].runner.x, self.players[foe].runner.z)))
    }
    /// Bobber Toss through an ally who is being hurt, or through Hookbill's
    /// own spot when he is the one in trouble. Easy and Steady throw at where
    /// the ally stands, off by their aim error. Sharp takes the line, through
    /// an ally or between two, that passes the most allies, and leads a
    /// moving ally to where it will be between the two passes so the float
    /// catches it both ways.
    fn bot_bobber(&self, index: usize) -> Option<BotCast> {
        if !self.bot_ready(index, 1) { return None; }
        let p = &self.players[index];
        let spec = ability_spec(HOOKBILL, 1);
        let Shape::Toss { width, speed } = spec.shape else { return None };
        let me = (p.runner.x, p.runner.z);
        let tier = bot_tier(p.skill);
        let needy = self.bot_ally_in_need(index, spec.range, 0.8, true);
        let alone = p.hp < p.stats().health * 0.6 && self.time - p.hurt_at < 1.5;
        let allies = self.players.iter().enumerate()
            .filter(|(other, ally)| *other != index && ally.team == p.team && ally.in_play()
                && distance(p, ally) <= spec.range
                && self.layout().line_clear(me, (ally.runner.x, ally.runner.z)))
            .map(|(other, _)| other).collect::<Vec<_>>();
        let target = match needy {
            Some(ally) if ally != index => ally,
            _ if alone => match allies.iter().min_by(|a, b|
                distance(p, &self.players[**a]).total_cmp(&distance(p, &self.players[**b]))) {
                Some(&ally) => ally,
                None => return Some(BotCast { slot: 1, yaw: p.facing, reach: spec.range }),
            },
            _ => return None,
        };
        let at = |other: usize| (self.players[other].runner.x, self.players[other].runner.z);
        if tier != BotTier::Sharp {
            let mut cast = self.bot_aim(index, 1, at(target));
            let salt = 0x51 + ((self.players[target].slot as u64) << 8);
            cast.yaw += (self.bot_noise(index, salt, 0.6) * 2.0 - 1.0)
                * BOT_AIM_ERROR[tier_row(p.skill)] * if p.team == 0 { 1.0 } else { -1.0 };
            return Some(cast);
        }
        let between = spec.cast_time + spec.range / speed;
        let ahead = |other: usize| {
            let ally = &self.players[other];
            (ally.runner.x + ally.runner.vx * between, ally.runner.z + ally.runner.vz * between)
        };
        let reach = width * 0.5 + 0.45;
        let passes = |aim: (f32, f32), point: (f32, f32)| {
            let (dx, dz) = (aim.0 - me.0, aim.1 - me.1);
            let gap = dx.hypot(dz).max(0.01);
            let end = (me.0 + dx / gap * spec.range, me.1 + dz / gap * spec.range);
            gap_to_segment(me, end, point) < reach
        };
        let weight = |other: usize| if Some(other) == needy || other == target { 2 } else { 1 };
        let toward = ahead(target);
        allies.iter().flat_map(|&other| {
                let there = ahead(other);
                [there, ((there.0 + toward.0) * 0.5, (there.1 + toward.1) * 0.5)]
            })
            .filter(|&aim| passes(aim, ahead(target)) && passes(aim, at(target)))
            .map(|aim| (aim, allies.iter().filter(|&&other| passes(aim, ahead(other)))
                .map(|&other| weight(other)).sum::<u32>()))
            .max_by_key(|(_, score)| *score)
            .map(|(aim, _)| self.bot_aim(index, 1, aim))
            .or_else(|| Some(self.bot_aim(index, 1, at(target))))
    }
    /// An ally's damaging ultimate is ready and that ally is a step short
    /// of reaching `foe` with it.
    fn bot_ally_ultimate_near(&self, index: usize, foe: usize) -> bool {
        let p = &self.players[index];
        let enemy = &self.players[foe];
        self.players.iter().enumerate().any(|(other, ally)| other != index && ally.team == p.team
            && ally.in_play() && self.bot_ready(other, 3) && {
                let spec = ability_spec(ally.champ, 3);
                let gap = distance(ally, enemy);
                spec.shape.area() && spec.damage[0] >= 100.0
                    && gap > spec.range + 1.0 && gap < spec.range + 4.5
            })
    }
    /// A Sharp Flintfinch about to hit a tower perches just outside its
    /// reach, where the perch's range lets it shoot the tower unanswered.
    fn bot_roost_site(&self, index: usize, input: &Input) -> bool {
        let p = &self.players[index];
        let Some(ArenaTarget::Tower { index: tower }) = input.arena_target else { return false };
        let Some(tower) = self.towers.get(usize::from(tower)) else { return false };
        let gap = (tower.x - p.runner.x).hypot(tower.z - p.runner.z);
        p.champ == FLINTFINCH && bot_tier(p.skill) == BotTier::Sharp && tower.hp > 0.0
            && tower.team != p.team && gap > TOWER_RANGE + 0.15 && gap < ROOST_RANGE - 0.25
            && (p.kit.roost > 0.0 || self.bot_ready(index, 3))
            && self.bot_enemies_near(index, (p.runner.x, p.runner.z), ROOST_RANGE + 3.0) == 0
            && self.minions.iter().any(|m| m.team == p.team && m.hp > 0.0
                && (m.x - tower.x).hypot(m.z - tower.z) < TOWER_RANGE)
    }
    /// A Sharp bot weaves an attack reset in right after a basic attack has
    /// landed, while the attack timer still has the most left to save.
    fn bot_weaves(&self, index: usize, foe: usize) -> bool {
        let p = &self.players[index];
        let min_save = (p.stats().attack_interval() * 0.45).max(BOT_WEAVE_SAVES);
        bot_tier(p.skill) == BotTier::Sharp && self.bot_does(BOT_WEAVES_RESETS)
            && p.auto_windup <= 0.0 && p.auto_cd > min_save
            && distance(p, &self.players[foe]) < self.attack_range(index)
            && !self.skillshots.iter().any(|shot| shot.owner == index && shot.slot == 4)
    }
    /// A point `step` to one side of the line to `foe`: a sidestep that
    /// keeps the bot about as far from it.
    fn bot_beside(&self, index: usize, foe: usize, step: f32) -> (f32, f32) {
        let p = &self.players[index];
        let enemy = &self.players[foe];
        let (dx, dz) = (enemy.runner.x - p.runner.x, enemy.runner.z - p.runner.z);
        let gap = dx.hypot(dz).max(0.01);
        let side = (if self.bot_noise(index, 0x5eed, 2.0) < 0.5 { 1.0 } else { -1.0 })
            * if p.team == 0 { 1.0 } else { -1.0 };
        (p.runner.x - dz / gap * step * side, p.runner.z + dx / gap * step * side)
    }
    /// Aim an AoE circle/zone at the centroid of clustered enemies around `foe`
    /// for Steady and Sharp bots, falling back to `bot_aim_point` when solo.
    fn bot_aoe_aim(&self, index: usize, slot: usize, foe: usize, radius: f32) -> BotCast {
        let p = &self.players[index];
        let tier = bot_tier(p.skill);
        if tier != BotTier::Easy {
            let enemy = &self.players[foe];
            let there = (enemy.runner.x, enemy.runner.z);
            let max_reach = active_ability_spec(p.champ, p.kit.feral, slot).range;
            let (mut sx, mut sz, mut count) = (0.0f32, 0.0f32, 0u32);
            for (other, e) in self.players.iter().enumerate() {
                if e.team != p.team && e.in_play() && !e.effects.untouchable()
                    && !self.hidden_from(index, other)
                    && (e.runner.x - there.0).hypot(e.runner.z - there.1) <= radius * 1.45 {
                    sx += e.runner.x;
                    sz += e.runner.z;
                    count += 1;
                }
            }
            if count >= 2 {
                let (cx, cz) = (sx / count as f32, sz / count as f32);
                let (dx, dz) = (cx - p.runner.x, cz - p.runner.z);
                let dist = dx.hypot(dz).max(0.05);
                return BotCast { slot, yaw: dx.atan2(dz), reach: dist.min(max_reach) };
            }
        }
        let (point, error) = self.bot_aim_point(index, slot, foe);
        let mut cast = self.bot_aim(index, slot, point);
        cast.yaw += error;
        cast
    }
    /// Defensive self-save (shield/heal/escape dash) while a Steady or Sharp bot is
    /// retreating at low health with no champion target selected.
    fn bot_escape_or_save(&self, index: usize) -> Option<BotCast> {
        let p = &self.players[index];
        if bot_tier(p.skill) == BotTier::Easy { return None; }
        let health = p.hp / p.stats().health.max(1.0);
        let hurt = self.time - p.hurt_at < 2.2;
        let me = (p.runner.x, p.runner.z);
        let threat = self.players.iter().enumerate()
            .filter(|(other, e)| e.team != p.team && e.in_play() && !self.hidden_from(index, *other))
            .map(|(other, e)| (other, distance(p, e), (e.runner.x, e.runner.z)))
            .filter(|(_, d, _)| *d < 8.5)
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let (_, gap, from) = threat;
        // Trigger defensively when hurt/low OR when a pursuer closes right on top of us!
        if health >= 0.72 && (!hurt || gap > 5.8) { return None; }
        let ready = |slot: usize| self.bot_ready(index, slot);
        let layout = self.layout();
        let clear = layout.sight_clear(me, from);
        let specific = match p.champ {
            // Self-shields & self-heals on W (slot 1)
            3 | 4 | GLIMMERBELL | CINDERCLAW | RUMBLEHORN | BOREALIS
            | IRONPAW | RIMEBULL | GRITFANG | KETTLESHELL | HONEYGRIT | FLICKERFANG
            | PUFFGUARD | BUNKERCRAB | TUSKRAM | CHINCHIME | AXLBLOOM if ready(1) => {
                Some(self.bot_aim(index, 1, me))
            }
            // Escape dashes away from closest pursuer on E (slot 2)
            0 | 5 | DUSKQUILL | KESTREL | SOOTBARREL | GLASSVEIL | LOOMMOTH | QUIRKYBILL if ready(2) => {
                Some(self.bot_aim_away(index, 2, from))
            }
            // Shadepaw W escape shadow away from pursuer
            1 if ready(1) && health < 0.55 => {
                Some(self.bot_aim_away(index, 1, from))
            }
            NIGHTLYNX if ready(1) => {
                let range1 = aimed_range(NIGHTLYNX, 1);
                let my_gap = (me.0 - from.0).hypot(me.1 - from.1);
                let ally_pos = self.players.iter().enumerate()
                    .filter(|(i, ally)| *i != index && ally.team == p.team && ally.in_play())
                    .map(|(_, ally)| (ally.runner.x, ally.runner.z));
                let minion_pos = self.minions.iter()
                    .filter(|m| m.team == p.team && m.hp > 0.0)
                    .map(|m| (m.x, m.z));
                ally_pos.chain(minion_pos)
                    .filter(|&(ax, az)| (ax - me.0).hypot(az - me.1) <= range1
                        && (ax - from.0).hypot(az - from.1) > my_gap + 1.0)
                    .max_by(|a, b| (a.0 - from.0).hypot(a.1 - from.1)
                        .total_cmp(&(b.0 - from.0).hypot(b.1 - from.1)))
                    .map(|escape| self.bot_aim(index, 1, escape))
            }
            _ => None,
        };
        if specific.is_some() {
            return specific;
        }
        // Generic self-peel & kiting: cast ready CC (stun/root/knockback/slow/silence) or
        // quick ranged poke back at a chasing diver so retreating bots fight back instead of
        // jogging away silently!
        if clear {
            for slot in [1usize, 2, 0] {
                if !ready(slot) { continue; }
                let spec = active_ability_spec(p.champ, p.kit.feral, slot);
                if spec.control.is_some() && spec.dash <= 0.0 {
                    let reach = aimed_range(p.champ, slot).max(spec.blast);
                    if gap <= reach - 0.25 {
                        return Some(self.bot_aim(index, slot, from));
                    }
                }
            }
            if ready(0) && gap <= aimed_range(p.champ, 0) - 0.3 {
                let spec = active_ability_spec(p.champ, p.kit.feral, 0);
                if spec.dash <= 0.0 && spec.damage[0] > 0.0 {
                    return Some(self.bot_aim(index, 0, from));
                }
            }
        }
        None
    }
    /// The ability a bot uses on an enemy champion it is fighting.
    fn bot_combo(&self, index: usize, foe: usize) -> Option<BotCast> {
        let p = &self.players[index];
        let enemy = &self.players[foe];
        let me = (p.runner.x, p.runner.z);
        let there = (enemy.runner.x, enemy.runner.z);
        let gap = distance(p, enemy);
        let clear = self.layout().line_clear(me, there);
        let health = p.hp / p.stats().health;
        let foe_health = enemy.hp / enemy.stats().health;
        let held = enemy.effects.held().max(enemy.effects.left(EffectKind::Root));
        let tier = bot_tier(p.skill);
        let engaged = p.mind.engage == Some(enemy.seat) && p.mind.engage_until > self.time;
        // A stun or a root is not thrown at a champion who is still held
        // when it lands, and a Sharp bot keeps one back for the moment an
        // ally's ultimate is in reach.
        let mut kept = [false; 4];
        if tier != BotTier::Easy {
            let waits = tier == BotTier::Sharp && health > 0.45 && self.bot_ally_ultimate_near(index, foe);
            for (slot, kept) in kept.iter_mut().enumerate() {
                let spec = ability_spec(p.champ, slot);
                if !spec.control.is_some_and(|control|
                    matches!(control.kind, EffectKind::Stun | EffectKind::Root)
                    || control.kind == EffectKind::Knock && control.strength == 0.0) { continue; }
                let lands = spec.cast_time + match spec.shape {
                    Shape::Line { speed, .. } => gap / speed,
                    Shape::Circle { delay, .. } => delay,
                    _ => 0.0,
                };
                *kept = held > lands + 0.35 || waits;
            }
        }
        // With a Rift about to open the ultimate waits for it, unless it
        // ends this fight or the bot is about to lose it.
        if self.bot_saves_ultimate(index) && health > 0.35 {
            let spec = ability_spec(p.champ, 3);
            let damage = spec.damage_at(3, p.ranks[3].max(1), &p.stats())
                * mitigation(match spec.damage_type {
                    DamageType::Physical => enemy.stats().armor,
                    _ => enemy.stats().resist,
                }, 0.0);
            kept[3] = damage < enemy.hp + enemy.effects.shield();
        }
        let ready = |slot: usize| self.bot_ready(index, slot) && !kept[slot];
        let at_foe = |slot: usize| {
            let (point, error) = self.bot_aim_point(index, slot, foe);
            let mut cast = self.bot_aim(index, slot, point);
            cast.yaw += error;
            Some(cast)
        };
        let at_aoe = |slot: usize, radius: f32| Some(self.bot_aoe_aim(index, slot, foe, radius));
        let away = |slot: usize| Some(self.bot_aim_away(index, slot, there));
        let crowd = |radius: f32| self.bot_enemies_near(index, there, radius);
        let range = |slot: usize| active_ability_spec(p.champ, p.kit.feral, slot).range;
        let hurt = self.time - p.hurt_at < 1.5;
        let weave = self.bot_weaves(index, foe);
        let reach = p.stats().range;
        match p.champ {
            0 => {
                if ready(1) && clear && gap < range(1) - 0.4 { return at_foe(1); }
                if ready(2) && gap < range(2) + 1.0 && (crowd(3.1) >= 2 || foe_health < 0.9
                    || hurt || engaged) {
                    return at_aoe(2, 2.6);
                }
                if ready(3) && gap < range(3) + 1.5 && (held > 0.6 || foe_health < 0.48
                    || crowd(3.0) >= 2) { return at_aoe(3, 3.0); }
                if ready(0) && clear && gap < range(0) - 0.4 { return at_foe(0); }
            }
            1 => {
                if ready(1) && health < 0.3 && gap < 5.0 && hurt { return at_foe(1); }
                if ready(3) && clear && gap < range(3) && foe_health < 0.55 { return at_foe(3); }
                if ready(2) && weave && health > 0.4 && (engaged || foe_health < 0.6) {
                    // Over the enemy to land just behind it, in reach.
                    let past = (gap + 1.0).min(range(2)) / gap.max(0.01);
                    return Some(self.bot_aim(index, 2,
                        (me.0 + (there.0 - me.0) * past, me.1 + (there.1 - me.1) * past)));
                }
                if ready(2) && gap > 3.6 && gap < range(2) + 1.5 && health > 0.4 {
                    let stop = (gap - 1.2).max(0.5) / gap;
                    return Some(self.bot_aim(index, 2,
                        (me.0 + (there.0 - me.0) * stop, me.1 + (there.1 - me.1) * stop)));
                }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
            }
            2 => {
                let has_conduit = self.zones.iter().any(|zone| zone.owner == index
                    && zone.kind == ZoneKind::LeyConduit);
                if !has_conduit && ready(2) && gap < range(2) + 2.5 {
                    let mid = (me.0 + (there.0 - me.0) * 0.5, me.1 + (there.1 - me.1) * 0.5);
                    return Some(self.bot_aim(index, 2, mid));
                }
                if ready(1) && clear && gap < range(1) - 0.4 { return at_foe(1); }
                if ready(3) && clear && gap < range(3) + 1.5 && (crowd(3.7) >= 2 || foe_health < 0.78) {
                    return at_aoe(3, 3.6);
                }
                if ready(0) && clear && gap < range(0) - 0.3
                    && !self.bot_runewisp_waits_for_mark(index, foe) { return at_foe(0); }
            }
            3 => {
                if ready(1) && gap < 5.0 && hurt { return at_foe(1); }
                if ready(2) && clear && gap > 2.6 && gap < range(2) - 0.2 { return at_foe(2); }
                if ready(3) && clear && gap < range(3) - 0.8 { return at_foe(3); }
                if ready(0) && clear && gap < range(0) - 0.2 { return at_foe(0); }
            }
            4 => {
                if ready(3) {
                    if let Some(ally) = self.bot_ally_in_need(index, range(3), 0.52, true) {
                        let ally_at = (self.players[ally].runner.x, self.players[ally].runner.z);
                        return Some(self.bot_aim(index, 3, ally_at));
                    }
                }
                if ready(1) {
                    if let Some(ally) = self.bot_ally_in_need(index, range(1), 0.85, false) {
                        let ally_at = (self.players[ally].runner.x, self.players[ally].runner.z);
                        return Some(self.bot_aim(index, 1, ally_at));
                    }
                    if health < 0.72 { return Some(self.bot_aim(index, 1, me)); }
                }
                if let Some(ally) = ready(2).then(||
                    self.bot_ally_in_need(index, range(2), 0.85, true)).flatten() {
                    let ally_at = (self.players[ally].runner.x, self.players[ally].runner.z);
                    return Some(self.bot_aim(index, 2, ally_at));
                }
                if ready(2) && gap < range(2) - 0.4 && (hurt || is_melee(enemy.champ)
                    || foe_health < 0.85) {
                    return at_foe(2);
                }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
            }
            5 => {
                if ready(2) && gap < 3.0 && is_melee(enemy.champ) { return away(2); }
                if ready(2) && weave {
                    // Back out to the edge of reach, or sideways when there is no room.
                    let back = reach - 0.4 - gap;
                    if back >= 1.0 {
                        return Some(BotCast { reach: back, ..self.bot_aim_away(index, 2, there) });
                    }
                    if (gap * gap + 1.44).sqrt() < reach - 0.2 {
                        return Some(self.bot_aim(index, 2, self.bot_beside(index, foe, 1.2)));
                    }
                }
                if ready(3) && clear && gap < range(3) - 0.4 && (foe_health < 0.45 || held > 0.5) {
                    return at_foe(3);
                }
                if ready(1) && gap < range(1) - 0.3 && (gap < 4.5 || held > 0.0) {
                    return at_foe(1);
                }
                if ready(0) && clear && gap < range(0) - 0.4 { return at_foe(0); }
            }
            6 => {
                // Sno: W Glacial Wave support skillshot, Q Packed Slag, E Blizzard Blink, R Glacier Drop!
                if ready(1) && gap < range(1) - 0.5 {
                    return at_foe(1);
                }
                if ready(3) && gap < range(3) + 0.5 && (crowd(4.0) >= 2 || foe_health < 0.70 || gap > 3.5) {
                    return at_aoe(3, 3.8);
                }
                if ready(2) && clear && gap > 2.8 && gap < range(2) && health > 0.35 {
                    return at_foe(2);
                }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
            }
            7 => {
                if ready(0) && weave && gap < range(0) { return at_foe(0); }
                if ready(2) && gap > 2.8 && gap < range(2) + 0.5 && health > 0.35 {
                    return at_foe(2);
                }
                if ready(3) && gap < 3.8 && (foe_health < 0.75 || health < 0.6) {
                    return at_foe(3);
                }
                if ready(1) && clear && gap < range(1) - 0.4 { return at_foe(1); }
                if ready(0) && gap < range(0)
                    && (tier != BotTier::Sharp || gap > reach && foe_health < 0.5) { return at_foe(0); }
            }
            8 => {
                if ready(2) && gap < range(2) + 1.5 && (ready(3) || crowd(3.3) >= 2 || hurt
                    || foe_health < 0.85 || is_melee(enemy.champ)) {
                    return at_foe(2);
                }
                if ready(3) && clear && gap < range(3) && (crowd(4.0) >= 2 || health < 0.45
                    || self.bot_ally_in_need(index, range(3), 0.48, true).is_some()) {
                    return at_aoe(3, 3.8);
                }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
            }
            PRISMINK => {
                if ready(2) && (gap < 3.2 || health < 0.45 && gap < 4.5) {
                    return away(2);
                }
                if ready(3) && gap < range(3) + 1.5 && (crowd(4.2) >= 2 || foe_health < 0.65) {
                    return at_aoe(3, 4.2);
                }
                if ready(1) && gap < range(1) + 0.8 {
                    return at_aoe(1, 2.5);
                }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
            }
            FLINTFINCH => {
                let perched = p.kit.roost > 0.0;
                if perched && self.bot_ready(index, 3) && (gap > ROOST_RANGE || gap < 2.6 && health < 0.5) {
                    return at_foe(3);
                }
                if perched && ready(0) && gap < ROOST_RANGE - 0.4 {
                    return at_aoe(0, SIEGE_SHELL_RADIUS);
                }
                if ready(2) && clear && (gap < 3.6 || (!perched && gap < range(2) - 0.4 && foe_health < 0.65)) {
                    return at_foe(2);
                }
                if !perched && ready(3) && gap > 4.2 && gap < ROOST_RANGE - 1.0 && health > 0.45
                    && self.bot_enemies_near(index, me, 4.0) == 0 {
                    return at_foe(3);
                }
                if ready(1) && weave { return at_foe(1); }
                if !perched && ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
                let kite = gap < 3.0 && (tier != BotTier::Sharp || health < 0.5);
                if !perched && ready(1) && (kite || gap > p.stats().range && foe_health < 0.5) {
                    return at_foe(1);
                }
            }
            SLEETJAW => {
                // Velor, the Inkblade: Q Ink Blot -> W Ink Trail slowing path -> E Quill Lunge -> R Final Stroke!
                if ready(3) && clear && gap < range(3) - 0.3 && foe_health <= 0.62 {
                    return at_foe(3);
                }
                if ready(1) && clear && gap < range(1) - 0.4 {
                    return at_foe(1);
                }
                if ready(0) && clear && gap < range(0) - 0.4 {
                    return at_foe(0);
                }
                let through = |slot: usize| {
                    let past = (gap + 1.2).min(range(slot)) / gap.max(0.01);
                    Some(self.bot_aim(index, slot,
                        (me.0 + (there.0 - me.0) * past, me.1 + (there.1 - me.1) * past)))
                };
                if ready(2) && clear && gap < range(2) + 0.4 && health > 0.22 {
                    return through(2);
                }
            }
            DUSKQUILL => {
                let quills = enemy.effects.find(EffectKind::Mark, Some(p.seat), TAG_QUILL);
                let (count, fading) = quills.map_or((0.0, false), |row| (row.strength,
                    row.left < 1.2));
                if ready(2) && gap < 3.2 && (is_melee(enemy.champ) || health < 0.35) {
                    return away(2);
                }
                if ready(2) && weave && health > 0.6 && (engaged || foe_health < 0.6)
                    && (gap * gap + 4.0).sqrt() < reach - 0.2 {
                    return Some(self.bot_aim(index, 2, self.bot_beside(index, foe, 2.0)));
                }
                if ready(1) && count > 0.0 && gap < range(1) {
                    let stats = p.stats();
                    let lethal = quill_damage(p.ranks[1].max(1), &stats) * count
                        * mitigation(enemy.stats().armor, 0.0) >= enemy.hp + enemy.effects.shield();
                    let enough = match tier {
                        BotTier::Easy => 2.0,
                        BotTier::Steady => 3.0,
                        // The storm and the shot are still to come: wait for them.
                        BotTier::Sharp => if ready(3) || ready(0) && gap < range(0) { 5.0 }
                            else { 3.0 },
                    };
                    if lethal || count >= enough || fading && tier != BotTier::Easy {
                        return at_foe(1);
                    }
                }
                if ready(3) && clear && gap < range(3) - 0.8
                    && (held > 0.3 || foe_health < 0.85 || engaged) {
                    return at_foe(3);
                }
                if ready(0) && clear && gap < range(0) - 0.4 { return at_foe(0); }
            }
            VOLTRAM => {
                if ready(3) && gap < range(3) - 0.5 && (crowd(4.6) >= 2 || foe_health < 0.72 || hurt) {
                    return at_foe(3);
                }
                if ready(1) && self.voltbun_w_targets(index) > 0 && gap < range(1) {
                    return at_foe(1);
                }
                if ready(2) && gap < range(2) && health > 0.35 && foe_health < 0.85 {
                    return at_foe(2);
                }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
            }
            GLIMMERBELL => {
                if ready(1) && (hurt || health < 0.85) {
                    return Some(self.bot_aim(index, 1, me));
                }
                if ready(2) && gap < range(2) && (enemy.effects.mark(TAG_LUMINOUS).is_some()
                    || crowd(3.4) >= 2 || foe_health < 0.8 || hurt) { return at_foe(2); }
                if ready(3) && gap < range(3) + 1.0 && (crowd(4.4) >= 2
                    || foe_health < 0.7 || health < 0.6) { return at_foe(3); }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
            }
            CINDERCLAW => {
                if ready(1) && gap < 3.2 && (hurt || health < 0.85 || foe_health < 0.8) {
                    return at_foe(1);
                }
                if ready(0) && gap < range(0) { return at_foe(0); }
                if ready(2) && clear && gap < range(2) + 1.2 { return at_foe(2); }
                if ready(3) && gap < 4.2 && (crowd(4.5) >= 2 || foe_health < 0.75
                    || health < 0.65) { return at_foe(3); }
            }
            TINKERTUSK => {
                let turrets = self.zones.iter().filter(|z| z.owner == index
                    && z.kind == ZoneKind::ClockTurret).count();
                if ready(1) && gap < range(1) + 3.0 && turrets < TURRET_LIMIT {
                    let mid = (me.0 + (there.0 - me.0) * 0.5, me.1 + (there.1 - me.1) * 0.5);
                    return Some(self.bot_aim(index, 1, mid));
                }
                if ready(2) && (gap < reach + 1.0 || turrets > 0) {
                    return Some(self.bot_aim(index, 2, me));
                }
                if ready(3) && gap < range(3) && (held > 0.4 || foe_health < 0.68
                    || crowd(4.2) >= 2) { return at_aoe(3, 3.8); }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
            }
            MIRETOAD => {
                let soggy = enemy.effects.mark(TAG_SOGGY).is_some();
                let blocked = self.minions.iter().any(|m| m.team != p.team && m.hp > 0.0
                    && gap_to_segment(me, there, (m.x, m.z)) < 1.0);
                if !soggy && foe_health >= 0.55 && ready(0) && clear && !blocked
                    && gap < range(0) - 0.3 {
                    return at_foe(0);
                }
                if ready(2) && gap < range(2) + 1.0 && (soggy
                    || gap > 3.0 || foe_health < 0.7) { return at_foe(2); }
                if ready(1) && gap < 4.0 && (hurt || foe_health < 0.85
                    || is_melee(enemy.champ)) { return at_foe(1); }
                if ready(3) && clear && gap < range(3) - 0.3 && (foe_health < 0.7
                    || health < 0.7 || crowd(3.5) >= 2) { return at_foe(3); }
                if ready(0) && clear && !blocked && gap < range(0) - 0.3 { return at_foe(0); }
            }
            STARWEAVER => {
                let orb_near_foe = self.zones.iter().any(|z| z.owner == index
                    && z.kind == ZoneKind::GravityOrb
                    && (z.x - there.0).hypot(z.z - there.1) < 4.0);
                if ready(0) && gap < range(0) && !orb_near_foe { return at_foe(0); }
                if ready(1) && gap < range(1) { return at_foe(1); }
                if ready(2) && (orb_near_foe || gap < range(2)) { return at_aoe(2, 3.8); }
                if ready(3) && (orb_near_foe || gap < range(3) + 1.0) && (crowd(4.3) >= 2 || held > 0.3
                    || foe_health < 0.72) { return at_aoe(3, 4.0); }
            }
            KESTREL => {
                if ready(1) && gap < range(1) + 0.5 && self.zones.iter()
                    .filter(|z| z.owner == index && z.kind == ZoneKind::SpringBumper).count() < 2
                {
                    return at_foe(1);
                }
                if ready(3) && clear && gap < range(3) - 0.5 && (crowd(4.5) >= 2 || foe_health < 0.72) {
                    return at_foe(3);
                }
                if ready(0) && clear && gap < range(0) - 0.4 { return at_foe(0); }
                if ready(2) && gap < range(2) + 0.3 && (foe_health < 0.65 || health > 0.50) {
                    return at_foe(2);
                }
            }
            RUMBLEHORN => {
                // Marrow: recast W Fetch! when rib-bone is embedded; excavate buried Q bone under foe;
                // E Tug-of-War engage; R Mark Territory in close brawls; Q bury under enemy.
                if p.kit.fetch_left > 0.0 && gap < 10.5 && health > 0.30 {
                    return at_foe(1);
                }
                let bone_near_foe = self.zones.iter().any(|z| z.owner == index
                    && z.kind == ZoneKind::BuriedBone
                    && (z.x - there.0).hypot(z.z - there.1) < 2.8);
                if bone_near_foe && p.kit.dig_cd <= 0.0 && gap < 13.5 {
                    return at_foe(0);
                }
                if ready(3) && (gap < 4.5 || crowd(5.5) >= 2) && health > 0.35 {
                    return at_foe(3);
                }
                if ready(1) && clear && gap < range(1) - 0.4 { return at_foe(1); }
                if ready(2) && gap < range(2) + 0.4 && health > 0.35 { return at_foe(2); }
                if ready(0) && gap < range(0) - 0.3 { return at_foe(0); }
            }
            SOOTWHISKER => {
                let pool_near_foe = self.zones.iter().any(|z| z.owner == index
                    && matches!(z.kind, ZoneKind::AcidPool | ZoneKind::SmokeCloud)
                    && (z.x - there.0).hypot(z.z - there.1) < 4.5);
                if ready(2) && clear && gap < range(2) && (pool_near_foe || foe_health < 0.7) {
                    return at_foe(2);
                }
                if ready(3) && gap < range(3) + 1.0 && (crowd(4.5) >= 2 || foe_health < 0.75
                    || health < 0.65) { return at_aoe(3, 4.0); }
                if ready(1) && gap < range(1) && (hurt || gap < 4.8 || foe_health < 0.85) {
                    if gap < 2.2 && hurt {
                        return Some(self.bot_aim(index, 1, me));
                    }
                    return at_foe(1);
                }
                if ready(0) && clear && gap < range(0) { return at_foe(0); }
            }
            BOREALIS => {
                if ready(1) && gap < range(1) && (hurt || health < 0.85) {
                    return Some(self.bot_aim(index, 1, me));
                }
                if ready(0) && clear && gap < range(0) - 0.2 { return at_foe(0); }
                if ready(3) && gap < range(3) + 1.0 && (crowd(5.2) >= 2 || foe_health < 0.75
                    || health < 0.65) { return at_aoe(3, 4.5); }
                if ready(2) && clear && gap < range(2) + 0.5 && (enemy.effects.mark(TAG_STARLIT).is_some()
                    || foe_health < 0.65) { return at_foe(2); }
            }
            NIGHTLYNX => {
                let marked = enemy.effects.find(EffectKind::Mark, Some(p.seat), TAG_VEIL).is_some();
                if ready(1) && health < 0.35 && hurt && gap < 5.0 {
                    let ally_pos = self.players.iter().enumerate()
                        .filter(|(i, ally)| *i != index && ally.team == p.team && ally.in_play())
                        .map(|(_, ally)| (ally.runner.x, ally.runner.z));
                    let minion_pos = self.minions.iter()
                        .filter(|m| m.team == p.team && m.hp > 0.0)
                        .map(|m| (m.x, m.z));
                    if let Some(escape) = ally_pos.chain(minion_pos)
                        .filter(|&(ax, az)| (ax - me.0).hypot(az - me.1) <= range(1)
                            && (ax - there.0).hypot(az - there.1) > gap)
                        .max_by(|a, b| (a.0 - there.0).hypot(a.1 - there.1)
                            .total_cmp(&(b.0 - there.0).hypot(b.1 - there.1))) {
                        return Some(self.bot_aim(index, 1, escape));
                    }
                }
                if ready(1) && (hurt || health < 0.70) {
                    if let Some(ally) = self.bot_ally_in_need(index, range(1), 0.75, true)
                        .filter(|&a| a != index) {
                        return Some(self.bot_aim(index, 1,
                            (self.players[ally].runner.x, self.players[ally].runner.z)));
                    }
                }
                if ready(3) && clear && gap < range(3) - 0.3
                    && (marked && (foe_health < 0.85 || health > 0.35)
                        || foe_health < 0.55 || crowd(2.5) >= 2) {
                    let past = (gap + 1.5).min(range(3)) / gap.max(0.01);
                    return Some(self.bot_aim(index, 3,
                        (me.0 + (there.0 - me.0) * past, me.1 + (there.1 - me.1) * past)));
                }
                if ready(2) && gap < range(2) - 0.3
                    && ((marked && (health > 0.32 || foe_health < 0.48))
                        || foe_health < 0.28) {
                    return at_foe(2);
                }
                if ready(0) && gap < range(0) - 0.3 {
                    return at_foe(0);
                }
            }
            IRONPAW => {
                let anvil = p.kit.anvil_pos;
                let anvil_near_foe = anvil.is_some_and(|(ax, az)|
                    (ax - there.0).hypot(az - there.1) < 3.4);
                let anvil_near_me = anvil.is_none()
                    || anvil.is_some_and(|(ax, az)| (ax - me.0).hypot(az - me.1) < 3.6);
                let anvil_leap_ok = anvil.is_some_and(|(ax, az)|
                    (ax - there.0).hypot(az - there.1) < 3.4
                    && (ax - me.0).hypot(az - me.1) <= range(3) + 0.5);
                if ready(3) && (anvil_leap_ok || gap < range(3))
                    && (crowd(4.4) >= 2 || foe_health < 0.78 || health < 0.65) {
                    return at_aoe(3, 3.6);
                }
                if ready(1) && (anvil_near_foe || (anvil.is_none() && gap < 3.6)
                    || (anvil_near_me && hurt)) {
                    return Some(self.bot_aim(index, 1, me));
                }
                if ready(2) && ((anvil.is_some_and(|(ax, az)|
                    gap_to_segment((ax, az), me, there) < 1.25) && gap < range(2).max(8.5))
                    || (anvil.is_none() && gap < 3.4)) {
                    return at_foe(2);
                }
                if ready(0) && gap < range(0) - 0.3 {
                    return at_foe(0);
                }
            }
            RIMEBULL => {
                if ready(1) && (gap < 3.5 || hurt || health < 0.78) {
                    return Some(self.bot_aim(index, 1, me));
                }
                if ready(3) && gap < range(3) - 1.0 && (crowd(5.0) >= 2 || foe_health < 0.72
                    || health < 0.60) {
                    return at_foe(3);
                }
                if ready(2) && gap < range(2) {
                    return at_foe(2);
                }
                if ready(0) && clear && gap < range(0) - 0.3 {
                    return at_foe(0);
                }
            }
            GRITFANG => {
                if ready(1) && gap < 4.0 && (hurt || health < 0.85) {
                    return Some(self.bot_aim(index, 1, me));
                }
                if ready(3) && gap < range(3) && (crowd(3.8) >= 2 || foe_health < 0.65 || health < 0.55) {
                    return at_foe(3);
                }
                if ready(2) && clear && gap < range(2) + 0.5 && gap > 1.6 {
                    return at_foe(2);
                }
                if ready(0) && clear && gap < range(0) + 0.4 {
                    return at_foe(0);
                }
            }
            CRAGBEAVER => {
                if ready(3) && gap < range(3) && (crowd(4.5) >= 2 || foe_health < 0.75
                    || health < 0.65) {
                    return at_foe(3);
                }
                if ready(0) && gap < range(0) - 0.5 {
                    let (dx, dz) = (there.0 - me.0, there.1 - me.1);
                    let len = dx.hypot(dz).max(0.01);
                    let behind = (there.0 + dx / len * 1.6, there.1 + dz / len * 1.6);
                    return Some(self.bot_aim(index, 0, behind));
                }
                if ready(2) && clear && gap < range(2) - 0.3 {
                    return at_foe(2);
                }
                if ready(1) && (self.walls.iter().any(|w| w.owner == index
                    && gap_to_segment((w.x0, w.z0), (w.x1, w.z1), there) < 3.6)
                    || gap < 3.2) {
                    return Some(self.bot_aim(index, 1, me));
                }
            }
            VESPERWING => {
                let beacon_near_foe = self.zones.iter().any(|z| z.owner == index
                    && z.kind == ZoneKind::TempestBeacon
                    && (z.x - there.0).hypot(z.z - there.1) < z.radius + 1.0);
                if p.kit.feral {
                    if ready(2) && gap < range(2) && (beacon_near_foe || foe_health < 0.75) {
                        return at_foe(2);
                    }
                    if ready(1) && gap < range(1).max(3.8) {
                        return Some(self.bot_aim(index, 1, me));
                    }
                    if ready(0) && clear && gap < range(0) - 0.3 {
                        return at_foe(0);
                    }
                    if ready(3) && ((p.cooldown[0] > 0.5 && p.cooldown[1] > 0.5 && p.cooldown[2] > 0.5)
                        || (health < 0.35 && gap > 3.5)) {
                        return Some(self.bot_aim(index, 3, me));
                    }
                } else {
                    if ready(1) && gap < range(1) && !beacon_near_foe {
                        return at_foe(1);
                    }
                    if ready(0) && gap < range(0) - 0.4 {
                        return at_foe(0);
                    }
                    if ready(2) && gap < range(2) - 0.3 {
                        return at_foe(2);
                    }
                    if ready(3) && (beacon_near_foe || gap < 4.8
                        || (p.cooldown[0] > 0.5 && foe_health < 0.70)) {
                        return Some(self.bot_aim(index, 3, me));
                    }
                }
            }
            KETTLESHELL => {
                // Prime Overpressure Meltdown (R) right before firing Boiler Grapple (Q) so R detonates on arrival!
                if ready(3) && ((ready(0) && clear && gap < range(0) - 0.5) || gap < 4.5) {
                    return Some(self.bot_aim(index, 3, me));
                }
                if ready(0) && clear && gap < range(0) - 0.4 { return at_foe(0); }
                if ready(1) && (gap < 4.8 || hurt || health < 0.90) {
                    return Some(self.bot_aim(index, 1, me));
                }
                if ready(2) && gap < range(2) { return Some(self.bot_aim(index, 2, me)); }
            }
            SNAPJAWS => {
                if ready(2) && gap < range(2) + 2.0 { return at_foe(2); }
                if ready(3) && gap < range(3) + 0.3 { return at_foe(3); }
                if ready(1) && clear && gap < range(1) { return at_foe(1); }
                if ready(0) && gap < range(0) + 0.3 { return at_foe(0); }
            }
            HONEYGRIT => {
                if ready(1) && (gap < 4.2 || hurt || health < 0.90) {
                    return Some(self.bot_aim(index, 1, me));
                }
                if ready(3) && clear && gap < range(3) + 0.5 { return at_foe(3); }
                if ready(2) && gap < range(2) { return at_foe(2); }
                if ready(0) && gap < range(0) { return at_foe(0); }
            }
            QUILLSTRIDE => {
                if ready(0) && gap < range(0) + 0.3 { return at_foe(0); }
                if ready(2) && clear && gap < range(2) + 0.5 { return at_foe(2); }
                if ready(1) && gap < range(1) { return at_foe(1); }
                if ready(3) && gap < range(3) { return at_foe(3); }
            }
            GLASSVEIL => {
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
                if ready(1) && gap < range(1) + 0.5 { return at_foe(1); }
                if ready(3) && gap < range(3).max(3.6) { return at_foe(3); }
                if ready(2) && (hurt || health < 0.55) { return away(2); }
                if ready(2) && gap > reach && gap < range(2) + reach && foe_health < 0.45 && health > 0.55 {
                    return at_foe(2);
                }
            }
            ECHOJAY => {
                if ready(1) && gap < range(1) + 2.5 { return at_foe(1); }
                if ready(2) && clear && gap < range(2) + 0.5 { return at_foe(2); }
                if ready(3) && gap < range(3) + 1.0 && !self.zones.iter()
                    .any(|z| z.owner == index && z.kind == ZoneKind::BansheeClone)
                {
                    return at_foe(3);
                }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
            }
            FLICKERFANG => {
                if ready(1) && (gap < 5.5 || hurt || health < 0.90) {
                    return Some(self.bot_aim(index, 1, me));
                }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
                if ready(2) && gap < range(2) + 0.5 { return at_foe(2); }
                if ready(3) && clear && gap < range(3) && (health > 0.35 || foe_health < 0.45) {
                    return at_foe(3);
                }
            }
            SOOTBARREL => {
                // Gordie, the Frozen Snipe: W Give & Go -> Q Slap Shot -> E Power Skate -> R Overtime!
                if ready(1) && gap < range(0) { return at_foe(1); }
                if ready(3) && gap < 8.5 && (engaged || foe_health < 0.72) { return at_foe(3); }
                if ready(0) && clear && gap < range(0) { return at_foe(0); }
                if ready(2) && gap < range(2) && (health > 0.35 || gap < 3.5) {
                    return if health < 0.35 { away(2) } else { at_foe(2) };
                }
            }
            GOSSAMER => {
                if ready(0) && gap < range(0) { return at_foe(0); }
                if ready(1) && gap < range(1) { return at_foe(1); }
                if ready(2) && clear && gap < range(2) - 0.3 { return at_foe(2); }
                if ready(3) && gap < range(3) { return at_aoe(3, 3.8); }
            }
            LOOMMOTH => {
                if ready(2) && gap < 3.6 && (hurt || health < 0.65) { return away(2); }
                if ready(1) && gap < range(1) { return at_foe(1); }
                if ready(3) && gap < range(3) && (crowd(4.4) >= 2 || foe_health < 0.78) {
                    return at_aoe(3, 4.0);
                }
                if ready(0) && clear && gap < range(0) - 0.4 { return at_foe(0); }
                if ready(2) && gap < 4.5 && health > 0.70 { return away(2); }
            }
            CLOCKOWL => {
                if ready(1) && gap < range(1) { return at_foe(1); }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
                // Cast Midnight Toll for high-value rescues or multi-target teamfight rewinds.
                let recent_ally_loss = self.players.iter().any(|ally| ally.team == p.team
                    && ally.respawn > 0.0 && (self.time - ally.hurt_at) < 1.8);
                let hurt_ally = self.players.iter().any(|ally| ally.team == p.team
                    && ally.in_play() && ally.hp < ally.stats().health * 0.48
                    && distance(p, ally) < 12.0);
                if ready(3) && ((health < 0.56 && hurt) || recent_ally_loss || hurt_ally || crowd(4.0) >= 2) {
                    return at_foe(3);
                }
                if ready(2) && !ready(0) && gap < range(0) {
                    return Some(self.bot_aim(index, 2, self.bot_beside(index, foe, 2.2)));
                }
            }
            SPITJET => {
                if ready(1) && gap < range(1) { return at_foe(1); }
                if ready(2) && gap < range(2) { return at_foe(2); }
                if ready(3) && clear && gap < range(3) - 0.5 { return at_foe(3); }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
            }
            PEBBLEPOP => {
                if ready(2) && gap < range(2) + 2.5 {
                    return Some(self.bot_aim(index, 2, self.bot_beside(index, foe, 1.5)));
                }
                if ready(1) && gap < range(1) { return at_foe(1); }
                if ready(3) && gap < range(3) && (health > 0.35 || foe_health < 0.50) {
                    return at_aoe(3, 3.6);
                }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
            }
            SNAPCLAW => {
                if ready(1) && gap < range(1) { return at_foe(1); }
                if ready(2) && (gap < 5.0 || hurt || health < 0.90) { return at_foe(2); }
                if ready(3) && gap < range(3) { return at_foe(3); }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
            }
            PUFFGUARD => {
                if ready(1) && (gap < 4.0 || hurt || health < 0.90) {
                    return Some(self.bot_aim(index, 1, me));
                }
                if ready(2) && clear && gap < range(2) { return at_foe(2); }
                if ready(3) && gap < range(3) { return Some(self.bot_aim(index, 3, me)); }
                if ready(0) && gap < range(0) { return at_foe(0); }
            }
            BUNKERCRAB => {
                // If carrying an enemy champion in R Crane Drop, steer the arcade claw back toward home/allies!
                if let Some(claw) = p.kit.crane_claw {
                    if claw.drop_left <= 0.0 && claw.victim.is_some() {
                        let home = self.layout().crowns[p.team as usize];
                        let dir_x = home.0 - me.0;
                        let dir_z = home.1 - me.1;
                        let d = dir_x.hypot(dir_z).max(0.01);
                        let pull_to = (me.0 + dir_x / d * 4.5, me.1 + dir_z / d * 4.5);
                        return Some(self.bot_aim(index, 3, pull_to));
                    }
                }
                if ready(3) && gap < range(3) - 0.5 && (foe_health < 0.85 || hurt) {
                    return at_foe(3);
                }
                let scrap_near = self.zones.iter().any(|z| {
                    z.owner == index && z.kind == ZoneKind::ScrapPile && z.left > 0.0
                        && (z.x - me.0).hypot(z.z - me.1) <= SCRAP_MAGNET_RADIUS
                });
                if ready(2) && (scrap_near || gap < 5.0 || hurt || health < 0.85) {
                    return Some(self.bot_aim(index, 2, me));
                }
                if ready(0) && gap < range(0) - 0.3 { return at_foe(0); }
                if ready(1) && gap < range(1) - 0.4 { return at_foe(1); }
            }
            TUSKRAM => {
                if ready(2) && gap < range(2) { return at_foe(2); }
                if ready(3) && gap < range(3) { return at_foe(3); }
                if ready(1) && (gap < 2.8 || (hurt && health < 0.72)) {
                    return Some(self.bot_aim(index, 1, me));
                }
                if ready(0) && gap < range(0) { return at_foe(0); }
            }
            CHINCHIME => {
                if ready(1) && (hurt || health < 0.90 || gap < 6.5) {
                    return Some(self.bot_aim(index, 1, me));
                }
                if ready(2) && gap < range(2) { return at_foe(2); }
                if ready(3) && gap < range(3) { return at_foe(3); }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
            }
            AXLBLOOM => {
                if ready(1) {
                    if let Some(ally) = self.bot_ally_in_need(index, range(1), 0.90, false) {
                        return Some(self.bot_aim(index, 1, (self.players[ally].runner.x, self.players[ally].runner.z)));
                    }
                    if hurt || health < 0.88 {
                        return Some(self.bot_aim(index, 1, me));
                    }
                }
                if ready(3) {
                    if let Some(ally) = self.bot_ally_in_need(index, range(3), 0.58, true) {
                        return Some(self.bot_aim(index, 3, (self.players[ally].runner.x, self.players[ally].runner.z)));
                    }
                    if p.stats().spell >= 130.0 && gap < range(3) {
                        return at_foe(3);
                    }
                }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
                if ready(2) && (health < 0.58 || gap < 3.6) { return away(2); }
            }
            QUIRKYBILL => {
                if ready(2) && gap < 3.2 && (hurt || health < 0.45) { return away(2); }
                if ready(3) && gap < range(3) { return at_foe(3); }
                if ready(1) && gap < range(1) { return at_foe(1); }
                if ready(0) && clear && gap < range(0) - 0.3 { return at_foe(0); }
                if ready(2) && gap < range(2) && foe_health < 0.50 && health > 0.55 {
                    return at_foe(2);
                }
            }
            _ => {
                if ready(3) && gap < range(3) + 2.0 && (crowd(3.2) >= 2 || foe_health < 0.65
                    || self.players.iter().any(|ally| ally.team == p.team && ally.seat != p.seat
                        && ally.in_play() && distance(ally, enemy) < 7.0)) {
                    return at_foe(3);
                }
                // Follow up Q -> W (Anchor Yank pull + stun) when enemy is in W range, or engage with Q!
                let blocked = self.minions.iter().any(|m| m.team != p.team && m.hp > 0.0
                    && gap_to_segment(me, there, (m.x, m.z)) < 1.0);
                if p.champ == HOOKBILL {
                    let foe_slowed = enemy.effects.has(EffectKind::Slow);
                    if ready(1) && clear && (!blocked || gap < 4.5) && gap < range(1) - 0.3 && (foe_slowed || gap < 4.2 || !ready(0)) {
                        return at_foe(1);
                    }
                    if ready(0) && clear && !blocked && gap < range(0) - 0.4 {
                        return at_foe(0);
                    }
                    if ready(2) && clear && gap < range(2) - 0.4 {
                        return at_foe(2);
                    }
                } else {
                    if ready(2) && clear && gap < range(2) - 0.2 { return at_foe(2); }
                    if ready(0) && clear && !blocked && gap > 3.0 && gap < range(0) - 0.4 {
                        return at_foe(0);
                    }
                }
            }
        }
        None
    }
    /// Rewrites the ability keys of a bot's input for the champion it plays.
    pub(super) fn bot_kit(&self, seat: u8, mut input: Input) -> Input {
        if self.kind != 1 || self.time < DRAFT + MATCH_HOLD { return input; }
        let Some(index) = self.players.iter().position(|p| p.seat == seat) else { return input };
        let p = &self.players[index];
        // A recall, a shop trip or a portal press is left as it is, but a
        // perched Flintfinch hops down first so Roost never blocks it.
        if !p.in_play() { return input; }
        if input.pitch != 0.0 {
            if p.kit.roost > 0.0 && p.kit.roost_age >= ROOST_MINIMUM {
                input.press = Some(crate::bout::Press::Both);
            }
            return input;
        }
        let foe = match input.arena_target {
            Some(ArenaTarget::Champion { seat }) => self.players.iter().enumerate()
                .find(|(other, enemy)| enemy.seat == seat && enemy.team != p.team
                    && enemy.in_play() && !self.hidden_from(index, *other))
                .map(|(other, _)| other),
            _ => None,
        };
        let on_pets = matches!(input.arena_target, Some(ArenaTarget::Minion { .. }));
        let on_camp = matches!(input.arena_target, Some(ArenaTarget::Minion { id })
            if self.minions.iter().any(|m| m.id == id && m.camp.is_some()));
        // On pets and camps a bot keeps its first ability, unless that is a pull.
        // Preserve camp-clear W/E/shift abilities requested by `bot_camps`.
        let farm = input.fire && on_pets && (p.champ != HOOKBILL || p.position == Some(4));
        let camp_jump = on_camp && input.jump && p.champ != DUSKQUILL;
        let camp_crouch = on_camp && input.crouch;
        let camp_press = if on_camp { input.press } else { None };
        let ally_dash = input.crouch && p.champ == 4 && foe.is_none();
        let (yaw, reach) = (input.yaw, input.reach);
        input.fire = false;
        input.jump = false;
        input.crouch = false;
        input.press = None;
        // A perched Flintfinch hops down when threatened, fleeing, low, or out of targets.
        let roost_site = foe.is_none() && self.bot_roost_site(index, &input);
        if p.kit.roost > 0.0 && p.kit.roost_age >= ROOST_MINIMUM
            && (p.mind.urgent_until > self.time
                || p.tower_flee_until > self.time
                || p.hp / p.stats().health < 0.35
                || (foe.is_none() && !roost_site)) {
            input.press = Some(crate::bout::Press::Both);
            return input;
        }
        if roost_site {
            input.stick = Stick::default();
            input.yaw = yaw;
            input.press = (p.kit.roost <= 0.0 && self.bot_ready(index, 3))
                .then_some(crate::bout::Press::Both);
            return input;
        }
        // An Easy bot uses one ability at a time, with a pause between.
        let spaced = bot_tier(p.skill) == BotTier::Easy
            && self.time - p.bot_cast_at < EASY_CAST_GAP;
        let cast = if spaced { None } else {
            self.bot_support(index)
                .or_else(|| foe.and_then(|foe| self.bot_combo(index, foe)))
                .or_else(|| if foe.is_none() { self.bot_escape_or_save(index) } else { None })
        };
        match cast {
            Some(cast) => {
                input.yaw = cast.yaw;
                input.reach = cast.reach;
                match cast.slot {
                    0 => input.fire = true,
                    1 => input.jump = true,
                    2 => input.crouch = true,
                    _ => input.press = Some(crate::bout::Press::Both),
                }
            }
            None => {
                input.yaw = yaw;
                input.reach = reach;
                input.fire = farm && !spaced;
                let camp_lunge = on_pets && !spaced && p.champ == NIGHTLYNX
                    && self.bot_ready(index, 2)
                    && p.kit.veil_pet.is_some_and(|(id, left)| left > 0.0
                        && self.minions.iter().any(|m| m.id == id && m.hp > 0.0
                            && m.camp.is_some()
                            && (m.x - p.runner.x).hypot(m.z - p.runner.z) <= aimed_range(NIGHTLYNX, 2)));
                input.crouch = (ally_dash || camp_lunge || camp_crouch) && !spaced;
                input.jump = (camp_jump || (on_pets && self.bot_pluck_camp(index))) && !spaced;
                if !spaced {
                    input.press = camp_press;
                }
            }
        }
        input
    }
}
