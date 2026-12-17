//! The one place health comes off anything: champions, pets, towers and
//! the Crowns. Healing, shields and control are applied here too.
use super::*;

/// Who dealt a hit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    Champion(usize),
    Tower(usize),
    Pet,
    Spar,
    Fountain,
    Creature,
}

/// The `cast` of a hit that is not one of the four abilities.
pub(super) const CAST_BASIC: u8 = 4;
pub(super) const CAST_BURN: u8 = 7;
/// Extra damage from an item's effect.
pub(super) const CAST_ITEM: u8 = 8;
/// Damage from a Rift Spell.
pub(super) const CAST_SPELL: u8 = 9;

#[derive(Clone, Copy, Debug)]
pub(super) struct Hit {
    pub(super) raw: f32,
    pub(super) kind: DamageType,
    pub(super) origin: Origin,
    /// The ability slot, or `CAST_BASIC`.
    pub(super) cast: u8,
    pub(super) pierce: f32,
    /// Leave the knock-out to the caller, who scores a whole volley at once.
    pub(super) defer_ko: bool,
    /// Item damage riding on another hit; it sets off no item of its own.
    pub(super) proc: bool,
    /// Redirected damage from Bonding Ribbon; prevents recursive redirection.
    pub(super) redirected: bool,
}
impl Hit {
    pub(super) fn new(raw: f32, kind: DamageType, origin: Origin, cast: u8) -> Self {
        Self { raw, kind, origin, cast, pierce: 0.0, defer_ko: false, proc: false,
            redirected: false }
    }
    pub(super) fn deferred(mut self) -> Self {
        self.defer_ko = true;
        self
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Landed {
    pub(super) health: f32,
    pub(super) shield: f32,
    /// The target was untouchable or already down: nothing happened.
    pub(super) blocked: bool,
    pub(super) killed: bool,
}

/// One entry of the ten second ring the recap is drawn from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct DamageRecord {
    pub(super) at: f32,
    pub(super) origin: Origin,
    pub(super) cast: u8,
    pub(super) amount: f32,
    pub(super) kind: DamageType,
}
pub const RECAP_SECONDS: f32 = 10.0;
/// Taking champion damage reveals a champion for this long.
pub const REVEAL_ON_HIT: f32 = 2.0;
/// Attacking or casting from a snow pile reveals a champion for this long.
pub const REVEAL_ON_ACT: f32 = 1.5;
/// The fountain restores this share of maximum health and mana a second.
pub const FOUNTAIN_SHARE: f32 = 0.15;

/// Per-champion 1v1 Crown Duel combat balance modifiers: `(damage_dealt, damage_taken)`.
const DUEL_AURA: [(f32, f32); 50] = [
    (0.99, 1.01), //  0 Cinderfox
    (2.75, 0.31), //  1 Shadepaw
    (1.15, 0.87), //  2 Runewisp
    (0.67, 1.12), //  3 Thornhide
    (1.27, 0.78), //  4 Misttail
    (0.55, 1.73), //  5 Voltkit
    (1.12, 0.85), //  6 Frostmole
    (1.62, 0.62), //  7 Sunhound
    (1.40, 0.73), //  8 Tidemink
    (0.97, 1.03), //  9 Prismink
    (0.42, 2.18), // 10 Flintfinch
    (1.06, 0.95), // 11 Hookbill
    (2.29, 0.39), // 12 Sleetjaw
    (1.20, 0.83), // 13 Duskquill
    (0.83, 1.18), // 14 Jolthare
    (0.98, 1.01), // 15 Glimmerbell
    (1.01, 0.84), // 16 Cinderclaw
    (0.57, 1.72), // 17 Tinkertusk
    (1.00, 1.03), // 18 Miretoad
    (0.78, 1.23), // 19 Starweaver
    (0.28, 3.14), // 20 Kestrel
    (1.11, 0.82), // 21 Rumblehorn
    (1.40, 0.68), // 22 Sootwhisker
    (1.00, 1.03), // 23 Borealis
    (1.28, 0.78), // 24 Nightlynx
    (0.76, 1.23), // 25 Ironpaw
    (1.17, 0.85), // 26 Rimebull
    (0.79, 1.19), // 27 Gritfang
    (1.18, 0.79), // 28 Cragbeaver
    (1.70, 0.56), // 29 Vesperwing
    (1.18, 0.77), // 30 Kettleshell
    (1.63, 0.58), // 31 Snapjaws
    (0.55, 1.49), // 32 Honeygrit
    (1.21, 0.83), // 33 Quillstride
    (0.91, 1.10), // 34 Glassveil
    (1.04, 0.96), // 35 Echojay
    (1.65, 0.60), // 36 Flickerfang
    (1.02, 0.97), // 37 Sootbarrel
    (0.85, 1.12), // 38 Gossamer
    (1.14, 0.86), // 39 Loommoth
    (0.67, 1.41), // 40 Clockowl
    (0.29, 3.12), // 41 Spitjet
    (0.24, 3.53), // 42 Pebblepop
    (0.44, 2.16), // 43 Snapclaw
    (0.94, 1.00), // 44 Puffguard
    (1.00, 0.81), // 45 Bunkercrab
    (2.12, 0.44), // 46 Tuskram
    (1.02, 1.02), // 47 Chinchime
    (1.39, 0.75), // 48 Axlbloom
    (1.24, 0.78), // 49 Quirkybill
];

/// Per-champion 3v3 Snowdrift Rush one-lane combat modifiers: `(damage_dealt, damage_taken)`.
const RUSH3_AURA: [(f32, f32); 50] = [
    (0.91, 1.11), //  0 Cinderfox
    (1.31, 0.73), //  1 Shadepaw
    (1.14, 0.87), //  2 Runewisp
    (0.95, 1.02), //  3 Thornhide
    (0.89, 1.09), //  4 Misttail
    (1.09, 0.97), //  5 Voltkit
    (0.93, 1.10), //  6 Frostmole
    (1.08, 0.92), //  7 Sunhound
    (1.00, 0.98), //  8 Tidemink
    (0.91, 1.09), //  9 Prismink
    (1.05, 0.98), // 10 Flintfinch
    (0.80, 1.21), // 11 Hookbill
    (1.31, 0.74), // 12 Sleetjaw
    (1.13, 0.86), // 13 Duskquill
    (0.93, 1.03), // 14 Jolthare
    (1.02, 0.93), // 15 Glimmerbell
    (1.04, 0.93), // 16 Cinderclaw
    (1.10, 0.95), // 17 Tinkertusk
    (0.87, 1.09), // 18 Miretoad
    (1.02, 1.00), // 19 Starweaver
    (0.81, 1.25), // 20 Kestrel
    (1.04, 0.92), // 21 Rumblehorn
    (1.20, 0.84), // 22 Sootwhisker
    (0.92, 1.03), // 23 Borealis
    (1.16, 0.85), // 24 Nightlynx
    (0.82, 1.19), // 25 Ironpaw
    (0.85, 1.12), // 26 Rimebull
    (0.83, 1.15), // 27 Gritfang
    (0.85, 1.13), // 28 Cragbeaver
    (1.01, 0.97), // 29 Vesperwing
    (1.01, 0.97), // 30 Kettleshell
    (1.14, 0.83), // 31 Snapjaws
    (0.80, 1.21), // 32 Honeygrit
    (1.06, 0.89), // 33 Quillstride
    (0.93, 1.05), // 34 Glassveil
    (0.87, 1.08), // 35 Echojay
    (0.97, 1.01), // 36 Flickerfang
    (1.22, 0.83), // 37 Sootbarrel
    (0.99, 1.01), // 38 Gossamer
    (1.17, 0.87), // 39 Loommoth
    (0.93, 1.07), // 40 Clockowl
    (0.99, 1.05), // 41 Spitjet
    (0.86, 1.18), // 42 Pebblepop
    (1.03, 1.01), // 43 Snapclaw
    (0.77, 1.22), // 44 Puffguard
    (0.94, 1.02), // 45 Bunkercrab
    (1.39, 0.68), // 46 Tuskram
    (1.00, 0.99), // 47 Chinchime
    (0.94, 1.09), // 48 Axlbloom
    (1.11, 0.90), // 49 Quirkybill
];

/// Per-champion 5v5 Crown Train payload-brawl combat modifiers: `(damage_dealt, damage_taken)`.
/// Per-champion 2v2 Snowdrift Showdown combat modifiers: `(damage_dealt, damage_taken)`.
const RUSH2_AURA: [(f32, f32); 50] = [
    (0.93, 1.07), //  0 Cinderfox
    (1.41, 0.66), //  1 Shadepaw
    (1.24, 0.80), //  2 Runewisp
    (0.84, 1.08), //  3 Thornhide
    (0.99, 0.99), //  4 Misttail
    (0.93, 1.12), //  5 Voltkit
    (0.95, 1.05), //  6 Frostmole
    (1.10, 0.90), //  7 Sunhound
    (1.08, 0.91), //  8 Tidemink
    (0.99, 0.99), //  9 Prismink
    (0.86, 1.17), // 10 Flintfinch
    (0.88, 1.11), // 11 Hookbill
    (1.44, 0.65), // 12 Sleetjaw
    (1.07, 0.90), // 13 Duskquill
    (0.88, 1.09), // 14 Jolthare
    (1.12, 0.85), // 15 Glimmerbell
    (1.00, 0.92), // 16 Cinderclaw
    (0.96, 1.07), // 17 Tinkertusk
    (0.96, 1.01), // 18 Miretoad
    (0.99, 1.01), // 19 Starweaver
    (0.68, 1.46), // 20 Kestrel
    (1.03, 0.92), // 21 Rumblehorn
    (1.17, 0.84), // 22 Sootwhisker
    (1.01, 0.95), // 23 Borealis
    (1.11, 0.89), // 24 Nightlynx
    (0.85, 1.14), // 25 Ironpaw
    (1.00, 0.97), // 26 Rimebull
    (0.86, 1.10), // 27 Gritfang
    (0.84, 1.11), // 28 Cragbeaver
    (0.99, 0.99), // 29 Vesperwing
    (1.08, 0.89), // 30 Kettleshell
    (1.33, 0.71), // 31 Snapjaws
    (0.71, 1.31), // 32 Honeygrit
    (1.13, 0.85), // 33 Quillstride
    (0.89, 1.10), // 34 Glassveil
    (0.91, 1.06), // 35 Echojay
    (0.95, 1.04), // 36 Flickerfang
    (1.16, 0.87), // 37 Sootbarrel
    (1.01, 0.98), // 38 Gossamer
    (1.26, 0.79), // 39 Loommoth
    (0.88, 1.12), // 40 Clockowl
    (0.85, 1.19), // 41 Spitjet
    (0.75, 1.31), // 42 Pebblepop
    (0.99, 1.03), // 43 Snapclaw
    (0.81, 1.14), // 44 Puffguard
    (0.94, 0.98), // 45 Bunkercrab
    (1.45, 0.65), // 46 Tuskram
    (1.05, 0.95), // 47 Chinchime
    (0.96, 1.06), // 48 Axlbloom
    (1.19, 0.84), // 49 Quirkybill
];

const TRAIN_AURA: [(f32, f32); 50] = [
    (0.91, 1.09), //  0 Cinderfox
    (1.02, 0.97), //  1 Shadepaw
    (1.16, 0.86), //  2 Runewisp
    (1.09, 0.90), //  3 Thornhide
    (0.84, 1.18), //  4 Misttail
    (1.22, 0.81), //  5 Voltkit
    (0.90, 1.11), //  6 Frostmole
    (1.10, 0.90), //  7 Sunhound
    (1.13, 0.89), //  8 Tidemink
    (0.89, 1.11), //  9 Prismink
    (1.01, 0.99), // 10 Flintfinch
    (0.80, 1.21), // 11 Hookbill
    (1.14, 0.88), // 12 Sleetjaw
    (0.91, 1.10), // 13 Duskquill
    (1.06, 0.92), // 14 Jolthare
    (1.05, 0.95), // 15 Glimmerbell
    (1.16, 0.85), // 16 Cinderclaw
    (1.03, 0.96), // 17 Tinkertusk
    (1.10, 0.89), // 18 Miretoad
    (1.17, 0.84), // 19 Starweaver
    (0.89, 1.11), // 20 Kestrel
    (1.23, 0.79), // 21 Rumblehorn
    (1.35, 0.73), // 22 Sootwhisker
    (1.04, 0.97), // 23 Borealis
    (0.97, 1.04), // 24 Nightlynx
    (0.89, 1.11), // 25 Ironpaw
    (0.88, 1.10), // 26 Rimebull
    (1.01, 0.98), // 27 Gritfang
    (0.70, 1.38), // 28 Cragbeaver
    (1.23, 0.81), // 29 Vesperwing
    (1.14, 0.87), // 30 Kettleshell
    (1.22, 0.81), // 31 Snapjaws
    (0.80, 1.21), // 32 Honeygrit
    (0.98, 1.02), // 33 Quillstride
    (0.68, 1.42), // 34 Glassveil
    (0.74, 1.33), // 35 Echojay
    (0.95, 1.04), // 36 Flickerfang
    (1.13, 0.87), // 37 Sootbarrel
    (1.07, 0.93), // 38 Gossamer
    (0.98, 1.02), // 39 Loommoth
    (0.87, 1.14), // 40 Clockowl
    (0.99, 1.00), // 41 Spitjet
    (0.84, 1.17), // 42 Pebblepop
    (1.07, 0.94), // 43 Snapclaw
    (0.87, 1.13), // 44 Puffguard
    (0.99, 1.01), // 45 Bunkercrab
    (1.18, 0.85), // 46 Tuskram
    (1.01, 0.98), // 47 Chinchime
    (0.93, 1.06), // 48 Axlbloom
    (0.84, 1.16), // 49 Quirkybill
];

impl PetArena {
    pub(super) fn can_be_hit(&self, to: usize) -> bool {
        let p = &self.players[to];
        p.respawn <= 0.0 && !p.busy && p.hp > 0.0
            && (self.kind == 0 || p.selected || self.time < DRAFT)
    }
    /// Every hit on a champion: defence, shields, health, then what follows
    /// from being hit.
    pub(super) fn deal_damage(&mut self, to: usize, hit: Hit, events: &mut Vec<Value>) -> Landed {
        if !self.can_be_hit(to)
            || self.players[to].effects.untouchable()
            || !hit.raw.is_finite()
            || hit.raw <= 0.0
        {
            return Landed { blocked: true, ..Landed::default() };
        }
        // Flickerfang R (1v1 Silk Thunderdome): outsiders and duelists are phased out from each other!
        let from_champ = match hit.origin {
            Origin::Champion(from) => Some(from),
            _ => None,
        };
        if !self.same_duel_realm(to, from_champ) {
            return Landed { blocked: true, ..Landed::default() };
        }
        let stats = self.players[to].stats();
        let defence = match hit.kind {
            DamageType::Physical => stats.armor,
            DamageType::Magic => stats.resist,
            DamageType::True => 0.0,
        }
        .max(0.0);
        let pierce = match hit.origin {
            Origin::Champion(from) => hit.pierce.max(self.item_pierce(from, hit.kind)),
            Origin::Tower(_) if self.duel() => hit.pierce.max(0.45),
            _ => hit.pierce,
        };
        let mut amount = hit.raw * mitigation(defence, pierce);
        // Kettleshell R (Reverse-Polarity Dome): allies inside flip 22.5% of incoming enemy damage
        // into healing (45% net mitigation instead of double-dipping to 90%).
        let mut dome_flip: Option<(usize, f32)> = None;
        if !hit.redirected && matches!(hit.origin, Origin::Champion(_)) {
            if let Some(dome_owner) = self.inversion_dome_for(to, true) {
                let flipped = amount * 0.225;
                amount -= flipped;
                dome_flip = Some((dome_owner, flipped));
            }
        }
        if let Origin::Champion(from) = hit.origin {
            if (self.short || self.is_crown_train()) && self.kind == 1 {
                let (dealt, _) = self.one_lane_combat_aura(self.players[from].champ);
                let (_, taken) = self.one_lane_combat_aura(self.players[to].champ);
                amount *= dealt * taken;
            }
            if self.players[from].has_augment(2, 1)
                && self.players[to].hp / stats.health.max(1.0) <= AUGMENT_EXECUTE_THRESHOLD
            {
                amount *= AUGMENT_EXECUTE_BONUS;
            }
            let cut = self.players[from].effects.mark(TAG_MUTED).map_or(0.0, |m| m.strength)
                .max(self.players[from].effects.mark(TAG_STORM_WEAK).map_or(0.0, |m| m.strength));
            if cut > 0.0 {
                amount *= (1.0 - cut).max(0.0);
            }
            if self.players[from].kit.scale_left > 0.0 && self.players[from].kit.scale_mult < 0.8 {
                // Chinchime Shrink Ray: shrunk enemies deal 35% less damage.
                amount *= 0.65;
            }
        }
        let now = self.time;
        let tether = if matches!(hit.origin, Origin::Champion(_)) && !hit.redirected {
            let victim_team = self.players[to].team;
            self.players.iter().enumerate()
                .find(|(index, p)| *index != to && p.team == victim_team
                    && p.has_item(ItemEffect::Tether) && p.in_play()
                    && !p.effects.untouchable()
                    && p.bond_ally.is_some_and(|(ally, until)| ally == to && now < until)
                    && p.hp > p.stats().health * TETHER_MIN_HP
                    && distance(p, &self.players[to]) <= TETHER_RANGE)
                .map(|(sup, _)| (sup, amount * TETHER_REDIRECT))
        } else { None };
        if let Some((_, share)) = tether {
            amount -= share;
        }
        let shieldbreak = match hit.origin {
            Origin::Champion(from) => !hit.proc
                && self.players[to].effects.shield() > 0.0
                && ((hit.cast == CAST_BASIC && self.players[from].has_item(ItemEffect::Shieldbreak))
                    || (hit.kind == DamageType::Physical
                        && self.players[from].has_item_class(ItemEffect::Shieldbreak, "Attack"))
                    || (hit.kind == DamageType::Magic
                        && self.players[from].has_item_class(ItemEffect::Shieldbreak, "Spell"))),
            _ => false,
        };
        let veiled = amount - self.veil_absorb(to, amount, hit.kind);
        let after_veil = amount - veiled;
        let victim = &mut self.players[to];
        let (shield, raw_post_shield) = if shieldbreak {
            let factor = 1.0 + SHIELDBREAK_SHARE;
            let popped = victim.effects.absorb(after_veil * factor);
            (veiled + popped, (after_veil - popped / factor).max(0.0))
        } else {
            let popped = victim.effects.absorb(after_veil);
            (veiled + popped, (after_veil - popped).max(0.0))
        };
        let mut health = raw_post_shield.min(victim.hp);
        if victim.kit.death_debt_left > 0.0
            && !matches!(hit.origin, Origin::Fountain)
            && victim.hp - raw_post_shield < 1.0
        {
            let allowed = (victim.hp - 1.0).max(0.0);
            let deferred = (raw_post_shield - allowed).max(0.0);
            victim.kit.death_debt_stored += deferred;
            health = allowed;
        }
        victim.hp -= health;
        if victim.kit.mortal_vial_left > 0.0 && !hit.proc && (health + shield) > 0.0 {
            victim.kit.mortal_vial_stored += health + shield;
        }
        victim.recall = 0.0;
        victim.hurt_at = now;
        victim.undo = None;
        victim.recap.retain(|record| now - record.at <= RECAP_SECONDS);
        victim.recap.push(DamageRecord { at: now, origin: hit.origin, cast: hit.cast,
            amount: health + shield, kind: hit.kind });
        let killed = victim.hp <= 0.0;
        if !killed {
            if let Some((dome_owner, flipped)) = dome_flip {
                let restored = Self::heal_one(&mut self.players[to], flipped);
                let p = &self.players[to];
                events.push(json!({"kind":"crownfall_inversion","mode":"dmg_flip",
                    "seat":self.players[dome_owner].seat,"target":p.seat,
                    "x":p.runner.x,"z":p.runner.z,"amount":restored.max(flipped)}));
            }
        }
        self.tally_hit(to, hit.origin, hit.kind, health + shield);
        if let Origin::Champion(from) = hit.origin {
            self.after_champion_hit(from, to, hit, amount, health, shield, events);
        }
        if let Some((sup, share)) = tether {
            if share > 0.0 {
                let mut redirected = Hit::new(share, DamageType::True, hit.origin, CAST_ITEM);
                redirected.proc = true;
                redirected.redirected = true;
                self.deal_damage(sup, redirected, events);
            }
        }
        // Gossamer R (Twin Fate Tether): echo 45% of non-redirected damage to tethered partner!
        if !hit.redirected && !self.echoing_tether && health + shield > 0.0 {
            let echo_partners: Vec<usize> = self.fate_tethers.iter()
                .filter_map(|t| match (t.a_champ, t.b_champ) {
                    (Some(a), Some(b)) if a == to => Some(b),
                    (Some(a), Some(b)) if b == to => Some(a),
                    _ => None,
                })
                .collect();
            if !echo_partners.is_empty() {
                self.echoing_tether = true;
                let echo_amt = (health + shield) * 0.45;
                for partner in echo_partners {
                    let mut echo_hit = Hit::new(echo_amt, DamageType::True, hit.origin, CAST_ITEM);
                    echo_hit.proc = true;
                    echo_hit.redirected = true;
                    self.deal_damage(partner, echo_hit, events);
                    let px = self.players[partner].runner.x;
                    let pz = self.players[partner].runner.z;
                    events.push(json!({"kind":"crownfall_tether_echo","seat":self.players[partner].seat,
                        "x":px,"z":pz,"damage":echo_amt}));
                }
                self.echoing_tether = false;
            }
        }
        let landed = Landed { health, shield, blocked: false, killed };
        if health + shield > 0.0 {
            self.on_train_champion_damaged(to);
        }
        if !killed {
            if shield > 0.0 { self.check_barkskin_pulse(to, events); }
            self.ember_check(to, events);
        }
        if killed && !hit.defer_ko {
            let (finisher, cause) = match hit.origin {
                Origin::Champion(from) => (Some(from), "champion"),
                Origin::Tower(_) => (None, "tower"),
                Origin::Pet => (None, "minion"),
                Origin::Spar | Origin::Fountain | Origin::Creature => (None, "other"),
            };
            if self.ko_deferred {
                self.pending_ko.push((to, finisher, cause));
            } else {
                self.knock_out(to, finisher, cause, events);
            }
        }
        landed
    }
    fn after_champion_hit(&mut self, from: usize, to: usize, hit: Hit, amount: f32, health: f32,
        shield: f32, events: &mut Vec<Value>) {
        let attacker = self.players[from].seat;
        let champ = self.players[from].champ;
        let team = self.players[from].team;
        let enemy = team != self.players[to].team;
        // Snapclaw Passive (Cooldown Vampire): abilities & attacks siphon cooldown momentum from enemy champions!
        // Own Q/W/E cooldown refund has a 0.45 s internal cooldown so AoE hits cannot reset kits instantaneously.
        if champ == SNAPCLAW && enemy && !hit.proc && hit.cast < CAST_BASIC {
            self.players[to].kit.siphon_left = self.players[to].kit.siphon_left.max(1.45);
            if self.players[from].kit.siphon_icd <= 0.0 {
                self.players[from].kit.siphon_icd = 1.25;
                for slot in 0..3 {
                    self.players[from].cooldown[slot] = (self.players[from].cooldown[slot] - 0.35).max(0.0);
                }
            }
            events.push(json!({"kind":"crownfall_passive","passive":"cooldown_siphon",
                "seat":attacker,"target":self.players[to].seat,
                "x":self.players[to].runner.x,"z":self.players[to].runner.z}));
        }
        if self.kind == 1 && self.time >= DRAFT && enemy {
            let victim_team = self.players[to].team;
            let victim_at = (self.players[to].runner.x, self.players[to].runner.z);
            let attacker_at = (self.players[from].runner.x, self.players[from].runner.z);
            // A defender hurt inside its tower's range calls the tower onto
            // the attacker, wherever the attacker stands.
            let until = self.time + TOWER_CALL_SECONDS;
            for tower in self.towers.iter_mut().filter(|tower| tower.team == victim_team
                && tower.hp > 0.0
                && (tower.x - victim_at.0).hypot(tower.z - victim_at.1) < TOWER_RANGE) {
                // A tower already on a champion stays on it: a second
                // attacker does not pull it off the first.
                if !matches!(tower.target, Some(TowerTarget::Champion(seat)) if seat != attacker) {
                    tower.called = Some((attacker, until));
                }
                self.players[from].tower_aggro_until = self.time + 3.0;
            }
            for minion in &mut self.minions {
                if minion.team == victim_team && minion.hp > 0.0
                    && (minion.x - victim_at.0).hypot(minion.z - victim_at.1) < 7.0
                    && (minion.x - attacker_at.0).hypot(minion.z - attacker_at.1) < 5.5 {
                    minion.aggro = Some((attacker, self.time + 1.0, 5.5));
                }
            }
        }
        let now = self.time;
        self.players[from].effects.remove(EffectKind::HomeRun);
        let victim = &mut self.players[to];
        if enemy {
            victim.touched.retain(|(seat, _)| *seat != attacker);
            victim.touched.push((attacker, now));
            victim.effects.remove(EffectKind::HomeRun);
            victim.effects.apply(Effect::timed(EffectKind::Reveal, REVEAL_ON_HIT));
        }
        victim.last_hit = Some(from);
        victim.action_n = victim.action_n.wrapping_add(1);
        victim.cast = 5;
        events.push(json!({"kind":"pet_arena_hit","seat":attacker,
            "champ":champ,"cast":hit.cast,
            "victim":victim.seat,"amount":amount,"raw":hit.raw,"type":hit.kind.name(),
            "health_damage":health,"shield_damage":shield,
            "x":victim.runner.x,"z":victim.runner.z}));
        if enemy && self.kind == 1 {
            let holder = &self.players[from];
            if hit.cast != CAST_BURN && holder.effects.has(EffectKind::Kindle) {
                let tier = buff_tier_from_strength(holder.effects.strongest(EffectKind::Kindle));
                let burn = Effect::new(EffectKind::Burn, Some(attacker), TAG_KINDLE,
                    KINDLE_SECONDS, kindle_burn_for_tier(holder.level, tier));
                self.players[to].effects.apply(burn);
            }
            // Summit 5v5 Glacier Drake Soul & Elder Frostwyrm combat procs (never recurse on burn/passive ticks).
            if hit.cast != CAST_BURN && hit.cast != CAST_PASSIVE {
                let soul = self.players[from].drake_soul;
                let soul_ready = self.players[from].drake_soul_cd <= 0.0;
                if let Some(elem) = soul.filter(|_| soul_ready) {
                    match elem {
                        DrakeElement::Hearthfire => {
                            let st = self.players[from].stats();
                            let burst = 65.0 + st.attack * 0.18 + st.spell * 0.15;
                            let (vx, vz) = (self.players[to].runner.x, self.players[to].runner.z);
                            let atk_team = self.players[from].team;
                            self.players[from].drake_soul_cd = 3.0;
                            let victims: Vec<usize> = self.players.iter().enumerate()
                                .filter(|(_, e)| e.team != atk_team && e.in_play()
                                    && (e.runner.x - vx).hypot(e.runner.z - vz) <= 3.2)
                                .map(|(i, _)| i)
                                .collect();
                            for vi in victims {
                                let mut sh = Hit::new(burst, DamageType::Magic, Origin::Champion(from), CAST_PASSIVE)
                                    .deferred();
                                sh.proc = true;
                                let res = self.deal_damage(vi, sh, events);
                                if res.killed {
                                    if self.ko_deferred {
                                        self.pending_ko.push((vi, Some(from), "drake_soul"));
                                    } else {
                                        self.knock_out(vi, Some(from), "drake_soul", events);
                                    }
                                }
                            }
                        }
                        DrakeElement::Gale => {
                            self.players[from].effects.apply(Effect::new(
                                EffectKind::Haste, None, TAG_MAP, 2.5, 0.22,
                            ));
                            self.players[from].drake_soul_cd = 6.0;
                        }
                        DrakeElement::Aurora => {
                            let st = self.players[from].stats();
                            let missing = (st.health - self.players[from].hp).max(0.0);
                            let heal_amt = (missing * 0.05 + 25.0).max(25.0);
                            self.heal(from, heal_amt);
                            let p = &mut self.players[from];
                            p.mana = (p.mana + 20.0).min(st.mana);
                            p.drake_soul_cd = 2.0;
                        }
                        DrakeElement::Glacier => {}
                    }
                }
                if self.players[from].elder_left > 0.0 && self.players[to].in_play() {
                    let level = self.players[from].level;
                    let burn_dps = (35.0 + 4.0 * f32::from(level)) / 3.0;
                    self.players[to].effects.apply(Effect::new(
                        EffectKind::Burn, Some(attacker), TAG_MAP, 3.0, burn_dps,
                    ));
                    let vmax = self.players[to].stats().health;
                    if self.players[to].hp > 0.0 && self.players[to].hp <= vmax * ELDER_EXECUTE_SHARE {
                        let exec_raw = self.players[to].hp + 50.0;
                        let mut ex = Hit::new(exec_raw, DamageType::True, Origin::Champion(from), CAST_PASSIVE)
                            .deferred();
                        ex.proc = true;
                        let res = self.deal_damage(to, ex, events);
                        if res.killed {
                            if self.ko_deferred {
                                self.pending_ko.push((to, Some(from), "elder_frostwyrm"));
                            } else {
                                self.knock_out(to, Some(from), "elder_frostwyrm", events);
                            }
                        }
                    }
                }
            }
            self.item_after_hit(from, to, hit, health + shield, events);
            self.passives_after_hit(from, to, hit, events);
            // Loommoth R (Umbral Mark): store damage dealt while mark is active.
            if champ == LOOMMOTH && hit.cast != CAST_PASSIVE {
                if let Some((victim, left, stored)) = &mut self.players[from].kit.umbral_mark {
                    if *victim == to && *left > 0.0 {
                        *stored += health + shield;
                    }
                }
            }
        }
    }
    /// Knock-outs held back while every champion takes its turn in a tick,
    /// so two who finish each other on one tick both go down and both score.
    pub(super) fn flush_knock_outs(&mut self, events: &mut Vec<Value>) {
        let mut pending = std::mem::take(&mut self.pending_ko);
        if self.turn.wrapping_add(self.seed) % 2 == 1 { pending.reverse(); }
        for (to, finisher, cause) in pending {
            if self.players[to].respawn <= 0.0 { self.knock_out(to, finisher, cause, events); }
        }
    }
    /// One-lane Showdown mode combat balance aura (smoothly scales across 1v1..5v5+).
    /// Leaves 5v5 Summit and 4v4 Clash untouched (1.0, 1.0).
    pub(super) fn one_lane_combat_aura(&self, champ: usize) -> (f32, f32) {
        if self.kind != 1 {
            return (1.0, 1.0);
        }
        let id = champ % CHAMPIONS.len();
        if self.is_crown_train() {
            return TRAIN_AURA[id];
        }
        if !self.short {
            return (1.0, 1.0);
        }
        match self.side {
            0 | 1 => DUEL_AURA[id],
            2 => RUSH2_AURA[id],
            _ => RUSH3_AURA[id],
        }
    }
    /// One-lane sustain aura on combat heals and shields (fountain uses `heal_one` directly).
    pub(super) fn one_lane_sustain_aura(&self) -> f32 {
        if !self.short || self.kind != 1 {
            1.0
        } else {
            match self.side {
                0 | 1 => 0.65,
                2 => 0.60,
                _ => 0.56,
            }
        }
    }
    /// Returns the owner index of an active Kettleshell `InversionDome` covering `to`
    /// (`allied = true` for friendly dome, `false` for enemy dome).
    pub(super) fn inversion_dome_for(&self, to: usize, allied: bool) -> Option<usize> {
        let p = &self.players[to];
        self.zones.iter()
            .find(|z| z.kind == ZoneKind::InversionDome && z.landed
                && (self.players[z.owner].team == p.team) == allied
                && (z.x - p.runner.x).hypot(z.z - p.runner.z) <= z.radius + 0.35)
            .map(|z| z.owner)
    }
    /// Restores health and returns what was restored. A wounded champion
    /// receives less; nothing goes past maximum health. Inside an enemy
    /// Kettleshell InversionDome, healing flips into damage!
    pub(super) fn heal(&mut self, to: usize, amount: f32) -> f32 {
        if !amount.is_finite() || amount <= 0.0 {
            return 0.0;
        }
        let scaled = amount * self.one_lane_sustain_aura();
        if scaled > 0.0
            && !self.players[to].effects.untouchable()
            && self
                .inversion_dome_for(to, false)
                .is_some_and(|dome_owner| self.same_duel_realm(to, Some(dome_owner)))
        {
            let resist = self.players[to].stats().resist.max(0.0);
            let dmg = scaled * mitigation(resist, 0.0);
            let p = &mut self.players[to];
            if p.respawn <= 0.0 && p.hp > 1.0 {
                p.hp = (p.hp - dmg).max(1.0);
            }
            return 0.0;
        }
        Self::heal_one(&mut self.players[to], scaled)
    }
    pub(super) fn heal_one(p: &mut Fighter, amount: f32) -> f32 {
        if p.respawn > 0.0 || p.hp <= 0.0 || !amount.is_finite() || amount <= 0.0 { return 0.0; }
        let amount = amount * if p.effects.has(EffectKind::Wound) { WOUND_SHARE } else { 1.0 };
        let healed = amount.min((p.stats().health - p.hp).max(0.0));
        p.hp += healed;
        healed
    }
    /// Adds a shield cut to fit under the cap of half the wearer's maximum
    /// health, and returns what was added.
    pub(super) fn add_shield(&mut self, to: usize, amount: f32, seconds: f32, source: Option<u8>,
        tag: u8) -> f32 {
        let scaled = amount * self.one_lane_sustain_aura();
        let p = &mut self.players[to];
        if p.respawn > 0.0 || scaled <= 0.0 { return 0.0; }
        let room = (p.stats().health * SHIELD_CAP_SHARE - p.effects.shield()).max(0.0);
        let added = scaled.min(room);
        if added > 0.0 {
            p.effects.apply(Effect::new(EffectKind::Shield, source, tag, seconds, added));
        }
        added
    }
    /// Applies one control effect. An untouchable champion takes no new
    /// control; one that is down takes none. Returns the seconds it will
    /// last, or nothing when it did not land.
    pub(super) fn apply_control(&mut self, to: usize, from: Option<usize>, tag: u8,
        control: Control, push: (f32, f32), events: &mut Vec<Value>) -> Option<f32> {
        if !self.can_be_hit(to) || self.players[to].effects.untouchable()
            || control.seconds <= 0.0 {
            return None;
        }
        if !self.same_duel_realm(to, from) {
            return None;
        }
        let source = from.map(|from| self.players[from].seat);
        let enemy = from.is_some_and(|from| self.players[from].team != self.players[to].team);
        let now = self.time;
        let mut effect = Effect::new(control.kind, source, tag, control.seconds, control.strength);
        let push = if control.kind == EffectKind::Knock
            && self.players[to].kit.scale_left > 0.0
            && self.players[to].kit.scale_mult < 0.8
        {
            // Chinchime Shrink Ray: shrunk enemies get knocked 2x as far!
            (push.0 * 2.0, push.1 * 2.0)
        } else {
            push
        };
        effect.push = push;
        let victim = &mut self.players[to];
        // A stun or knock (knock-up/knockback/pull) interrupts any mid-air dash;
        // if interrupted while crossing a wall, eject onto the nearest open ground.
        let mut interrupted_travel = false;
        if matches!(control.kind, EffectKind::Stun | EffectKind::Knock)
            && victim.kit.travel.is_some()
        {
            victim.kit.travel = None;
            interrupted_travel = true;
        }
        let kept = victim.effects.apply(effect);
        victim.recall = 0.0;
        if interrupted_travel && self.time >= DRAFT {
            let at = (self.players[to].runner.x, self.players[to].runner.z);
            let out = if self.layout().in_wall(at.0, at.1, 0.45) {
                self.layout().walk_target(at)
            } else {
                at
            };
            let safe = self.paths.keep_out(out, out);
            self.players[to].runner.x = safe.0;
            self.players[to].runner.z = safe.1;
        }
        let victim = &mut self.players[to];
        if enemy && matches!(control.kind, EffectKind::Stun | EffectKind::Root
            | EffectKind::Knock | EffectKind::Silence | EffectKind::Taunt) {
            victim.cc_recap.retain(|&(at, _)| now - at <= RECAP_SECONDS);
            victim.cc_recap.push((now, kept.left));
        }
        if let (true, Some(seat)) = (enemy, source) {
            victim.touched.retain(|(other, _)| *other != seat);
            victim.touched.push((seat, now));
        }
        let (seat, x, z) = (victim.seat, victim.runner.x, victim.runner.z);
        if control.kind.hard_control() { self.cancel_attack(to); }
        if let (true, Some(from)) = (enemy && matches!(control.kind, EffectKind::Knock
            | EffectKind::Root), from) {
            self.catch_of_the_day(from, events);
        }
        if let (true, Some(from)) = (enemy && control.kind == EffectKind::Root, from) {
            self.winters_grace(from, events);
        }
        // Gossamer R (Twin Fate Tether): echo 45% CC duration to tethered partner!
        if !self.echoing_tether && enemy && matches!(control.kind, EffectKind::Stun | EffectKind::Root | EffectKind::Slow) {
            let echo_partners: Vec<usize> = self.fate_tethers.iter()
                .filter_map(|t| match (t.a_champ, t.b_champ) {
                    (Some(a), Some(b)) if a == to => Some(b),
                    (Some(a), Some(b)) if b == to => Some(a),
                    _ => None,
                })
                .collect();
            if !echo_partners.is_empty() {
                self.echoing_tether = true;
                let echo_ctrl = Control {
                    kind: control.kind,
                    seconds: (control.seconds * 0.45).max(0.25),
                    strength: control.strength,
                };
                for partner in echo_partners {
                    self.apply_control(partner, from, tag, echo_ctrl, (0.0, 0.0), events);
                }
                self.echoing_tether = false;
            }
        }
        if enemy && control.kind.hard_control() {
            self.trigger_thick_mucus(to, events);
        }
        events.push(json!({"kind":if control.kind == EffectKind::Stun { "crownfall_stun" }
                else { "crownfall_control" },
            "control":control.kind.code(),"seat":source,"victim":seat,
            "seconds":kept.left,"strength":control.strength,"x":x,"z":z}));
        if enemy && matches!(control.kind, EffectKind::Stun | EffectKind::Knock | EffectKind::Root | EffectKind::Taunt)
            && self.players[to].has_item(ItemEffect::Permafrost)
            && now >= self.players[to].permafrost_burst_at {
            self.players[to].permafrost_burst_at = now + PERMAFROST_COOLDOWN;
            let dmg = PERMAFROST_BASE + PERMAFROST_HP * self.players[to].stats().health;
            let victim_team = self.players[to].team;
            for target in self.champions_near(victim_team, true, (x, z), PERMAFROST_BURST_RANGE) {
                self.proc_hit(to, target, dmg, DamageType::Magic, GLACIER_AEGIS, events);
            }
            if self.time >= DRAFT {
                self.blast_awake_pets(to, (x, z), PERMAFROST_BURST_RANGE, dmg, events);
            }
        }
        if let (true, Some(from)) = (enemy && matches!(control.kind, EffectKind::Slow
            | EffectKind::Root | EffectKind::Stun | EffectKind::Knock | EffectKind::Taunt), from) {
            if self.players[from].has_item(ItemEffect::Resonance)
                && now >= self.players[from].resonance_ready_at {
                self.players[from].resonance_ready_at = now + RESONANCE_COOLDOWN;
                let caster_team = self.players[from].team;
                let stats = self.players[from].stats();
                let (dmg, kind, item) =
                    if self.players[from].has_item_class(ItemEffect::Resonance, "Spell") {
                        (
                            RESONANCE_DAMAGE_BASE + RESONANCE_SPELL * stats.spell,
                            DamageType::Magic,
                            RESONANCE_ROD,
                        )
                    } else {
                        (
                            RESONANCE_DAMAGE_BASE + RESONANCE_ATTACK * stats.attack,
                            DamageType::Physical,
                            RESONANCE_ROD_AD,
                        )
                    };
                for target in self.champions_near(caster_team, true, (x, z), RESONANCE_RADIUS) {
                    self.proc_hit(from, target, dmg, kind, item, events);
                    self.apply_control(target, Some(from), TAG_ITEM, Control {
                        kind: EffectKind::Slow, seconds: RESONANCE_SLOW_SECONDS,
                        strength: RESONANCE_SLOW,
                    }, (0.0, 0.0), events);
                }
                if self.time >= DRAFT {
                    self.blast_awake_pets(from, (x, z), RESONANCE_RADIUS, dmg, events);
                }
            }
        }
        if let (true, Some(from)) = (enemy && matches!(control.kind, EffectKind::Slow
            | EffectKind::Root | EffectKind::Stun | EffectKind::Silence | EffectKind::Knock | EffectKind::Taunt),
            from) {
            if self.players[from].has_item(ItemEffect::Chorus)
                && now >= self.players[from].chorus_ready_at {
                self.players[from].chorus_ready_at = now + CHORUS_COOLDOWN;
                let caster = &self.players[from];
                let (caster_team, caster_seat, caster_at) = (caster.team, caster.seat,
                    (caster.runner.x, caster.runner.z));
                let heal_amount = CHORUS_HEAL_BASE + CHORUS_HEAL_SPELL * caster.stats().spell;
                let allies = self.champions_near(caster_team, false, caster_at, CHORUS_RANGE);
                if let Some(lowest) = allies.iter().copied().min_by(|&a, &b| {
                    let (pa, pb) = (&self.players[a], &self.players[b]);
                    let (full_a, full_b) = (pa.hp >= pa.stats().health, pb.hp >= pb.stats().health);
                    full_a.cmp(&full_b).then_with(|| pa.hp.total_cmp(&pb.hp))
                }) {
                    let healed = self.support_heal(from, lowest, heal_amount);
                    if healed > 0.0 {
                        let target = &self.players[lowest];
                        events.push(json!({"kind":"pet_arena_support","seat":caster_seat,
                            "target":target.seat,"effect":"mend","healed":healed,"shielded":0.0,
                            "x":target.runner.x,"z":target.runner.z}));
                    }
                }
                for ally in allies {
                    self.players[ally].effects.apply(Effect::new(EffectKind::Haste,
                        Some(caster_seat), TAG_CHORUS, CHORUS_HASTE_SECONDS, CHORUS_HASTE));
                }
            }
        }
        Some(kept.left)
    }
    /// Runs every champion's effects down a tick and carries out the burns
    /// and mends that fall due.
    pub(super) fn step_effects(&mut self, dt: f32, events: &mut Vec<Value>) {
        for index in 0..self.players.len() {
            let pulses = self.players[index].effects.tick(dt);
            for pulse in pulses {
                match pulse {
                    Pulse::Burn { source, tag, amount } => {
                        let origin = source.and_then(|seat|
                            self.players.iter().position(|p| p.seat == seat))
                            .map_or(Origin::Fountain, Origin::Champion);
                        let kind = if tag == TAG_BLEED { DamageType::Physical }
                            else if tag == TAG_SCORCH { DamageType::True }
                            else { DamageType::Magic };
                        self.deal_damage(index, Hit::new(amount, kind, origin,
                            CAST_BURN), events);
                    }
                    Pulse::Mend { amount, tag, .. } => {
                        self.heal(index, amount);
                        if tag == TAG_FLASK {
                            let p = &mut self.players[index];
                            p.mana = (p.mana + amount * FLASK_MANA / FLASK_HEALTH)
                                .min(p.stats().mana);
                        }
                    }
                }
            }
        }
    }
    /// Health off a pet. The champion who lands the last hit is paid.
    pub(super) fn damage_pet(&mut self, minion: usize, amount: f32, by: Option<usize>,
        events: &mut Vec<Value>) -> bool {
        if self.minions[minion].hp <= 0.0 || !amount.is_finite() || amount <= 0.0 { return false; }
        let camp = self.minions[minion].camp.map(|(camp, _)| usize::from(camp));
        // Neutral monsters (Dragon/Baron/jungle camps) stay phased out for duelists inside Mantisnip's Silk Thunderdome!
        if camp.is_some() {
            if let Some(attacker) = by {
                if self.duel_realms.iter().any(|r| r.left > 0.0 && (r.owner == attacker || r.victim == Some(attacker))) {
                    return false;
                }
            }
        }
        let amount = match (camp, by) {
            (Some(_), Some(by)) => {
                self.camp_struck(minion, by);
                amount * self.camp_damage_share(by)
            }
            (None, Some(by)) => {
                self.answer_from_pile(minion, by);
                amount
            }
            _ => amount,
        };
        let m = &mut self.minions[minion];
        let dealt = amount.min(m.hp);
        m.hp -= dealt;
        let (m_id, x, z, kind, dead) = (m.id, m.x, m.z, m.kind, m.hp <= 0.0);
        events.push(json!({"kind":"pet_minion_hit","seat":by.map(|by| self.players[by].seat),
            "id":m_id,"x":x,"z":z,"damage":dealt}));
        if kind.is_courier() {
            if !dead {
                self.on_courier_hit(m_id);
            } else if let Some(by) = by {
                self.on_courier_killed(m_id, kind, (x, z), by, events);
            }
            return dead;
        }
        if let (true, Some(by)) = (dead, by) {
            let gold = if camp.is_none() { Self::pet_pay(kind.stats().gold, self.tuning.pet_gold) } else { kind.stats().gold };
            let p = &mut self.players[by];
            p.last_hits = p.last_hits.saturating_add(1);
            p.earn(gold);
            if camp.is_none() { p.tally.pet_gold += u32::from(gold); }
            events.push(json!({"kind":"pet_minion_farm","seat":p.seat,
                "count":1,"gold":gold,"pet":kind.code(),"x":x,"z":z}));
            self.charm_on_last_hit(by, (x, z), events);
            if let Some(camp) = camp.filter(|camp| self.camp_creatures(*camp) == 0) {
                self.camp_cleared(camp, by, (x, z), events);
            }
        }
        dead
    }
    /// Health off a pet from a tower shot or another pet, which pays nobody.
    pub(super) fn wear_pet(m: &mut Minion, amount: f32) -> f32 {
        let dealt = amount.min(m.hp).max(0.0);
        m.hp -= dealt;
        dealt
    }
    pub(super) fn overtime_share(&self) -> f32 {
        if self.short && self.time >= self.short_overtime_at() + 240.0 { 3.5 }
        else if self.short_overtime() { self.tuning.short_overtime_structure }
        else if self.short { 1.0 }
        else { self.pacing().overtime_structure_share(self.time - DRAFT) }
    }
    /// Health off a tower. With no enemy pet beside it a Clash tower takes a
    /// fifth of the damage.
    pub(super) fn damage_tower(&mut self, index: usize, amount: f32, events: &mut Vec<Value>) {
        if self.towers[index].hp <= 0.0
            || !self.tower_open(index)
            || !amount.is_finite()
            || amount <= 0.0
        {
            return;
        }
        let shielded = !self.tower_takes_hits_in_full(index);
        let amount = amount * self.overtime_share();
        let attacking_team = 1 - self.towers[index].team;
        let attacking_trailing = self.is_trailing(attacking_team);
        let t = &mut self.towers[index];
        let old_hp = t.hp;
        let old_plates = tower_plates(t);
        let share = if !shielded { 1.0 }
            else if self.is_crown_train() { TRAIN_GATE_BACKDOOR_SHARE }
            else if self.short { self.tuning.short_backdoor }
            else { BACKDOOR_SHARE };
        let t = &mut self.towers[index];
        t.hp = (t.hp - amount * share).max(0.0);
        let new_plates = tower_plates(t);
        events.push(json!({"kind":"crownfall_tower_hit","team":t.team,
            "lane":t.lane,"tier":t.tier,"x":t.x,"z":t.z,"hp":t.hp,
            "damage":old_hp-t.hp,"shielded":shielded}));
        let (team, lane, tier, x, z, destroyed) = (t.team, t.lane, t.tier, t.x, t.z, t.hp == 0.0);
        for plates_left in (new_plates..old_plates).rev() {
            let nearby = self.players.iter().enumerate().filter(|(_, player)|
                player.team != team && player.selected && player.respawn <= 0.0
                    && !player.busy
                    && (player.runner.x-x).hypot(player.runner.z-z) <= 10.0)
                .map(|(index, _)| index).collect::<Vec<_>>();
            let gold_each = if nearby.is_empty() { 0 } else { PLATE_GOLD / nearby.len() as u16 };
            let recipients = nearby.iter().map(|&player| self.players[player].seat)
                .collect::<Vec<_>>();
            for player in nearby { self.players[player].earn(gold_each); }
            events.push(json!({"kind":"crownfall_tower_plate","team":team,
                "x":x,"z":z,"plates_left":plates_left,"recipients":recipients,
                "gold_each":gold_each}));
        }
        if destroyed {
            self.tower_fell(index);
            events.push(json!({"kind":"crownfall_tower_down","team":team,
                "lane":lane,"tier":tier,"x":x,"z":z}));
            let tower_gold = if attacking_trailing {
                (f32::from(TOWER_GOLD) * (1.0 + COMEBACK_OBJECTIVE_BONUS)).round() as u16
            } else {
                TOWER_GOLD
            };
            for player in 0..self.players.len() {
                if self.players[player].team != team && self.players[player].selected {
                    self.players[player].earn(tower_gold);
                    self.gain_xp(player, TOWER_XP, events);
                }
            }
            if self.is_crown_train() {
                self.train.gate_pause = TRAIN_CHECKPOINT_PAUSE;
                for player in 0..self.players.len() {
                    if self.players[player].team != team && self.players[player].selected {
                        self.players[player].earn(TRAIN_CHECKPOINT_GOLD);
                        if self.players[player].in_play() {
                            let heal = self.players[player].stats().health * TRAIN_CHECKPOINT_HEAL_SHARE;
                            Self::heal_one(&mut self.players[player], heal);
                        }
                    }
                }
                events.push(json!({
                    "kind": "crowntrain_checkpoint_break",
                    "team": attacking_team,
                    "tier": tier,
                    "gold": TRAIN_CHECKPOINT_GOLD,
                    "x": x,
                    "z": z,
                }));
            }
        }
    }
    /// A champion's basic attack on a tower: Attack plus a share of Spell,
    /// never more than a twentieth of the tower in one hit.
    pub(super) fn attack_tower(&mut self, index: usize, player: usize, events: &mut Vec<Value>) {
        let amount = self.structure_hit(player, self.towers[index].max_hp);
        let before = self.towers[index].hp;
        self.damage_tower(index, amount, events);
        self.players[player].tally.structures += before - self.towers[index].hp;
        let (team, seat) = (self.players[player].team, self.players[player].seat);
        self.on_train_gate_hit(team, Some(seat), events);
    }
    pub(super) fn structure_hit(&self, player: usize, max_hp: f32) -> f32 {
        let cap = if self.short { self.tuning.short_hit_cap } else { STRUCTURE_HIT_CAP };
        let base = self.structure_attack(player).min(max_hp * cap);
        if self.is_crown_train() {
            base * TRAIN_CHAMP_STRUCT_SHARE
        } else {
            base
        }
    }
    /// Health off a Crown, under the same backdoor rule as a tower.
    pub(super) fn damage_crown(&mut self, target: usize, amount: f32, by: Option<usize>,
        events: &mut Vec<Value>) {
        if !self.crown_open(1 - target)
            || !amount.is_finite()
            || amount <= 0.0
            || self.crown_hp[target] <= 0.0
        {
            return;
        }
        let (x, z) = self.layout().crowns[target];
        // Rush's Crown opens only once both towers have been broken, so it
        // has no backdoor protection of its own. Crown Train requires the
        // Train docked at the Crown Station for full damage.
        let shielded = if self.is_crown_train() {
            !self.train_sieging_crown(target)
        } else {
            !self.short && !self.minions.iter().any(|m| m.team as usize == 1 - target
                && m.hp > 0.0 && (m.x - x).hypot(m.z - z) < BACKDOOR_RANGE)
        };
        let backdoor = if self.is_crown_train() { TRAIN_GATE_BACKDOOR_SHARE } else { BACKDOOR_SHARE };
        let damage = (amount * self.overtime_share() * if shielded { backdoor } else { 1.0 })
            .min(self.crown_hp[target]);
        self.crown_hp[target] -= damage;
        if let Some(by) = by {
            let tally = &mut self.players[by].tally;
            tally.structures += damage;
            tally.crown += damage;
            tally.broke_crown |= self.crown_hp[target] <= 0.0;
            let (team, seat) = (self.players[by].team, self.players[by].seat);
            self.on_train_gate_hit(team, Some(seat), events);
        }
        match by {
            Some(by) => events.push(json!({"kind":"pet_crown_hit","seat":self.players[by].seat,
                "team":1-target,"target":target,"hp":self.crown_hp[target],"damage":damage,
                "shielded":shielded,"x":x,"z":z})),
            None => events.push(json!({"kind":"crownfall_minion_crown_hit","team":1-target,
                "target":target,"hp":self.crown_hp[target],"damage":damage,
                "shielded":shielded,"x":x,"z":z})),
        }
    }
    /// Leaves a champion that would have gone down standing on one health.
    pub(super) fn spare(&mut self, index: usize) {
        let p = &mut self.players[index];
        p.hp += 1.0 - p.hp.min(1.0);
    }
    /// Spends a share of current health as an ability self-cost while above `floor_share`.
    pub(super) fn pay_health_cost(&mut self, index: usize, share: f32, floor_share: f32) {
        let max_hp = self.players[index].stats().health;
        let p = &mut self.players[index];
        if p.hp > max_hp * floor_share {
            p.hp = (p.hp - p.hp * share).max(1.0);
        }
    }
    /// The sparring bot of the draft: it has no defence and comes back when
    /// it runs out.
    pub(super) fn damage_spar_bot(&mut self, team: usize, amount: f32) {
        let bot = &mut self.spar[team];
        let amt = amount.max(0.0);
        if bot.mortal_vial_left > 0.0 && amt > 0.0 {
            bot.mortal_vial_stored += amt;
        }
        bot.hit_dmg += amt;
        bot.hp -= amount.min(bot.hp);
        if bot.hp <= 0.0 { bot.hp = SPAR_HP; }
    }
    /// The fountain: a share of maximum health and mana each second.
    pub(super) fn fountain(p: &mut Fighter, dt: f32) {
        let stats = p.stats();
        Self::heal_one(p, stats.health * FOUNTAIN_SHARE * dt);
        p.mana = (p.mana + stats.mana * FOUNTAIN_SHARE * dt).min(stats.mana);
    }
}
