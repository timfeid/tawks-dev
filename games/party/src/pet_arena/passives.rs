//! The champions' passives, and the two paths every ability hit and every
//! basic attack on a champion or pet goes through so the passives apply.
use super::*;

/// The `cast` of a hit dealt by a passive.
pub(super) const CAST_PASSIVE: u8 = 9;

/// What a basic attack landed on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Struck {
    Champion(usize),
    Pet(u32),
}

/// Duskquill's quills standing in a lane pet or a camp creature.
#[derive(Clone, Copy, Debug)]
pub(super) struct PetQuills {
    pub(super) id: u32,
    pub(super) seat: u8,
    pub(super) count: f32,
    pub(super) left: f32,
}

impl PetArena {
    /// Pinfeathers on a pet: as on a champion, up to the most it holds, all
    /// lasting from the newest.
    pub(super) fn quill_pet(&mut self, from: usize, minion: usize, add: u8) {
        let m = &self.minions[minion];
        if m.hp <= 0.0 { return; }
        let (id, seat) = (m.id, self.players[from].seat);
        match self.pet_quills.iter_mut().find(|row| row.id == id && row.seat == seat) {
            Some(row) => {
                row.count = (row.count + f32::from(add)).min(f32::from(QUILL_MAX));
                row.left = QUILL_SECONDS;
            }
            None => self.pet_quills.push(PetQuills { id, seat, left: QUILL_SECONDS,
                count: f32::from(add.min(QUILL_MAX)) }),
        }
    }
    pub(super) fn step_pet_quills(&mut self, dt: f32) {
        let minions = &self.minions;
        self.pet_quills.retain_mut(|row| {
            row.left -= dt;
            row.left > 0.0 && minions.iter().any(|m| m.id == row.id && m.hp > 0.0)
        });
    }
    /// The quills a pet holds, from every Duskquill.
    pub(super) fn pet_quill_count(&self, id: u32) -> f32 {
        self.pet_quills.iter().filter(|row| row.id == id).map(|row| row.count).sum()
    }
    pub(super) fn mark(&mut self, from: usize, to: usize, tag: u8, seconds: f32, strength: f32,
        name: &str, events: &mut Vec<Value>) {
        let seat = self.players[from].seat;
        let victim = &mut self.players[to];
        if victim.respawn > 0.0 || victim.effects.untouchable() { return; }
        victim.effects.apply(Effect::new(EffectKind::Mark, Some(seat), tag, seconds, strength));
        events.push(json!({"kind":"crownfall_mark","mark":name,"seat":seat,
            "victim":victim.seat,"seconds":seconds,"strength":strength,
            "x":victim.runner.x,"z":victim.runner.z}));
    }
    /// Pinfeathers: more of Duskquill's quills in a champion, up to the most
    /// it holds, all lasting from the newest.
    pub(super) fn quill(&mut self, from: usize, to: usize, add: u8, events: &mut Vec<Value>) {
        let seat = self.players[from].seat;
        let held = self.players[to].effects.find(EffectKind::Mark, Some(seat), TAG_QUILL)
            .map_or(0.0, |row| row.strength);
        let quills = (held + f32::from(add)).min(f32::from(QUILL_MAX));
        self.mark(from, to, TAG_QUILL, QUILL_SECONDS, quills, "quill", events);
    }
    pub(super) fn rune_mark(&mut self, from: usize, to: usize, events: &mut Vec<Value>) {
        self.mark(from, to, TAG_RUNE, RUNE_MARK_SECONDS, 0.0, "rune", events);
        let (seat, victim) = (self.players[from].seat, &self.players[to]);
        events.push(json!({"kind":"crownfall_rune_mark","seat":seat,"victim":victim.seat,
            "x":victim.runner.x,"z":victim.runner.z}));
    }
    pub(super) fn pop(&self, from: usize, to: usize, name: &str, amount: f32,
        events: &mut Vec<Value>) {
        let victim = &self.players[to];
        events.push(json!({"kind":"crownfall_mark_pop","mark":name,
            "seat":self.players[from].seat,"victim":victim.seat,"amount":amount,
            "x":victim.runner.x,"z":victim.runner.z}));
    }
    /// A hit from a passive: it sets off no item and no other passive.
    pub(super) fn passive_hit(&mut self, from: usize, to: usize, raw: f32, kind: DamageType,
        events: &mut Vec<Value>) -> Landed {
        let mut hit = Hit::new(raw, kind, Origin::Champion(from), CAST_PASSIVE);
        hit.proc = true;
        self.deal_damage(to, hit, events)
    }
    /// Unseen Claw: what Shadepaw's next hit on a champion adds, taken once.
    fn claw_bonus(&mut self, from: usize, events: &mut Vec<Value>) -> f32 {
        let p = &mut self.players[from];
        if p.champ != 1 || !(p.kit.claw_primed
            || p.kit.unseen >= UNSEEN_SECONDS && p.kit.claw_cd <= 0.0) {
            return 0.0;
        }
        p.kit.claw_primed = false;
        p.kit.claw_cd = UNSEEN_COOLDOWN;
        p.kit.unseen = 0.0;
        let seat = p.seat;
        p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_PASSIVE,
            UNSEEN_HASTE_SECONDS, UNSEEN_HASTE));
        events.push(json!({"kind":"crownfall_passive","passive":"unseen_claw","seat":seat,
            "x":p.runner.x,"z":p.runner.z}));
        unseen_bonus(p.level)
    }
    /// Veil Resonance: Nightlynx's mark-detonation haste, attack speed, mana
    /// refund and Guardian Leap cooldown reduction.
    pub(super) fn trigger_veil_resonance(&mut self, index: usize, at: (f32, f32),
        events: &mut Vec<Value>) {
        let stats = self.players[index].stats();
        let p = &mut self.players[index];
        let seat = p.seat;
        p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_PASSIVE,
            VEIL_RESONANCE_SECONDS, VEIL_HASTE));
        p.effects.apply(Effect::new(EffectKind::Rallied, Some(seat), TAG_PASSIVE,
            VEIL_RESONANCE_SECONDS, VEIL_RALLIED));
        p.mana = (p.mana + VEIL_MANA_REFUND).min(stats.mana);
        p.cooldown[1] = (p.cooldown[1] - VEIL_W_REFUND).max(0.0);
        events.push(json!({"kind":"crownfall_passive","passive":"veil_resonance",
            "seat":seat,"x":at.0,"z":at.1}));
    }
    /// Hammer & Anvil: Ironpaw pops Forged when striking with the opposite half.
    pub(super) fn trigger_forged_pop(&mut self, from: usize, to: usize, events: &mut Vec<Value>) {
        let seat = self.players[from].seat;
        let target_max = self.players[to].stats().health;
        let caster_max = self.players[from].stats().health;
        let pop_dmg = FORGED_POP_BASE + FORGED_POP_HP * target_max;
        let heal_amt = FORGED_HEAL_BASE + FORGED_HEAL_HP * caster_max;
        self.players[to].effects.remove_from(EffectKind::Mark, Some(seat), TAG_FORGED);
        if self.players[to].in_play() {
            self.passive_hit(from, to, pop_dmg, DamageType::Magic, events);
        }
        let healed = self.heal(from, heal_amt);
        self.pop(from, to, "forged", pop_dmg, events);
        let caster = &self.players[from];
        events.push(json!({"kind":"pet_arena_support","seat":seat,"target":seat,
            "effect":"mend","healed":healed,"shielded":0.0,
            "x":caster.runner.x,"z":caster.runner.z}));
    }
    /// Rimebull's Permafrost Coat: every 8 s (trimmed 1.5 s per ability hit),
    /// hitting an enemy champion freezes the ground beneath them for bonus magic
    /// damage and Slow while granting Rimebull a Frost Shield.
    pub(super) fn permafrost_coat(&mut self, from: usize, to: usize, events: &mut Vec<Value>) {
        let p = &self.players[from];
        if p.champ != RIMEBULL || !p.in_play() || !self.players[to].in_play()
            || self.players[to].effects.untouchable() { return; }
        if p.kit.shrine_bell_cd > 0.0 {
            self.players[from].kit.shrine_bell_cd = (p.kit.shrine_bell_cd - 1.5).max(0.0);
            return;
        }
        let (seat, level, stats) = (p.seat, p.level, p.stats());
        self.players[from].kit.shrine_bell_cd = 8.0;
        let bonus = 22.0 + 5.0 * f32::from(level) + 0.03 * stats.health;
        let shield = 45.0 + 6.0 * f32::from(level);
        self.passive_hit(from, to, bonus, DamageType::Magic, events);
        self.apply_control(to, Some(from), TAG_PASSIVE, Control {
            kind: EffectKind::Slow, seconds: 1.5, strength: 0.25,
        }, (0.0, 0.0), events);
        self.add_shield(from, shield, 2.5, Some(seat), TAG_PASSIVE);
        let (tx, tz) = (self.players[to].runner.x, self.players[to].runner.z);
        events.push(json!({"kind":"crownfall_passive","passive":"permafrost_coat","seat":seat,
            "victim":self.players[to].seat,"x":tx,"z":tz,"bonus":bonus,"shield":shield}));
    }
    /// Adds a Battle Grit stack (up to 5 for 5 s) to Gritfang.
    pub(super) fn add_grit_stack(&mut self, from: usize) {
        if self.players[from].champ != GRITFANG || !self.players[from].in_play() { return; }
        let p = &mut self.players[from];
        p.kit.fury_stacks = (p.kit.fury_stacks + 1).min(5);
        p.kit.fury_left = 5.0;
    }
    pub(super) fn pop_soaked(&mut self, tidemink: usize, popper: usize, victim: usize,
        events: &mut Vec<Value>) -> bool {
        let tm_seat = self.players[tidemink].seat;
        let tm_level = self.players[tidemink].level;
        if !self.players[victim].effects.remove_from(EffectKind::Mark, Some(tm_seat), TAG_SOAK) {
            return false;
        }
        let raw = soak_bonus(tm_level);
        self.passive_hit(popper, victim, raw, DamageType::Magic, events);
        self.pop(popper, victim, "soak", raw, events);
        let tm = &mut self.players[tidemink];
        if tm.in_play() {
            tm.cooldown[1] = (tm.cooldown[1] - 1.5).max(0.0);
            tm.effects.apply(Effect::new(EffectKind::Haste, Some(tm_seat), TAG_PASSIVE,
                2.0, 0.15));
        }
        true
    }
    pub(super) fn trigger_ambush_spores(&mut self, from: usize, to: usize,
        events: &mut Vec<Value>) {
        let p = &self.players[from];
        if p.champ != 9 || !p.in_play() || p.kit.ambush_cd > 0.0 { return; }
        if self.pile_at(p.runner.x, p.runner.z).is_none() { return; }
        if !self.players[to].in_play() || self.players[to].effects.untouchable() { return; }
        let (seat, level, stats, q_rank) = (p.seat, p.level, p.stats(), p.ranks[0].max(1));
        self.players[from].kit.ambush_cd = AMBUSH_SPORES_COOLDOWN;
        let bonus = 20.0 + 5.0 * f32::from(level.saturating_sub(1)) + 0.20 * stats.spell;
        let landed = self.passive_hit(from, to, bonus, DamageType::Magic, events);
        if !landed.blocked && !landed.killed {
            let q_spec = ability_spec(9, 0);
            self.players[to].effects.apply(Effect::new(EffectKind::Burn, Some(seat), 0,
                q_spec.seconds_at(0, q_rank),
                q_spec.power_at(0, q_rank) + SPORE_BURN_SPELL * stats.spell));
        }
        let target = &self.players[to];
        events.push(json!({"kind":"crownfall_passive","passive":"ambush_spores","seat":seat,
            "victim":target.seat,"x":target.runner.x,"z":target.runner.z}));
    }
    pub(super) fn trigger_thick_mucus(&mut self, index: usize, events: &mut Vec<Value>) {
        let p = &mut self.players[index];
        if p.champ != MIRETOAD || p.kit.mucus_cd > 0.0 || !p.in_play() { return; }
        p.kit.mucus_cd = MUCUS_COOLDOWN;
        let (seat, x, z, level) = (p.seat, p.runner.x, p.runner.z, p.level);
        let shield = MUCUS_BASE + MUCUS_PER_LEVEL * f32::from(level);
        self.add_shield(index, shield, MUCUS_SECONDS, Some(seat), TAG_PASSIVE);
        events.push(json!({"kind":"crownfall_passive","passive":"thick_mucus",
            "seat":seat,"x":x,"z":z,"shield":shield}));
    }
    /// One of a champion's abilities landing on an enemy champion: the
    /// damage, the control and what the caster's passive adds.
    pub(super) fn ability_strike(&mut self, from: usize, to: usize, slot: u8, raw: f32,
        control: Option<Control>, push: (f32, f32), events: &mut Vec<Value>) -> Landed {
        let champ = self.players[from].champ;
        let seat = self.players[from].seat;
        let level = self.players[from].level;
        let stats = self.players[from].stats();
        let kind = ability_spec(champ, usize::from(slot)).damage_type;
        let open = self.players[to].in_play() && !self.players[to].effects.untouchable();
        let mut raw = raw;
        let mut ignited = false;
        let mut chain_volt = false;
        let mut shoved_ricochet = false;
        let mut hooked_slam = false;
        let mut volt_shock = false;
        if open {
            raw += self.claw_bonus(from, events);
            match champ {
                0 => {
                    let lit = self.players[to].effects.find(EffectKind::Mark, Some(seat),
                        TAG_KINDLING).map(|row| row.strength);
                    if lit.is_some_and(|by| by != f32::from(slot)) {
                        let bonus = kindling_bonus(level, &stats);
                        raw += bonus;
                        ignited = true;
                        self.players[to].effects.remove_from(EffectKind::Mark, Some(seat),
                            TAG_KINDLING);
                        self.pop(from, to, "kindling", bonus, events);
                    }
                }
                2 => {
                    let marked = self.players[to].effects.find(EffectKind::Mark, Some(seat),
                        TAG_RUNE).is_some();
                    if marked {
                        let caster = &mut self.players[from];
                        caster.mana = (caster.mana + RUNE_FLOW_MANA).min(stats.mana);
                        caster.cooldown[0] = (caster.cooldown[0] - RUNE_FLOW_COOLDOWN).max(0.0);
                    }
                    if marked && slot == 0 {
                        let spec = ability_spec(2, 0);
                        let rank = self.players[from].ranks[0].max(1);
                        let bonus = spec.power_at(0, rank) + 0.2 * stats.spell;
                        raw += bonus;
                        self.players[to].effects.remove_from(EffectKind::Mark, Some(seat),
                            TAG_RUNE);
                        let victim = &self.players[to];
                        events.push(json!({"kind":"crownfall_rune_burst","seat":seat,
                            "victim":victim.seat,"x":victim.runner.x,"z":victim.runner.z}));
                    }
                }
                5 => {
                    if slot == 0 {
                        chain_volt = self.players[to].effects.has(EffectKind::Stun)
                            || self.players[to].effects.has(EffectKind::Root);
                    }
                    if matches!(slot, 0 | 3) && self.players[from].kit.charges >= STATIC_MAX {
                        volt_shock = true;
                    }
                }
                FLINTFINCH if slot == 0 => {
                    shoved_ricochet = self.players[to].effects.remove_from(EffectKind::Mark,
                        Some(seat), TAG_SHOVED);
                }
                HOOKBILL if slot == 2 => {
                    hooked_slam = self.players[to].effects.remove_from(EffectKind::Mark,
                        Some(seat), TAG_HOOKED);
                }
                KETTLESHELL => {
                    if self.players[from].kit.steam >= 70.0 {
                        let bonus = 25.0 + 4.0 * f32::from(level) + 0.25 * stats.attack;
                        raw += bonus;
                        self.players[from].kit.steam = (self.players[from].kit.steam - 50.0).max(0.0);
                        self.players[from].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                            TAG_PASSIVE, 2.0, 0.20));
                        events.push(json!({"kind":"crownfall_passive","passive":"pressure_gauge",
                            "seat":seat,"x":self.players[from].runner.x,"z":self.players[from].runner.z}));
                    }
                    if slot == 2 && self.players[to].effects.remove_from(EffectKind::Mark, Some(seat), TAG_STEAM) {
                        raw *= 1.20;
                        self.pop(from, to, "steam", raw * 0.20, events);
                        self.apply_control(to, Some(from), 2, Control {
                            kind: EffectKind::Stun, seconds: 1.0, strength: 0.0,
                        }, (0.0, 0.0), events);
                    }
                }
                FLICKERFANG if slot == 2 => {
                    if self.players[to].effects.remove_from(EffectKind::Mark, Some(seat), TAG_STICKY)
                        || self.players[to].effects.has(EffectKind::Slow)
                        || self.players[to].effects.has(EffectKind::Root) {
                        let bonus = 21.0 + 4.6 * f32::from(level) + 0.29 * stats.attack;
                        raw = raw * 1.35 + bonus;
                        self.pop(from, to, "sticky", bonus, events);
                        let p = &mut self.players[from];
                        p.effects.apply(Effect::new(EffectKind::Rallied, Some(seat), TAG_PASSIVE, 2.5, 0.29));
                        events.push(json!({"kind":"crownfall_passive","passive":"silk_tension",
                            "seat":seat,"x":p.runner.x,"z":p.runner.z}));
                    }
                }
                CLOCKOWL => {
                    let from_pos = (self.players[from].runner.x, self.players[from].runner.z);
                    let to_pos = (self.players[to].runner.x, self.players[to].runner.z);
                    let far = (to_pos.0 - from_pos.0).hypot(to_pos.1 - from_pos.1) >= 6.0;
                    if far || self.players[from].kit.silent_primed {
                        self.players[from].kit.silent_primed = false;
                        raw *= 1.15;
                        events.push(json!({"kind":"crownfall_passive","passive":"silent_feather",
                            "seat":seat,"x":from_pos.0,"z":from_pos.1}));
                    }
                    if let Some(row) = self.players[to].effects.find(EffectKind::Mark, Some(seat), TAG_HOURGLASS).copied() {
                        self.players[to].effects.remove_from(EffectKind::Mark, Some(seat), TAG_HOURGLASS);
                        let pop_dmg = row.strength.max(30.0 + 0.35 * stats.spell);
                        raw += pop_dmg;
                        self.pop(from, to, "hourglass", pop_dmg, events);
                    }
                }
                SNAPCLAW if slot == 3 => {
                    if self.players[to].effects.remove_from(EffectKind::Mark, Some(seat), TAG_SIGHT) {
                        let bonus = raw * 0.25;
                        raw += bonus;
                        self.pop(from, to, "sight", bonus, events);
                    }
                }
                _ => {}
            }
        }
        let landed = if raw > 0.0 {
            self.deal_damage(to, Hit::new(raw, kind, Origin::Champion(from), slot), events)
        } else { Landed::default() };
        if landed.blocked { return landed; }
        if ignited {
            let p = &mut self.players[from];
            p.cooldown[0] = (p.cooldown[0] - 1.5).max(0.0);
            p.mana = (p.mana + 15.0).min(stats.mana);
            let team = p.team;
            let vat = (self.players[to].runner.x, self.players[to].runner.z);
            if let Some(spread_to) = self.players.iter().enumerate()
                .filter(|(i, other)| *i != to && other.team != team && other.in_play()
                    && !other.effects.untouchable() && !self.hidden_from(from, *i)
                    && (other.runner.x - vat.0).hypot(other.runner.z - vat.1) <= 3.2)
                .min_by(|a, b| (a.1.runner.x - vat.0).hypot(a.1.runner.z - vat.1)
                    .total_cmp(&(b.1.runner.x - vat.0).hypot(b.1.runner.z - vat.1)))
                .map(|(i, _)| i) {
                self.mark(from, spread_to, TAG_KINDLING, KINDLING_SECONDS, f32::from(slot),
                    "kindling", events);
            }
        }
        if champ == TINKERTUSK {
            self.scrap_salvage(from);
        }
        if champ == MIRETOAD && slot == 0 {
            self.heal(from, 25.0 + 0.025 * stats.health);
        }
        if champ == 4 && slot == 0 {
            let p = &mut self.players[from];
            p.cooldown[1] = (p.cooldown[1] - 1.5).max(0.0);
            p.kit.misted_until = self.time + 3.0;
        }
        if let Some(control) = control {
            self.apply_control(to, Some(from), slot, control, push, events);
        }
        if !landed.killed && self.kind == 1 {
            if let Some(elem) = champion_element(champ) {
                self.apply_element_hit(from, to, elem, events);
            }
            if self.players[from].has_augment(0, 1) && self.players[to].in_play() {
                self.apply_element_hit(from, to, Element::Frost, events);
                self.apply_control(
                    to,
                    Some(from),
                    TAG_PASSIVE,
                    Control { kind: EffectKind::Slow, seconds: 1.2, strength: 0.15 },
                    (0.0, 0.0),
                    events,
                );
            }
        }
        if volt_shock && !landed.killed {
            self.passive_hit(from, to, raw * 0.15, DamageType::Magic, events);
        }
        if chain_volt {
            let at = (self.players[to].runner.x, self.players[to].runner.z);
            let units = self.others_near(from, Struck::Champion(to), at, 3.8, 2);
            if !units.is_empty() {
                events.push(json!({"kind":"crownfall_passive","passive":"static_spark",
                    "seat":seat,"x":at.0,"z":at.1}));
                for unit in units {
                    self.splash(from, unit, raw * 0.65, DamageType::Magic, events);
                }
            }
        }
        if shoved_ricochet {
            let at = (self.players[to].runner.x, self.players[to].runner.z);
            let units = self.others_near(from, Struck::Champion(to), at, 3.5, 2);
            if !units.is_empty() {
                events.push(json!({"kind":"crownfall_passive","passive":"ricochet",
                    "seat":seat,"x":at.0,"z":at.1,"bounces":units.len()}));
                for unit in units {
                    self.splash(from, unit, raw * 0.35, DamageType::Physical, events);
                }
            }
        }
        if hooked_slam {
            self.apply_control(to, Some(from), 2, Control { kind: EffectKind::Slow,
                seconds: 2.2, strength: 0.40 }, (0.0, 0.0), events);
            self.catch_of_the_day(from, events);
            self.players[from].cooldown[1] = (self.players[from].cooldown[1] - 2.5).max(0.0);
        }
        if champ == IRONPAW && open {
            let existing = self.players[to].effects.find(EffectKind::Mark, Some(seat), TAG_FORGED)
                .map(|row| row.strength);
            if existing == Some(1.0) {
                self.trigger_forged_pop(from, to, events);
            } else if !landed.killed {
                self.mark(from, to, TAG_FORGED, FORGED_SECONDS, 2.0, "forged", events);
            }
        }
        if landed.killed { return landed; }
        match champ {
            0 if !ignited => self.mark(from, to, TAG_KINDLING, KINDLING_SECONDS, f32::from(slot),
                "kindling", events),
            2 if slot == 1 => self.rune_mark(from, to, events),
            3 if matches!(slot, 0 | 3) => self.mark(from, to, TAG_THORN, 4.0, 0.0, "thorn", events),
            4 if slot == 0 => self.mark(from, to, TAG_MISTED, 4.0, 0.0, "misted", events),
            6 if control.is_none_or(|control| control.kind != EffectKind::Slow) => {
                self.apply_control(to, Some(from), slot, Control { kind: EffectKind::Slow,
                    seconds: CHILL_SECONDS, strength: CHILL_SLOW }, (0.0, 0.0), events);
            }
            7 => self.mark(from, to, TAG_SUNMARK, SUNMARK_SECONDS, 0.0, "sunmark", events),
            8 => self.mark(from, to, TAG_SOAK, SOAK_SECONDS, 0.0, "soak", events),
            PRISMINK if slot == 0 => self.apply_paint(from, to, 1, events),
            FLINTFINCH if slot == 2 => self.mark(from, to, TAG_SHOVED, 3.0, 0.0, "shoved", events),
            HOOKBILL if slot == 0 => self.mark(from, to, TAG_HOOKED, 3.0, 0.0, "hooked", events),
            DUSKQUILL if slot == 0 => self.quill(from, to, 1, events),
            DUSKQUILL if slot == 3 => self.quill(from, to, QUILL_STORM, events),
            VOLTRAM if slot == 0 => self.apply_storm_charge(from, to, events),
            GLIMMERBELL => self.mark(from, to, TAG_LUMINOUS, LUMINOUS_SECONDS, 0.0,
                "luminous", events),
            TINKERTUSK if slot == 0 => self.mark(from, to, TAG_TARGET_LOCK, 4.0, 0.0,
                "target_lock", events),
            MIRETOAD if slot == 0 => self.mark(from, to, TAG_SOGGY, SOGGY_SECONDS, 0.0,
                "soggy", events),
            KESTREL if slot == 0 => self.mark(from, to, TAG_HUNTED, HUNTED_SECONDS, 0.0,
                "hunted", events),
            KESTREL if slot == 3 => {
                self.mark(from, to, TAG_HUNTED, HUNTED_SECONDS, 0.0, "hunted", events);
                self.players[to].effects.apply(Effect::new(EffectKind::Shred, Some(seat), 3,
                    4.5, 20.0));
            }
            BOREALIS if slot == 0 => self.mark(from, to, TAG_STARLIT, STARLIT_SECONDS, 0.0,
                "starlit", events),
            NIGHTLYNX if matches!(slot, 0 | 3) => {
                self.mark(from, to, TAG_VEIL, VEIL_MARK_SECONDS, 1.0, "veil", events);
                self.players[to].effects.apply(Effect::new(EffectKind::Reveal, Some(seat),
                    slot, VEIL_MARK_SECONDS, 0.0));
            }
            RIMEBULL => {
                self.permafrost_coat(from, to, events);
            }
            GRITFANG => {
                self.add_grit_stack(from);
            }
            KETTLESHELL if matches!(slot, 0 | 1 | 3) => {
                self.mark(from, to, TAG_STEAM, 4.0, 0.0, "steam", events);
            }
            SNAPJAWS => {
                self.snapjaws_hit_track(from, (self.players[to].runner.x, self.players[to].runner.z), events);
            }
            HONEYGRIT if slot == 0 => {
                let heal = 30.0 + 0.03 * stats.health;
                self.heal(from, heal);
                let dps = 8.0 + 0.14 * stats.attack;
                self.players[to].effects.apply(Effect::new(EffectKind::Burn, Some(seat), TAG_BLEED, 3.0, dps));
            }
            QUILLSTRIDE if slot == 0 => {
                self.mark(from, to, TAG_STOMP, 4.0, 0.0, "stomp", events);
            }
            GLASSVEIL if slot == 0 => {
                self.mark(from, to, TAG_STICKY, 4.0, 0.0, "sticky", events);
                self.players[from].cooldown[2] = (self.players[from].cooldown[2] - 1.5).max(0.0);
            }
            ECHOJAY => {
                self.echojay_track(from, to, slot, events);
                if slot == 0 {
                    if self.players[to].effects.remove_from(EffectKind::Mark, Some(seat), TAG_ECHO) {
                        self.pop(from, to, "echo", 0.0, events);
                        self.apply_control(to, Some(from), 0, Control {
                            kind: EffectKind::Silence, seconds: 1.0, strength: 0.0,
                        }, (0.0, 0.0), events);
                    } else {
                        self.mark(from, to, TAG_ECHO, 4.0, 0.0, "echo", events);
                    }
                }
            }
            FLICKERFANG if slot == 0 => {
                self.mark(from, to, TAG_STICKY, 4.0, 0.0, "sticky", events);
                self.players[from].cooldown[2] = (self.players[from].cooldown[2] - 2.0).max(0.0);
                let p = &mut self.players[from];
                p.effects.apply(Effect::new(EffectKind::Rallied, Some(seat), TAG_PASSIVE, 2.5, 0.16));
                events.push(json!({"kind":"crownfall_passive","passive":"silk_tension",
                    "seat":seat,"x":p.runner.x,"z":p.runner.z}));
            }
            SOOTBARREL => {
                // Gordie Q/E/R apply Frost Burn (TAG_ACID + light frost burn DoT)!
                self.mark(from, to, TAG_ACID, 4.0, 0.0, "frost_burn", events);
                let burn_dps = 8.0 + 1.5 * f32::from(level);
                self.players[to].effects.apply(Effect::new(EffectKind::Burn, Some(seat), TAG_PASSIVE, 3.0, burn_dps));
            }
            GOSSAMER => {
                if self.players[to].effects.find(EffectKind::Mark, Some(seat), TAG_GLUE).is_some() {
                    self.players[from].cooldown[1] = (self.players[from].cooldown[1] - 1.5).max(0.0);
                    events.push(json!({"kind":"crownfall_passive","passive":"tacky_trail",
                        "seat":seat,"x":self.players[from].runner.x,"z":self.players[from].runner.z}));
                }
                if slot == 0 {
                    self.mark(from, to, TAG_GLUE, 4.0, 0.0, "glue", events);
                }
            }
            LOOMMOTH if slot == 0 => {
                let cap = stats.mana;
                self.players[from].mana = (self.players[from].mana + 12.0).min(cap);
            }
            SNAPCLAW if slot == 0 => {
                let p = &mut self.players[from];
                p.kit.claw_heat = (p.kit.claw_heat + 1).min(4);
                if p.kit.claw_heat >= 4 {
                    p.kit.claw_heat = 0;
                    p.cooldown[1] = (p.cooldown[1] - 2.0).max(0.0);
                    let burn_dps = 7.5 + 2.0 * f32::from(level) + 0.10 * stats.spell;
                    self.players[to].effects.apply(Effect::new(EffectKind::Burn, Some(seat), TAG_PASSIVE, 2.0, burn_dps));
                    events.push(json!({"kind":"crownfall_passive","passive":"claw_heat",
                        "seat":seat,"x":self.players[to].runner.x,"z":self.players[to].runner.z}));
                }
            }
            TUSKRAM if self.players[from].kit.steam >= 70.0 => {
                self.players[from].kit.steam = 0.0;
                let bonus = 15.0 + 3.0 * f32::from(level) + 0.03 * stats.health;
                self.players[to].effects.absorb(80.0);
                self.passive_hit(from, to, bonus, DamageType::Physical, events);
                self.apply_control(to, Some(from), slot, Control {
                    kind: EffectKind::Slow, seconds: 1.5, strength: 0.30,
                }, (0.0, 0.0), events);
                events.push(json!({"kind":"crownfall_passive","passive":"blubber_momentum",
                    "seat":seat,"x":self.players[to].runner.x,"z":self.players[to].runner.z}));
            }
            CHINCHIME if slot == 0 => {
                self.mark(from, to, TAG_FLUFF, 4.0, 0.0, "fluff", events);
            }
            QUIRKYBILL if slot == 0 => {
                let q_spec = ability_spec(QUIRKYBILL, 0);
                let q_rank = self.players[from].ranks[0].max(1);
                let dps = q_spec.power_at(0, q_rank) + 0.15 * stats.spell;
                self.players[to].effects.apply(Effect::new(EffectKind::Burn, Some(seat), 0,
                    q_spec.seconds_at(0, q_rank), dps));
                let moving_fast = self.players[to].effects.haste() > 0.05 || self.players[to].kit.travel.is_some();
                if moving_fast {
                    self.apply_control(to, Some(from), 0, Control {
                        kind: EffectKind::Root, seconds: 1.6, strength: 0.0,
                    }, (0.0, 0.0), events);
                    self.pop(from, to, "venom", dps * 2.0, events);
                } else {
                    self.mark(from, to, TAG_VENOM, 3.5, 0.0, "venom", events);
                    self.apply_control(to, Some(from), 0, Control {
                        kind: EffectKind::Root, seconds: 0.8, strength: 0.0,
                    }, (0.0, 0.0), events);
                }
            }
            _ => {}
        }
        landed
    }
    /// What follows a hit on a champion from an enemy champion, whatever
    /// dealt it: Bramble Coat on the victim, Soaked from the attacker's
    /// Tidemink.
    pub(super) fn passives_after_hit(&mut self, from: usize, to: usize, hit: Hit,
        events: &mut Vec<Value>) {
        if hit.proc || hit.cast == CAST_BURN { return; }
        let victim = &self.players[to];
        if hit.cast == CAST_BASIC && victim.champ == 3 && victim.hp > 0.0 {
            let now = self.time;
            let barkskin_up = victim.kit.barkskin;
            let stung = &mut self.players[to].kit.bramble_stung;
            let ready = stung.iter().find(|(attacker, _)| *attacker == from)
                .is_none_or(|(_, at)| now - at >= BRAMBLE_CHAMPION_INTERVAL);
            if ready {
                stung.retain(|(attacker, _)| *attacker != from);
                stung.push((from, now));
                let raw = bramble_damage(self.players[to].level)
                    * if barkskin_up { 2.0 } else { 1.0 };
                self.passive_hit(to, from, raw, DamageType::Magic, events);
                if barkskin_up {
                    self.mark(to, from, TAG_THORN, 4.0, 0.0, "thorn", events);
                }
            }
        }
        let attacker = &self.players[from];
        let soaker = self.players[to].effects.rows().iter()
            .find(|row| row.kind == EffectKind::Mark && row.tag == TAG_SOAK
                && row.source != Some(attacker.seat))
            .and_then(|row| row.source)
            .and_then(|seat| self.players.iter().position(|p| p.seat == seat
                && p.team == attacker.team));
        if let Some(tidemink) = soaker {
            self.pop_soaked(tidemink, from, to, events);
        }
        let attacker = &self.players[from];
        let luminous = self.players[to].effects.rows().iter()
            .find(|row| row.kind == EffectKind::Mark && row.tag == TAG_LUMINOUS
                && row.source != Some(attacker.seat))
            .and_then(|row| row.source)
            .and_then(|seat| self.players.iter().find(|p| p.seat == seat
                && p.team == attacker.team))
            .map(|p| (p.seat, p.level));
        if let Some((seat, level)) = luminous {
            self.players[to].effects.remove_from(EffectKind::Mark, Some(seat), TAG_LUMINOUS);
            let heal = MOTH_DUST_BASE + MOTH_DUST_PER_LEVEL * f32::from(level);
            let healed = self.heal(from, heal);
            self.pop(from, to, "luminous", healed, events);
        }
        // Honeygrit Thick Pelt & Spite, Puffguard Inflate, Axlbloom Regrow on taking champion hits.
        let v_champ = self.players[to].champ;
        if v_champ == HONEYGRIT && self.players[to].in_play() {
            let v_seat = self.players[to].seat;
            let low = self.players[to].hp < self.players[to].stats().health * 0.50;
            let ccd = self.players[to].effects.rows().iter().any(|r| r.kind.control());
            if low || ccd {
                self.players[to].kit.spite = (self.players[to].kit.spite + 1).min(4);
            }
            if (low || hit.raw >= self.players[to].stats().health * 0.12) && self.players[to].kit.pelt_cd <= 0.0 {
                let p = &mut self.players[to];
                p.kit.pelt_cd = 8.0;
                let fortify = 14.0 + 2.0 * f32::from(p.level);
                p.effects.apply(Effect::new(EffectKind::Braced, Some(v_seat), TAG_PASSIVE, 1.5, 0.0));
                p.effects.apply(Effect::new(EffectKind::Fortify, Some(v_seat), TAG_PASSIVE, 3.0, fortify));
                events.push(json!({"kind":"crownfall_passive","passive":"thick_pelt",
                    "seat":v_seat,"x":p.runner.x,"z":p.runner.z}));
            }
        } else if v_champ == PUFFGUARD && self.players[to].in_play() {
            let v_seat = self.players[to].seat;
            let v_level = self.players[to].level;
            let old = self.players[to].kit.inflate;
            self.players[to].kit.inflate = (old + 1).min(3);
            self.players[to].kit.inflate_left = 4.0;
            if old < 3 && hit.cast == CAST_BASIC {
                let thorn = 9.0 + 1.8 * f32::from(v_level);
                self.passive_hit(to, from, thorn, DamageType::Magic, events);
            }
            if old == 0 {
                let shield = 27.0 + 4.5 * f32::from(v_level);
                self.add_shield(to, shield, 2.5, Some(v_seat), TAG_PASSIVE);
                let p = &self.players[to];
                events.push(json!({"kind":"crownfall_passive","passive":"inflate",
                    "seat":v_seat,"x":p.runner.x,"z":p.runner.z,"stacks":p.kit.inflate}));
            }
        } else if v_champ == AXLBLOOM && self.players[to].in_play()
            && self.players[to].kit.regrow_cd <= 0.0
            && (hit.raw >= self.players[to].stats().health * 0.12
                || self.players[to].hp <= self.players[to].stats().health * 0.45) {
            let v_seat = self.players[to].seat;
            let v_team = self.players[to].team;
            let v_stats = self.players[to].stats();
            let v_at = (self.players[to].runner.x, self.players[to].runner.z);
            self.players[to].kit.regrow_cd = 6.0;
            let heal_amt = 30.0 + 0.05 * v_stats.health + 0.25 * v_stats.spell;
            self.heal(to, heal_amt * 0.65);
            for ally in self.champions_near(v_team, false, v_at, 5.5) {
                if ally != to {
                    self.heal(ally, heal_amt * 0.78);
                }
            }
            events.push(json!({"kind":"crownfall_passive","passive":"regrow",
                "seat":v_seat,"x":v_at.0,"z":v_at.1}));
        }
        // Chinchime TAG_FLUFF pop on allied or self hit!
        let attacker_seat = self.players[from].seat;
        let attacker_team = self.players[from].team;
        let fluff_owner = self.players[to].effects.rows().iter()
            .find(|row| row.kind == EffectKind::Mark && row.tag == TAG_FLUFF)
            .and_then(|row| row.source)
            .and_then(|seat| self.players.iter().position(|p| p.seat == seat && p.team == attacker_team));
        if let Some(chinchime) = fluff_owner {
            if hit.cast == CAST_BASIC || from != chinchime {
                let c_seat = self.players[chinchime].seat;
                let c_level = self.players[chinchime].level;
                let c_spell = self.players[chinchime].stats().spell;
                self.players[to].effects.remove_from(EffectKind::Mark, Some(c_seat), TAG_FLUFF);
                let pop_dmg = 22.0 + 4.0 * f32::from(c_level) + 0.22 * c_spell;
                self.passive_hit(from, to, pop_dmg, DamageType::Magic, events);
                self.pop(from, to, "fluff", pop_dmg, events);
                self.apply_control(to, Some(chinchime), TAG_PASSIVE, Control {
                    kind: EffectKind::Slow, seconds: 1.5, strength: 0.20,
                }, (0.0, 0.0), events);
                let shield = 35.0 + 6.0 * f32::from(c_level) + 0.25 * c_spell;
                let v_at = (self.players[to].runner.x, self.players[to].runner.z);
                for ally in self.champions_near(attacker_team, false, v_at, 4.0) {
                    self.kit_shield(chinchime, ally, shield, 2.5, TAG_PASSIVE, events);
                }
                let _ = attacker_seat;
            }
        }
    }
    /// Bramble Coat on the pets and creatures that hit Thornhide this tick.
    pub(super) fn bramble_pets(&mut self, strikes: &[(u32, usize)], events: &mut Vec<Value>) {
        for &(id, champion) in strikes {
            let p = &self.players[champion];
            if p.champ != 3 || p.respawn > 0.0 { continue; }
            let raw = bramble_damage(p.level) * BRAMBLE_PET_SHARE;
            if let Some(minion) = self.minions.iter().position(|m| m.id == id && m.hp > 0.0) {
                self.damage_pet(minion, raw, Some(champion), events);
            }
        }
    }
    /// Catch of the Day: Hookbill's Knock or Root on an enemy champion
    /// hardens him and the nearest ally.
    pub(super) fn catch_of_the_day(&mut self, from: usize, events: &mut Vec<Value>) {
        let p = &self.players[from];
        if p.champ != HOOKBILL { return; }
        if self.catch_deferred {
            self.pending_catch.push(from);
            return;
        }
        let (seat, team, amount) = (p.seat, p.team, catch_defence(p.level));
        let ally = self.players.iter().enumerate()
            .filter(|(index, ally)| *index != from && ally.team == team && ally.in_play()
                && distance(ally, p) <= CATCH_ALLY_RANGE)
            .min_by(|a, b| distance(a.1, p).total_cmp(&distance(b.1, p)))
            .map(|(index, _)| index);
        self.players[from].effects.apply(Effect::new(EffectKind::Fortify, Some(seat),
            TAG_PASSIVE, CATCH_SECONDS, amount));
        if let Some(ally) = ally {
            self.players[ally].effects.apply(Effect::new(EffectKind::Fortify, Some(seat),
                TAG_PASSIVE, CATCH_SECONDS, amount * CATCH_ALLY_SHARE));
        }
        let p = &self.players[from];
        events.push(json!({"kind":"crownfall_passive","passive":"catch_of_the_day","seat":seat,
            "ally":ally.map(|ally| self.players[ally].seat),"x":p.runner.x,"z":p.runner.z}));
    }
    pub(super) fn snapjaws_hit_track(&mut self, from: usize, at: (f32, f32), events: &mut Vec<Value>) {
        let p = &mut self.players[from];
        if p.champ != SNAPJAWS || !p.in_play() { return; }
        p.kit.cavitation_hits += 1;
        if p.kit.cavitation_hits >= 3 {
            p.kit.cavitation_hits = 0;
            let raw = 26.0 + 6.0 * f32::from(p.level) + 0.24 * p.stats().attack;
            let seat = p.seat;
            self.add_zone(from, ZoneKind::CavitationBubble, at, 2.2, 0.6, 0.0, raw);
            events.push(json!({"kind":"crownfall_passive","passive":"cavitation_pop",
                "seat":seat,"x":at.0,"z":at.1}));
        }
    }
    pub(super) fn echojay_track(&mut self, from: usize, to: usize, slot: u8, events: &mut Vec<Value>) {
        let p = &mut self.players[from];
        if p.champ != ECHOJAY || !p.in_play() { return; }
        let seat = p.seat;
        let diff = p.kit.echo_last_slot.is_some_and(|prev| prev != slot);
        p.kit.echo_last_slot = Some(slot);
        p.kit.echo_left = 4.0;
        p.kit.echo_stacks = (p.kit.echo_stacks + 1).min(3);
        if diff || p.kit.echo_stacks >= 3 {
            p.kit.echo_stacks = 0;
            p.kit.echo_last_slot = None;
            let stats = p.stats();
            let bonus = 28.0 + 6.0 * f32::from(p.level) + 0.30 * stats.spell;
            p.mana = (p.mana + 20.0).min(stats.mana);
            if self.players[to].in_play() {
                self.passive_hit(from, to, bonus, DamageType::Magic, events);
            }
            let p = &self.players[from];
            events.push(json!({"kind":"crownfall_passive","passive":"perfect_pitch",
                "seat":seat,"x":p.runner.x,"z":p.runner.z,"bonus":bonus}));
        }
    }
    /// A heal from a kit: with the caster's items, and Second Wind / Regrow / Velvet Dust.
    pub(super) fn kit_heal(&mut self, from: usize, to: usize, amount: f32,
        events: &mut Vec<Value>) -> f32 {
        // Kettleshell R (Reverse-Polarity Dome): enemy healing inside flips into magic damage!
        if amount > 0.0 {
            if let Some(dome_owner) = self.inversion_dome_for(to, false) {
                let mut hit = Hit::new(amount, DamageType::Magic, Origin::Champion(dome_owner), 3);
                hit.redirected = true;
                hit.proc = true;
                let landed = self.deal_damage(to, hit, events);
                let p = &self.players[to];
                events.push(json!({"kind":"crownfall_inversion","mode":"heal_flip",
                    "seat":self.players[dome_owner].seat,"target":p.seat,
                    "x":p.runner.x,"z":p.runner.z,"amount":landed.health + landed.shield}));
                return 0.0;
            }
        }
        let healed = self.support_heal(from, to, amount);
        if from != to && matches!(self.players[from].champ, 4 | AXLBLOOM) {
            let share = if self.players[from].champ == AXLBLOOM { 0.20 } else { SECOND_WIND };
            let self_healed = self.heal(from, healed * share);
            if self_healed > 0.5 {
                let p = &self.players[from];
                events.push(json!({"kind":"pet_arena_support","seat":p.seat,
                    "target":p.seat,"effect":"mend","healed":self_healed,"shielded":0.0,
                    "x":p.runner.x,"z":p.runner.z}));
            }
        }
        if from != to && self.players[from].champ == CHINCHIME && healed > 0.0 {
            let seat = self.players[from].seat;
            self.players[from].effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_PASSIVE, 2.0, 0.18));
            self.players[to].effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_PASSIVE, 2.0, 0.18));
            let p = &self.players[from];
            events.push(json!({"kind":"crownfall_passive","passive":"velvet_dust",
                "seat":seat,"x":p.runner.x,"z":p.runner.z}));
        }
        healed
    }
    pub(super) fn scrap_salvage(&mut self, index: usize) {
        let p = &mut self.players[index];
        if p.champ != TINKERTUSK || !p.in_play() { return; }
        p.kit.salvage_stacks = (p.kit.salvage_stacks + 1).min(SALVAGE_MAX);
        p.kit.salvage_left = SALVAGE_SECONDS;
    }
    pub(super) fn astral_echo(&mut self, index: usize, hits: usize, events: &mut Vec<Value>) {
        if hits < 2 || self.players[index].champ != STARWEAVER || !self.players[index].in_play() {
            return;
        }
        let cap = self.players[index].stats().mana;
        let p = &mut self.players[index];
        p.mana = (p.mana + ASTRAL_ECHO_MANA).min(cap);
        p.cooldown[0] = (p.cooldown[0] - ASTRAL_ECHO_COOLDOWN).max(0.0);
        p.cooldown[2] = (p.cooldown[2] - ASTRAL_ECHO_COOLDOWN).max(0.0);
        events.push(json!({"kind":"crownfall_passive","passive":"astral_echo","seat":p.seat,
            "x":p.runner.x,"z":p.runner.z}));
    }
    pub(super) fn winters_grace(&mut self, from: usize, events: &mut Vec<Value>) {
        let p = &self.players[from];
        if p.champ != BOREALIS || !p.in_play() { return; }
        let (seat, team) = (p.seat, p.team);
        let ally = self.players.iter().enumerate()
            .filter(|(i, a)| *i != from && a.team == team && a.in_play()
                && distance(a, p) <= WINTERS_GRACE_RANGE)
            .min_by(|a, b| distance(a.1, p).total_cmp(&distance(b.1, p)))
            .map(|(i, _)| i);
        self.players[from].effects.apply(Effect::new(EffectKind::Fortify, Some(seat),
            TAG_PASSIVE, WINTERS_GRACE_SECONDS, WINTERS_GRACE_FORTIFY));
        self.players[from].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
            TAG_PASSIVE, WINTERS_GRACE_HASTE_SECONDS, WINTERS_GRACE_HASTE));
        if let Some(ally) = ally {
            self.players[ally].effects.apply(Effect::new(EffectKind::Fortify, Some(seat),
                TAG_PASSIVE, WINTERS_GRACE_SECONDS, WINTERS_GRACE_FORTIFY));
            self.players[ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                TAG_PASSIVE, WINTERS_GRACE_HASTE_SECONDS, WINTERS_GRACE_HASTE));
        }
        let p = &self.players[from];
        events.push(json!({"kind":"crownfall_passive","passive":"winters_grace","seat":seat,
            "ally":ally.map(|a| self.players[a].seat),"x":p.runner.x,"z":p.runner.z}));
    }
    pub(super) fn kit_shield(&mut self, from: usize, to: usize, amount: f32, seconds: f32,
        tag: u8, events: &mut Vec<Value>) -> f32 {
        let added = self.support_shield(from, to, amount, seconds, tag);
        if added > 0.0 {
            let target = &self.players[to];
            events.push(json!({"kind":"pet_arena_support","seat":self.players[from].seat,
                "target":target.seat,"effect":"bubble","healed":0.0,"shielded":added,
                "x":target.runner.x,"z":target.runner.z}));
            if self.players[from].champ == BOREALIS {
                self.winters_grace(from, events);
            }
            if from != to && self.players[from].champ == CHINCHIME {
                let seat = self.players[from].seat;
                self.players[from].effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_PASSIVE, 2.0, 0.18));
                self.players[to].effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_PASSIVE, 2.0, 0.18));
                let p = &self.players[from];
                events.push(json!({"kind":"crownfall_passive","passive":"velvet_dust",
                    "seat":seat,"x":p.runner.x,"z":p.runner.z}));
            }
        }
        added
    }
    /// The enemies nearest a point other than the one already struck:
    /// champions in sight and pets, a sleeping camp left alone.
    pub(super) fn others_near(&self, from: usize, primary: Struck, at: (f32, f32), radius: f32,
        count: usize) -> Vec<Struck> {
        let team = self.players[from].team;
        let mut near = self.players.iter().enumerate()
            .filter(|(index, p)| p.team != team && p.in_play()
                && primary != Struck::Champion(*index) && !self.hidden_from(from, *index))
            .map(|(index, p)| (Struck::Champion(index),
                (p.runner.x - at.0).hypot(p.runner.z - at.1)))
            .chain(self.minions.iter()
                .filter(|m| m.team != team && m.hp > 0.0 && primary != Struck::Pet(m.id)
                    && m.camp.is_none_or(|(camp, _)|
                        self.camps[usize::from(camp)].target.is_some()))
                .map(|m| (Struck::Pet(m.id), (m.x - at.0).hypot(m.z - at.1))))
            .filter(|(_, gap)| *gap < radius)
            .collect::<Vec<_>>();
        near.sort_by(|a, b| a.1.total_cmp(&b.1));
        near.into_iter().take(count).map(|(unit, _)| unit).collect()
    }
    pub(super) fn splash(&mut self, from: usize, unit: Struck, raw: f32, kind: DamageType,
        events: &mut Vec<Value>) {
        match unit {
            Struck::Champion(victim) => { self.passive_hit(from, victim, raw, kind, events); }
            Struck::Pet(id) => {
                if let Some(minion) = self.minions.iter().position(|m| m.id == id) {
                    self.damage_pet(minion, raw, Some(from), events);
                }
            }
        }
    }
    /// What a basic attack adds before it lands: an empowered attack's
    /// bonus, and whether it was one.
    pub(super) fn basic_empower(&mut self, from: usize) -> (f32, bool) {
        let p = &mut self.players[from];
        if p.kit.empower <= 0.0 { return (0.0, false); }
        p.kit.empower = 0.0;
        let slot = match p.champ {
            7 => 0,
            1 => 2,
            RUMBLEHORN => {
                let rank = p.ranks[0].max(1);
                let bonus = 24.0 + 14.0 * f32::from(rank) + 0.35 * p.stats().attack;
                return (bonus, true);
            }
            _ => return (0.0, true),
        };
        let rank = p.ranks[slot].max(1);
        (empowered_bonus(p.champ, rank, &p.stats()), true)
    }
    /// What a basic attack sets off after it lands on `primary` for `raw`.
    fn basic_follow(&mut self, from: usize, primary: Struck, at: (f32, f32), raw: f32,
        events: &mut Vec<Value>) {
        let p = &mut self.players[from];
        let seat = p.seat;
        match p.champ {
            5 => {
                p.kit.charges = (p.kit.charges + 1).min(STATIC_MAX);
                p.kit.charges_left = STATIC_SECONDS;
                if p.kit.charges >= STATIC_MAX {
                    for unit in self.others_near(from, primary, at, STATIC_SPARK_RANGE, 1) {
                        self.splash(from, unit, raw * STATIC_SPARK, DamageType::Magic, events);
                        events.push(json!({"kind":"crownfall_passive","passive":"static_spark",
                            "seat":seat,"x":at.0,"z":at.1}));
                    }
                }
            }
            7 if p.kit.frenzy > 0.0 => {
                for unit in self.others_near(from, primary, at, FRENZY_SPLASH_RADIUS, 8) {
                    self.splash(from, unit, raw * FRENZY_SPLASH, DamageType::Physical, events);
                }
            }
            FLINTFINCH => {
                let bounces = if p.kit.roost > 0.0 { 2 } else { 1 };
                let units = self.others_near(from, primary, at, RICOCHET_RANGE, bounces);
                if !units.is_empty() {
                    events.push(json!({"kind":"crownfall_passive","passive":"ricochet",
                        "seat":seat,"x":at.0,"z":at.1,"bounces":units.len()}));
                }
                for unit in units {
                    self.splash(from, unit, raw * RICOCHET_SHARE, DamageType::Physical, events);
                }
            }
            _ => {}
        }
        if self.players[from].has_item(ItemEffect::Cleave) {
            let stats = self.players[from].stats();
            let (cleave_dmg, cleave_kind, cleave_item) =
                if self.players[from].has_item_class(ItemEffect::Cleave, "Spell") {
                    (stats.spell * CLEAVE_SPELL_SHARE, DamageType::Magic, CLEAVEHAMMER_AP)
                } else {
                    (stats.attack * CLEAVE_SHARE, DamageType::Physical, CLEAVEHAMMER)
                };
            for unit in self.others_near(from, primary, at, CLEAVE_RADIUS, usize::MAX) {
                match unit {
                    Struck::Champion(victim) => {
                        self.proc_hit(from, victim, cleave_dmg, cleave_kind, cleave_item, events);
                    }
                    Struck::Pet(id) => {
                        if let Some(minion) = self.minions.iter().position(|m| m.id == id) {
                            self.damage_pet(minion, cleave_dmg, Some(from), events);
                        }
                    }
                }
            }
        }
        if self.players[from].has_item(ItemEffect::Volley)
            && self.players[from].kit.volley_charges > 0
            && self.players[from].kit.volley_left > 0.0 {
            self.players[from].kit.volley_charges -= 1;
            if self.players[from].kit.volley_charges == 0 {
                self.players[from].kit.volley_left = 0.0;
            }
            let stats = self.players[from].stats();
            let (volley_dmg, volley_kind, volley_item) =
                if self.players[from].has_item_class(ItemEffect::Volley, "Spell") {
                    (stats.spell * VOLLEY_SPELL_SHARE, DamageType::Magic, TEMPEST_QUIVER_AP)
                } else {
                    (stats.attack * VOLLEY_SHARE, DamageType::Physical, TEMPEST_QUIVER)
                };
            if let Some(unit) = self.others_near(from, primary, at, VOLLEY_RANGE, 1).into_iter()
                .next() {
                match unit {
                    Struck::Champion(victim) => {
                        self.proc_hit(from, victim, volley_dmg, volley_kind, volley_item, events);
                    }
                    Struck::Pet(id) => {
                        if let Some(minion) = self.minions.iter().position(|m| m.id == id) {
                            self.damage_pet(minion, volley_dmg, Some(from), events);
                        }
                    }
                }
            }
        }
    }
    /// A basic attack landing on an enemy champion.
    pub(super) fn basic_on_champion(&mut self, from: usize, to: usize, events: &mut Vec<Value>)
        -> Landed {
        let champ = self.players[from].champ;
        let seat = self.players[from].seat;
        let level = self.players[from].level;
        let stats = self.players[from].stats();
        let open = self.players[to].in_play() && !self.players[to].effects.untouchable();
        let mut raw = stats.attack;
        let mut empowered = false;
        let mut popped = 0.0;
        let hunted_splash = champ == KESTREL && open && self.players[to].effects
            .find(EffectKind::Mark, Some(seat), TAG_HUNTED).is_some();
        if open {
            let (bonus, was) = self.basic_empower(from);
            raw += bonus;
            empowered = was;
            raw += self.claw_bonus(from, events);
            if champ == 7 && self.players[to].effects
                .remove_from(EffectKind::Mark, Some(seat), TAG_SUNMARK) {
                popped = sunmark_bonus(level, &stats);
                raw += popped;
            }
        }
        let landed = self.strike(from, to, raw, DamageType::Physical, CAST_BASIC, None, events);
        if landed.blocked { return landed; }
        let at = (self.players[to].runner.x, self.players[to].runner.z);
        if champ == CINDERCLAW {
            let burning = self.players[to].effects.find(EffectKind::Burn, Some(seat), TAG_PASSIVE).is_some();
            if burning {
                self.ignis_add_heat(from, 10.0, events);
            }
            if self.players[from].kit.overheat_left > 0.0 && !landed.killed {
                let true_bonus = 7.0 + 1.4 * f32::from(level);
                self.deal_damage(to, Hit::new(true_bonus, DamageType::True, Origin::Champion(from), CAST_BASIC), events);
            }
        }
        if champ == 7 && empowered {
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":7,"slot":0,
                "zone":"sun_bite","x":at.0,"z":at.1,"radius":1.8}));
        }
        if popped > 0.0 {
            let share = (landed.health + landed.shield) / raw.max(1.0);
            self.heal(from, popped * share);
            self.players[from].cooldown[2] = (self.players[from].cooldown[2] - 1.5).max(0.0);
            self.players[from].effects.apply(Effect::new(
                EffectKind::Haste,
                Some(seat),
                0,
                1.5,
                0.22,
            ));
            self.pop(from, to, "sunmark", popped, events);
        }
        if hunted_splash {
            let units = self.others_near(from, Struck::Champion(to), at, FALCONS_EYE_RADIUS, 8);
            if !units.is_empty() {
                events.push(json!({"kind":"crownfall_passive","passive":"falcons_eye",
                    "seat":seat,"x":at.0,"z":at.1}));
            }
            for unit in units {
                self.splash(from, unit, raw * FALCONS_EYE_SHARE, DamageType::Physical, events);
            }
        }
        if !landed.killed {
            match champ {
                7 if empowered => self.mark(from, to, TAG_SUNMARK, SUNMARK_SECONDS, 0.0,
                    "sunmark", events),
                6 if self.players[to].effects.rows().iter().any(|row|
                    row.kind == EffectKind::Slow && row.source == Some(seat) && row.tag < 4) => {
                    let bonus = frostbite_bonus(level, &stats);
                    self.passive_hit(from, to, bonus, DamageType::Magic, events);
                }
                FLINTFINCH if empowered => {
                    if let Some(control) = ability_spec(FLINTFINCH, 1).control {
                        self.apply_control(to, Some(from), 1, control, (0.0, 0.0), events);
                    }
                    self.mark(from, to, TAG_SHOVED, 3.0, 0.0, "shoved", events);
                }
                DUSKQUILL => self.quill(from, to, if empowered { 2 } else { 1 }, events),
                NIGHTLYNX if self.players[to].effects.clear_mark_proc(Some(seat), TAG_VEIL) => {
                    let bonus = veil_bonus(level, &stats);
                    self.passive_hit(from, to, bonus, DamageType::Physical, events);
                    let victim_seat = self.players[to].seat;
                    let caster = &mut self.players[from];
                    caster.mana = (caster.mana + VEIL_BASIC_MANA).min(stats.mana);
                    if caster.cooldown[2] > 0.0 && caster.kit.veil_reset_cd <= 0.0 {
                        caster.cooldown[2] = 0.0;
                        caster.kit.veil_reset_cd = VEIL_RESET_COOLDOWN;
                    }
                    caster.effects.apply(Effect::new(EffectKind::Haste, Some(seat), CAST_BASIC,
                        VEIL_BASIC_HASTE_SECONDS, VEIL_BASIC_HASTE));
                    events.push(json!({"kind":"crownfall_passive","passive":"veil_resonance",
                        "seat":seat,"victim":victim_seat,"x":at.0,"z":at.1,"bonus":bonus}));
                }
                GRITFANG => {
                    self.add_grit_stack(from);
                    let stacks = self.players[from].kit.fury_stacks;
                    let heal = 6.0 + 1.5 * f32::from(level) + 1.5 * f32::from(stacks);
                    self.heal(from, heal);
                }
                HONEYGRIT if self.players[from].kit.spite > 0 && self.players[from].kit.pelt_cd <= 0.0 => {
                    let heal = 4.0 * f32::from(self.players[from].kit.spite);
                    self.players[from].kit.pelt_cd = 2.5;
                    self.heal(from, heal);
                }
                GLASSVEIL => {
                    if self.players[from].kit.shift_primed {
                        self.players[from].kit.shift_primed = false;
                        let inside_mirrors = self.zones.iter().any(|z| z.owner == from
                            && matches!(z.kind, ZoneKind::MirrorClone | ZoneKind::VeilGhost)
                            && z.left > 0.0
                            && (z.x - self.players[from].runner.x).hypot(z.z - self.players[from].runner.z) < z.radius.max(2.6));
                        let bonus = (20.0 + 4.0 * f32::from(level) + 0.20 * stats.attack + 0.20 * stats.spell)
                            * if inside_mirrors { 2.0 } else { 1.0 };
                        self.passive_hit(from, to, bonus, DamageType::Magic, events);
                        self.players[from].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                            TAG_PASSIVE, 1.5, 0.20));
                        events.push(json!({"kind":"crownfall_passive","passive":"color_shift",
                            "seat":seat,"x":at.0,"z":at.1,"bonus":bonus}));
                    }
                    // Active W Ghost mirrors nearby basic attacks onto the same target!
                    let ghost_pos: Option<(usize, (f32, f32))> = self.zones.iter().enumerate()
                        .find(|(_, z)| z.owner == from && z.kind == ZoneKind::VeilGhost && z.left > 0.0)
                        .map(|(zi, z)| (zi, (z.x, z.z)));
                    if let Some((zi, gpos)) = ghost_pos {
                        let reach = stats.range + 2.6;
                        if (at.0 - gpos.0).hypot(at.1 - gpos.1) <= reach {
                            let gyaw = (at.0 - gpos.0).atan2(at.1 - gpos.1);
                            if let Some(z) = self.zones.get_mut(zi) {
                                z.travelled = gyaw;
                            }
                            self.passive_hit(from, to, stats.attack * 0.45, DamageType::Magic, events);
                            events.push(json!({"kind":"pet_arena_auto_launch","seat":seat,
                                "champ":GLASSVEIL,"x":gpos.0,"z":gpos.1,
                                "target_x":at.0,"target_z":at.1}));
                        }
                    }
                }
                VESPERWING if self.players[from].kit.feral => {
                    let bonus = raven_onhit_magic(level, &stats);
                    self.passive_hit(from, to, bonus, DamageType::Magic, events);
                }
                PEBBLEPOP => {
                    let p = &mut self.players[from];
                    p.kit.rock_hits += 1;
                    if p.kit.quartz_rock {
                        let units = self.others_near(from, Struck::Champion(to), at, 3.2, 1);
                        for unit in units {
                            self.splash(from, unit, raw * 0.32, DamageType::Physical, events);
                        }
                    } else if p.kit.rock_hits >= 3 {
                        self.apply_control(to, Some(from), TAG_PASSIVE, Control {
                            kind: EffectKind::Slow, seconds: 1.5, strength: 0.25,
                        }, (0.0, 0.0), events);
                    }
                    if self.players[from].kit.rock_hits >= 3 {
                        self.players[from].kit.rock_hits = 0;
                        let bonus = 28.0 + 5.0 * f32::from(level) + 0.35 * stats.attack;
                        self.passive_hit(from, to, bonus, DamageType::Physical, events);
                        events.push(json!({"kind":"crownfall_passive","passive":"favorite_rock",
                            "seat":seat,"x":at.0,"z":at.1,"quartz":self.players[from].kit.quartz_rock}));
                    }
                }
                SPITJET if self.players[from].kit.in_water
                    || self.players[to].effects.has(EffectKind::Slow) => {
                    let units = self.others_near(from, Struck::Champion(to), at, 2.5, 4);
                    if !units.is_empty() {
                        events.push(json!({"kind":"crownfall_passive","passive":"refraction_shot",
                            "seat":seat,"x":at.0,"z":at.1}));
                    }
                    for unit in units {
                        self.splash(from, unit, raw * 0.35, DamageType::Physical, events);
                    }
                }
                QUILLSTRIDE => {
                    self.players[from].kit.last_rhythm_basic = true;
                }
                SNAPJAWS => {
                    self.snapjaws_hit_track(from, at, events);
                }
                SNAPCLAW => {
                    let p = &mut self.players[from];
                    if p.kit.claw_heat >= 4 {
                        p.kit.claw_heat = 0;
                        p.cooldown[1] = (p.cooldown[1] - 2.0).max(0.0);
                        let bonus = 18.0 + 3.5 * f32::from(level) + 0.18 * stats.spell;
                        self.passive_hit(from, to, bonus, DamageType::Magic, events);
                        events.push(json!({"kind":"crownfall_passive","passive":"claw_heat",
                            "seat":seat,"x":at.0,"z":at.1,"bonus":bonus}));
                    }
                    if self.players[to].effects.remove_from(EffectKind::Mark, Some(seat), TAG_SIGHT) {
                        let bonus = 16.0 + 3.5 * f32::from(level) + 0.16 * stats.spell;
                        self.passive_hit(from, to, bonus, DamageType::Magic, events);
                        self.pop(from, to, "sight", bonus, events);
                    }
                }
                SOOTBARREL => {
                    // Gordie Passive (One-Timer & Frost Burn) + E Power Skate Armor Shred!
                    self.mark(from, to, TAG_ACID, 4.0, 0.0, "frost_burn", events);
                    if self.players[from].kit.gordie_shred_next > 0.0 {
                        self.players[from].kit.gordie_shred_next = 0.0;
                        let shred = (self.players[to].stats().armor * 0.20).max(10.0);
                        self.players[to].effects.apply(Effect::new(
                            EffectKind::Shred, Some(seat), 2, 4.0, shred,
                        ));
                    }
                    if self.players[from].kit.gordie_onetimer > 0 {
                        self.players[from].kit.gordie_onetimer -= 1;
                        let overtime = self.players[from].kit.gordie_powerplay > 0.0;
                        let crit_bonus = raw * 0.80; // Total 180% critical One-Timer damage!
                        self.passive_hit(from, to, crit_bonus, DamageType::Physical, events);
                        let ctrl = if overtime {
                            Control { kind: EffectKind::Stun, seconds: 1.0, strength: 0.0 }
                        } else {
                            Control { kind: EffectKind::Slow, seconds: 1.5, strength: 0.35 }
                        };
                        let blast_rad = if overtime { 3.4 } else { 2.8 };
                        let splash = raw * 0.55;
                        for v in self.champions_near(self.players[from].team, true, at, blast_rad) {
                            if v != to {
                                self.passive_hit(from, v, splash, DamageType::Physical, events);
                            }
                            self.apply_control(v, Some(from), TAG_PASSIVE, ctrl, (0.0, 0.0), events);
                        }
                        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SOOTBARREL,
                            "slot":0,"zone": if overtime { "overtime_onetimer" } else { "one_timer" },
                            "x":at.0,"z":at.1,"radius":blast_rad}));
                    }
                }
                TUSKRAM if self.players[from].kit.steam >= 70.0 => {
                    self.players[from].kit.steam = 0.0;
                    let bonus = 15.0 + 3.0 * f32::from(level) + 0.03 * stats.health;
                    self.players[to].effects.absorb(80.0);
                    self.passive_hit(from, to, bonus, DamageType::Physical, events);
                    self.apply_control(to, Some(from), TAG_PASSIVE, Control {
                        kind: EffectKind::Slow, seconds: 1.5, strength: 0.30,
                    }, (0.0, 0.0), events);
                    events.push(json!({"kind":"crownfall_passive","passive":"blubber_momentum",
                        "seat":seat,"x":at.0,"z":at.1,"bonus":bonus}));
                }
                _ => {}
            }
        }
        if champ == IRONPAW && open {
            if self.players[from].kit.anvil_pos.is_none() {
                let bonus = hammer_anvil_bonus(level, &stats);
                if !landed.killed {
                    self.passive_hit(from, to, bonus, DamageType::Magic, events);
                }
                self.players[from].effects.apply(Effect::new(EffectKind::Fortify, Some(seat),
                    TAG_PASSIVE, HAMMER_ANVIL_FORTIFY_SECONDS, HAMMER_ANVIL_FORTIFY));
            }
            let existing = self.players[to].effects.find(EffectKind::Mark, Some(seat), TAG_FORGED)
                .map(|row| row.strength);
            if existing == Some(2.0) {
                self.trigger_forged_pop(from, to, events);
            } else if !landed.killed {
                self.mark(from, to, TAG_FORGED, FORGED_SECONDS, 1.0, "forged", events);
            }
        }
        self.basic_follow(from, Struck::Champion(to), at, raw, events);
        // Gordie W (Give & Go): if the attacker is linked to an allied Gordie, zip a glowing Pass Puck to him!
        let attacker_team = self.players[from].team;
        let from_pos = (self.players[from].runner.x, self.players[from].runner.z);
        for gi in 0..self.players.len() {
            if gi == from || self.players[gi].team != attacker_team || self.players[gi].champ != SOOTBARREL {
                continue;
            }
            if let Some((ally, left, icd)) = self.players[gi].kit.gordie_pass_link {
                if ally == from && left > 0.0 && icd <= 0.0 && self.active_in_arena(gi) {
                    let gpos = (self.players[gi].runner.x, self.players[gi].runner.z);
                    let gseat = self.players[gi].seat;
                    let g = &mut self.players[gi];
                    g.kit.gordie_pass_link = Some((ally, left, 2.0));
                    g.kit.gordie_onetimer = (g.kit.gordie_onetimer + 1).min(3);
                    g.kit.gordie_onetimer_left = 6.0;
                    g.effects.apply(Effect::new(EffectKind::Haste, Some(gseat), 1, 2.0, 0.25));
                    events.push(json!({"kind":"pet_arena_blast","seat":gseat,"champ":SOOTBARREL,
                        "slot":1,"zone":"give_and_go","x":gpos.0,"z":gpos.1,
                        "from_x":from_pos.0,"from_z":from_pos.1,"radius":2.2}));
                }
            }
        }
        landed
    }
    /// A basic attack landing on a pet or a camp creature. Returns whether
    /// it died.
    pub(super) fn basic_hit_pet(&mut self, from: usize, minion: usize, events: &mut Vec<Value>)
        -> bool {
        let (bonus, empowered) = self.basic_empower(from);
        let lane_bonus = if self.minions[minion].camp.is_none() { PET_LAST_HIT_BONUS } else { 0.0 };
        let raw = self.players[from].stats().attack + bonus;
        let (id, at) = (self.minions[minion].id, (self.minions[minion].x, self.minions[minion].z));
        let is_camp = self.minions[minion].camp.is_some();
        let mut dead = self.basic_on_pet(from, minion, bonus + lane_bonus, events);
        if self.players[from].champ == IRONPAW && self.players[from].kit.anvil_pos.is_none() {
            let p = &self.players[from];
            let anvil_bonus = hammer_anvil_bonus(p.level, &p.stats());
            let seat = p.seat;
            self.players[from].effects.apply(Effect::new(EffectKind::Fortify, Some(seat),
                TAG_PASSIVE, HAMMER_ANVIL_FORTIFY_SECONDS, HAMMER_ANVIL_FORTIFY));
            if is_camp && !dead {
                dead |= self.damage_pet(minion, anvil_bonus, Some(from), events);
            }
        }
        if !dead && self.players[from].champ == VESPERWING && self.players[from].kit.feral {
            let p = &self.players[from];
            let raven_bonus = raven_onhit_magic(p.level, &p.stats());
            dead |= self.damage_pet(minion, raven_bonus, Some(from), events);
        }
        if !dead && self.players[from].champ == DUSKQUILL {
            self.quill_pet(from, minion, if empowered { 2 } else { 1 });
        }
        self.basic_follow(from, Struck::Pet(id), at, raw, events);
        dead
    }
    pub(super) fn final_cut_refund(&mut self, index: usize, victim: u8) {
        let p = &mut self.players[index];
        if p.kit.final_cut.is_some_and(|(seat, until)| seat == victim && self.time <= until) {
            p.kit.final_cut = None;
            p.cooldown[3] *= 1.0 - FINAL_CUT_REFUND;
        }
    }
    pub(super) fn guillotine_refund(&mut self, index: usize, victim: u8) {
        let p = &mut self.players[index];
        if p.kit.guillotine.is_some_and(|(seat, until)| seat == victim && self.time <= until) {
            p.kit.guillotine = None;
            p.cooldown[3] *= 1.0 - GUILLOTINE_REFUND;
        }
    }
    /// What a knock-out means to the kits of the champions credited.
    pub(super) fn kits_on_takedown(&mut self, credited: &[usize], victim: u8,
        events: &mut Vec<Value>) {
        for &index in credited {
            if self.players[index].champ == 1 && self.players[index].in_play() {
                let p = &mut self.players[index];
                let seat = p.seat;
                // Assassin exit window on takedown: brief escape haste + partial Blink refund,
                // keeping post-burst downtime meaningful rather than infinite spam.
                p.cooldown[2] *= 0.55;
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_PASSIVE, 1.5, 0.30));
            }
            if self.players[index].champ == SLEETJAW && self.active_in_arena(index) {
                // Velor R (Final Stroke): Takedowns refresh R for 8 seconds!
                let p = &mut self.players[index];
                if p.kit.final_stroke_window <= 0.0 {
                    p.kit.final_stroke_saved_cd = p.cooldown[3];
                }
                p.cooldown[3] = 0.0;
                p.kit.final_stroke_window = 8.0;
                events.push(json!({"kind":"crownfall_passive","passive":"final_stroke_reset",
                    "seat":p.seat,"x":p.runner.x,"z":p.runner.z,"seconds":8.0}));
            }
            if self.players[index].champ == KESTREL && self.players[index].in_play() {
                self.players[index].cooldown[2] *= 0.5;
            }
            if self.players[index].champ == NIGHTLYNX && self.players[index].in_play() {
                let stats = self.players[index].stats();
                let p = &mut self.players[index];
                p.cooldown[1] = 0.0;
                p.mana = (p.mana + VEIL_MANA_REFUND).min(stats.mana);
            }
            if self.players[index].champ == BUNKERCRAB && self.players[index].in_play() {
                let drop_at = self.players.iter().find(|p| p.seat == victim)
                    .map_or((self.players[index].runner.x, self.players[index].runner.z), |v| (v.runner.x, v.runner.z));
                self.spawn_scrap_pile(index, drop_at);
            }
            if self.players[index].champ == ECHOJAY && self.players[index].kit.echo_rush_left > 0.0
                && self.players[index].in_play() {
                let p = &mut self.players[index];
                p.kit.echo_rush_charges = (p.kit.echo_rush_charges + 1).min(3);
                p.kit.echo_rush_left = (p.kit.echo_rush_left + 5.0).min(10.0);
            }
            if self.players[index].kit.frenzy > 0.0 {
                self.players[index].kit.frenzy += FRENZY_EXTENSION;
                let (seat, left) = (self.players[index].seat, self.players[index].kit.frenzy);
                self.players[index].effects.apply(Effect::new(EffectKind::Haste, Some(seat), 3,
                    left, FRENZY_SPEED));
            }
            if self.players[index].champ == HONEYGRIT && self.players[index].kit.berserk_left > 0.0
                && self.players[index].in_play() {
                let (seat, at) = (self.players[index].seat,
                    (self.players[index].runner.x, self.players[index].runner.z));
                let team = self.players[index].team;
                for foe in self.champions_near(team, true, at, 4.5) {
                    self.apply_control(foe, Some(index), 3, Control {
                        kind: EffectKind::Slow, seconds: 1.8, strength: 0.45,
                    }, (0.0, 0.0), events);
                }
                events.push(json!({"kind":"crownfall_passive","passive":"thick_pelt",
                    "seat":seat,"x":at.0,"z":at.1}));
            }
            self.final_cut_refund(index, victim);
            self.guillotine_refund(index, victim);
        }
    }
    /// Pulses Thornhide's bramble ring if his Barkskin shield just broke or ended.
    pub(super) fn check_barkskin_pulse(&mut self, index: usize, events: &mut Vec<Value>) {
        let p = &self.players[index];
        if p.champ != 3 || !p.kit.barkskin { return; }
        let seat = p.seat;
        let still_up = p.effects.rows().iter().any(|row|
            row.kind == EffectKind::Shield && row.source == Some(seat) && row.tag == 1);
        if still_up { return; }
        self.players[index].kit.barkskin = false;
        if !self.active_in_arena(index) { return; }
        let max_hp = self.players[index].stats().health;
        let base_raw = bramble_damage(self.players[index].level) * 1.4;
        let thorn_bonus = 0.04 * max_hp;
        let team = self.players[index].team;
        let at = (self.players[index].runner.x, self.players[index].runner.z);
        let mut thorned_hits = 0usize;
        for victim in self.champions_near(team, true, at, 2.6) {
            let open = !self.players[victim].effects.untouchable();
            let thorned = open && self.players[victim].effects.remove_from(
                EffectKind::Mark, Some(seat), TAG_THORN);
            let raw = base_raw + if thorned { thorn_bonus } else { 0.0 };
            let landed = self.passive_hit(index, victim, raw, DamageType::Magic, events);
            if thorned && !landed.blocked {
                thorned_hits += 1;
                self.pop(index, victim, "thorn", thorn_bonus, events);
            }
        }
        if thorned_hits > 0 {
            self.heal(index, (40.0 + 0.04 * max_hp) * thorned_hits as f32);
        }
        if self.time >= DRAFT {
            self.blast_pets(index, at, 2.6, base_raw, None, events);
        } else {
            let (sx, sz, thorned) = {
                let spar = &self.spar[team as usize];
                (spar.x, spar.z, spar.thorn > 0.0)
            };
            if (sx - at.0).hypot(sz - at.1) < 2.6 + 0.55 {
                let raw = base_raw + if thorned { thorn_bonus } else { 0.0 };
                self.damage_spar_bot(team as usize, raw);
                if thorned {
                    self.spar[team as usize].thorn = 0.0;
                    self.heal(index, 40.0 + 0.04 * max_hp);
                    events.push(json!({
                        "kind": "pet_arena_blast", "seat": seat, "champ": 3, "slot": 1,
                        "zone": "bramble_reflect", "x": sx, "z": sz, "radius": 2.2
                    }));
                }
            }
        }
        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":3,"slot":1,
            "zone":"barkskin","x":at.0,"z":at.1,"radius":2.6}));
    }
    /// Runs a champion's kit clocks down a tick.
    pub(super) fn step_kit(&mut self, index: usize, dt: f32, events: &mut Vec<Value>) {
        let seen = matches!(self.players[index].champ, 1 | GLASSVEIL | CLOCKOWL) && {
            let team = self.players[index].team;
            self.players.iter().position(|p| p.team != team)
                .is_some_and(|enemy| !self.hidden_from(enemy, index))
        };
        let in_pile = false;
        let spitjet_in_water = self.players[index].champ == SPITJET && {
            let p = &self.players[index];
            let (px, pz) = (p.runner.x, p.runner.z);
            self.layout().on_stream(px, pz) || self.zones.iter().any(|z|
                z.owner == index && z.kind == ZoneKind::WaterPuddle && z.left > 0.0
                && (z.x - px).hypot(z.z - pz) < z.radius)
        };
        let quirky_near_hidden = self.players[index].champ == QUIRKYBILL && self.players[index].in_play() && {
            let p = &self.players[index];
            let (px, pz, team) = (p.runner.x, p.runner.z, p.team);
            self.players.iter().enumerate().any(|(other, e)| e.team != team && e.in_play()
                && (e.runner.x - px).hypot(e.runner.z - pz) <= 5.5
                && (self.pile_at(e.runner.x, e.runner.z).is_some() || self.hidden_from(index, other)))
        };
        let veil_pet_alive = self.players[index].kit.veil_pet
            .is_some_and(|(id, _)| self.minions.iter().any(|m| m.id == id && m.hp > 0.0));
        let in_play = self.active_in_arena(index);
        let p = &mut self.players[index];
        let haste = p.stats().haste;
        let champ = p.champ;
        let pos = (p.runner.x, p.runner.z);
        let kit = &mut p.kit;
        kit.empower = (kit.empower - dt).max(0.0);
        kit.quick = (kit.quick - dt).max(0.0);
        kit.frenzy = (kit.frenzy - dt).max(0.0);
        kit.claw_cd = (kit.claw_cd - dt).max(0.0);
        kit.mucus_cd = (kit.mucus_cd - dt).max(0.0);
        kit.carapace_cd = (kit.carapace_cd - dt).max(0.0);
        kit.veil_reset_cd = (kit.veil_reset_cd - dt).max(0.0);
        kit.veil_spar = (kit.veil_spar - dt).max(0.0);
        if kit.veil_spar <= 0.0 {
            kit.veil_spar_proc = false;
        }
        kit.ambush_cd = (kit.ambush_cd - dt).max(0.0);
        kit.bubble_empowers = (kit.bubble_empowers - dt).max(0.0);
        kit.shrine_bell_cd = (kit.shrine_bell_cd - dt).max(0.0);
        kit.horn_rush_window = (kit.horn_rush_window - dt).max(0.0);
        kit.timber_cd = (kit.timber_cd - dt).max(0.0);
        kit.prey_spar = (kit.prey_spar - dt).max(0.0);
        kit.q_bounce_window = (kit.q_bounce_window - dt).max(0.0);
        kit.pelt_cd = (kit.pelt_cd - dt).max(0.0);
        kit.berserk_left = (kit.berserk_left - dt).max(0.0);
        kit.shell_cd = (kit.shell_cd - dt).max(0.0);
        kit.regrow_cd = (kit.regrow_cd - dt).max(0.0);
        kit.sense_cd = (kit.sense_cd - dt).max(0.0);
        kit.in_water = spitjet_in_water;
        if kit.rhythm > 0 {
            kit.rhythm_left = (kit.rhythm_left - dt).max(0.0);
            if kit.rhythm_left <= 0.0 {
                kit.rhythm = 0;
            }
        }
        if kit.echo_stacks > 0 || kit.echo_last_slot.is_some() {
            kit.echo_left = (kit.echo_left - dt).max(0.0);
            if kit.echo_left <= 0.0 {
                kit.echo_stacks = 0;
                kit.echo_last_slot = None;
            }
        }
        if kit.jackpot_left > 0.0 {
            kit.jackpot_left = (kit.jackpot_left - dt).max(0.0);
            if kit.jackpot_left <= 0.0 {
                kit.jackpot_hits = 0;
            }
        }
        let mut multiball_fire: Option<(f32, f32)> = None;
        if let Some((shots_left, mut next_t, center_yaw, sphere_dmg)) = kit.multiball_burst {
            if !in_play || champ != KESTREL {
                kit.multiball_burst = None;
            } else {
                next_t -= dt;
                if next_t <= 0.0 {
                    multiball_fire = Some((center_yaw, sphere_dmg));
                    kit.multiball_burst = if shots_left > 1 {
                        Some((shots_left - 1, 0.13, center_yaw, sphere_dmg))
                    } else {
                        None
                    };
                } else {
                    kit.multiball_burst = Some((shots_left, next_t, center_yaw, sphere_dmg));
                }
            }
        }
        let mut furnace_tick = false;
        let mut overheat_tick = false;
        if champ == CINDERCLAW {
            if !in_play {
                kit.furnace_left = 0.0;
                kit.furnace_age = 0.0;
                kit.overheat_left = 0.0;
            } else {
                if kit.furnace_left > 0.0 {
                    kit.furnace_left = (kit.furnace_left - dt).max(0.0);
                    kit.furnace_age += dt;
                    kit.furnace_pulse -= dt;
                    if kit.furnace_pulse <= 0.0 {
                        kit.furnace_pulse = 0.50;
                        furnace_tick = true;
                    }
                    if kit.furnace_left <= 0.0 {
                        kit.furnace_age = 0.0;
                    }
                }
                if kit.overheat_left > 0.0 {
                    kit.overheat_left = (kit.overheat_left - dt).max(0.0);
                    kit.overheat_pulse -= dt;
                    if kit.overheat_pulse <= 0.0 {
                        kit.overheat_pulse = 0.50;
                        overheat_tick = true;
                    }
                    if kit.overheat_left <= 0.0 {
                        kit.ignis_heat = 0.0;
                    }
                } else if kit.ignis_heat > 0.0 {
                    kit.ignis_heat = (kit.ignis_heat - 4.5 * dt).max(0.0);
                }
            }
        }
        if kit.flip_reset_cd > 0.0 {
            kit.flip_reset_cd = (kit.flip_reset_cd - dt).max(0.0);
            if kit.flip_reset_cd <= 0.0 {
                kit.flip_reset_used = false;
            }
        }
        kit.flip_q_cd = (kit.flip_q_cd - dt).max(0.0);
        kit.dig_cd = (kit.dig_cd - dt).max(0.0);
        let mut sno_w_tick = false;
        let mut sno_slush_drop: Option<(f32, f32)> = None;
        if champ == 6 {
            if !in_play {
                kit.sno_w_left = 0.0;
                kit.snow_mass = 0.0;
            } else {
                kit.snow_melt_cd = (kit.snow_melt_cd - dt).max(0.0);
                let spd = p.runner.vx.hypot(p.runner.vz);
                if spd > 0.3 {
                    kit.snow_mass = (kit.snow_mass + 6.5 * dt).min(100.0);
                }
                if kit.snow_mass >= 10.0 {
                    let ratio = (kit.snow_mass / 100.0).clamp(0.0, 1.0);
                    kit.scale_mult = kit.scale_mult.max(1.0 + 0.36 * ratio);
                    kit.scale_left = kit.scale_left.max(0.35);
                    p.effects.apply(Effect::new(
                        EffectKind::Fortify, Some(p.seat), TAG_PASSIVE, 0.35, 4.0 + 24.0 * ratio,
                    ));
                }
                if kit.snow_melt_cd <= 0.0 && kit.snow_mass >= 15.0 && self.time - p.hurt_at <= 0.15 {
                    kit.snow_mass = (kit.snow_mass - 12.0).max(0.0);
                    kit.snow_melt_cd = 2.8;
                    sno_slush_drop = Some(pos);
                }
                if kit.sno_w_left > 0.0 {
                    kit.sno_w_left = (kit.sno_w_left - dt).max(0.0);
                    kit.sno_w_pulse -= dt;
                    if kit.sno_w_pulse <= 0.0 {
                        kit.sno_w_pulse = 0.50;
                        sno_w_tick = true;
                    }
                }
            }
        }
        if kit.fetch_left > 0.0 {
            kit.fetch_left = (kit.fetch_left - dt).max(0.0);
            if kit.fetch_left <= 0.0 {
                kit.fetch_target = None;
                kit.fetch_pos = None;
                kit.fetch_spar = false;
            }
        }
        if champ == RUMBLEHORN && !in_play {
            kit.scent_active = false;
            kit.fetch_left = 0.0;
            kit.fetch_target = None;
            kit.fetch_pos = None;
            kit.fetch_spar = false;
        }
        if kit.echo_rush_left > 0.0 {
            kit.echo_rush_left = (kit.echo_rush_left - dt).max(0.0);
            kit.echo_rush_cd = (kit.echo_rush_cd - dt).max(0.0);
            if kit.echo_rush_left <= 0.0 {
                kit.echo_rush_charges = 0;
            }
        }
        let mut umbral_pop: Option<(usize, f32)> = None;
        if let Some((victim, left, stored)) = &mut kit.umbral_mark {
            *left -= dt;
            if *left <= 0.0 {
                umbral_pop = Some((*victim, *stored));
                kit.umbral_mark = None;
            }
        }
        let mut umbral_spar_pop: Option<f32> = None;
        if kit.umbral_spar.0 > 0.0 {
            kit.umbral_spar.0 -= dt;
            if kit.umbral_spar.0 <= 0.0 {
                umbral_spar_pop = Some(kit.umbral_spar.1);
                kit.umbral_spar = (0.0, 0.0);
            }
        }
        if kit.moth_q_left > 0.0 {
            kit.moth_q_left = (kit.moth_q_left - dt).max(0.0);
            if kit.moth_q_left <= 0.0 {
                kit.moth_q_stage = 0;
                kit.moth_q_target = None;
            }
        }
        if kit.hook_busy > 0.0 {
            kit.hook_busy = (kit.hook_busy - dt).max(0.0);
        }
        if kit.spar_hooked > 0.0 {
            kit.spar_hooked = (kit.spar_hooked - dt).max(0.0);
        }
        if kit.inflate > 0 {
            kit.inflate_left = (kit.inflate_left - dt).max(0.0);
            if kit.inflate_left <= 0.0 {
                kit.inflate = 0;
            }
        }
        if champ == TUSKRAM && in_play {
            let spd = p.runner.vx.hypot(p.runner.vz);
            if spd > 0.3 {
                kit.steam = (kit.steam + 35.0 * dt).min(100.0);
                if kit.steam >= 25.0 {
                    let haste = 0.18 * (kit.steam / 100.0);
                    p.effects.apply(Effect::new(EffectKind::Haste, Some(p.seat), TAG_PASSIVE, 0.3, haste));
                }
            } else {
                kit.steam = (kit.steam - 18.0 * dt).max(0.0);
            }
        }
        let mut scrap_combat_drop: Option<(f32, f32)> = None;
        if champ == BUNKERCRAB && in_play {
            kit.scrap_combat_cd = (kit.scrap_combat_cd - dt).max(0.0);
            if kit.scrap_combat_cd <= 0.0 && self.time - p.hurt_at <= 1.5 {
                kit.scrap_combat_cd = SCRAP_COMBAT_INTERVAL;
                let angle = p.facing + 1.1;
                scrap_combat_drop = Some((pos.0 + angle.sin() * 2.5, pos.1 + angle.cos() * 2.5));
            }
        }
        if kit.fury_stacks > 0 {
            kit.fury_left = (kit.fury_left - dt).max(0.0);
            if kit.fury_left <= 0.0 {
                kit.fury_stacks = 0;
            }
        }
        kit.spin_left = 0.0;
        if champ == IRONPAW {
            if let Some((ax, az)) = kit.anvil_pos {
                if (ax - pos.0).hypot(az - pos.1) > ANVIL_LEASH {
                    kit.anvil_pos = None;
                }
            }
        } else {
            kit.anvil_pos = None;
        }
        kit.bellow_left = 0.0;
        if let Some((id, left)) = kit.veil_pet {
            let left = left - dt;
            kit.veil_pet = if veil_pet_alive && left > 0.0 { Some((id, left)) } else { None };
        }
        if kit.salvage_stacks > 0 {
            kit.salvage_left -= dt;
            if kit.salvage_left <= 0.0 {
                kit.salvage_stacks = 0;
                kit.salvage_left = 0.0;
            }
        }
        if kit.charges > 0 {
            kit.charges_left -= dt;
            if kit.charges_left <= 0.0 { kit.charges = 0; }
        }
        if kit.volley_charges > 0 {
            kit.volley_left -= dt;
            if kit.volley_left <= 0.0 {
                kit.volley_charges = 0;
                kit.volley_left = 0.0;
            }
        }
        if kit.roost > 0.0 {
            kit.roost = (kit.roost - dt).max(0.0);
            kit.roost_age += dt;
            if p.effects.has(EffectKind::Knock) { kit.roost = 0.0; }
            if kit.roost == 0.0 {
                events.push(json!({"kind":"crownfall_roost","seat":p.seat,"on":false,
                    "x":p.runner.x,"z":p.runner.z}));
            }
        }
        if kit.pods_used > 0 {
            kit.pod_timer -= dt;
            if kit.pod_timer <= 0.0 {
                kit.pods_used -= 1;
                let rank = p.ranks[1].max(1);
                kit.pod_timer = if kit.pods_used > 0 {
                    ability_spec(9, 1).cooldown_at(1, rank, haste)
                } else { 0.0 };
            }
        }
        if kit.volt_zip_cd > 0.0 {
            kit.volt_zip_cd = (kit.volt_zip_cd - dt).max(0.0);
        }
        if kit.spar_volt_zip_lock > 0.0 {
            kit.spar_volt_zip_lock = (kit.spar_volt_zip_lock - dt).max(0.0);
        }
        if !kit.pet_storm_marks.is_empty() {
            for (_, left) in &mut kit.pet_storm_marks {
                *left -= dt;
            }
            kit.pet_storm_marks.retain(|(_, left)| *left > 0.0);
        }
        if kit.volt_zip_used > 0 {
            kit.volt_zip_timer -= dt;
            if kit.volt_zip_timer <= 0.0 {
                kit.volt_zip_used -= 1;
                let rank = p.ranks[2].max(1);
                kit.volt_zip_timer = if kit.volt_zip_used > 0 {
                    ability_spec(VOLTRAM, 2).cooldown_at(2, rank, haste)
                } else { 0.0 };
            }
        }
        if p.champ == 1 {
            let kit = &mut p.kit;
            if kit.veiled > 0.0 {
                kit.veiled = (kit.veiled - dt).max(0.0);
                if kit.veiled == 0.0 { kit.claw_primed = true; }
            }
            kit.unseen = if seen { 0.0 } else { kit.unseen + dt };
        }
        if matches!(p.champ, GLASSVEIL | CLOCKOWL) {
            let kit = &mut p.kit;
            kit.unseen = if seen { 0.0 } else { kit.unseen + dt };
            if kit.unseen >= 1.2 {
                if p.champ == GLASSVEIL { kit.shift_primed = true; }
                if p.champ == CLOCKOWL { kit.silent_primed = true; }
            }
        }
        if in_pile {
            let amount = p.stats().health * MYCELIUM_REGEN * dt;
            Self::heal_one(p, amount);
        }
        if self.players[index].champ == FLINTFINCH && self.players[index].kit.roost > 0.0
            && self.players[index].in_play() {
            let seat = self.players[index].seat;
            let team = self.players[index].team;
            let at = (self.players[index].runner.x, self.players[index].runner.z);
            for ally in self.champions_near(team, false, at, 5.5) {
                if ally != index {
                    self.players[ally].effects.apply(Effect::new(EffectKind::Rallied,
                        Some(seat), 3, 0.6, 0.12));
                }
            }
        }
        if let Some((victim, stored)) = umbral_pop {
            let p = &self.players[index];
            let rank = p.ranks[3].max(1);
            let spec = ability_spec(LOOMMOTH, 3);
            let share = spec.power_at(3, rank);
            let pop_dmg = 75.0 + 35.0 * f32::from(rank) + stored * share;
            if self.players[victim].in_play() {
                let (vx, vz) = (self.players[victim].runner.x, self.players[victim].runner.z);
                let seat = self.players[index].seat;
                self.deal_damage(victim, Hit::new(pop_dmg, DamageType::Magic,
                    Origin::Champion(index), 3), events);
                self.pop(index, victim, "umbral", pop_dmg, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":LOOMMOTH,"slot":3,
                    "zone":"umbral_pop","x":vx,"z":vz,"radius":2.6}));
            }
        }
        if let Some(stored) = umbral_spar_pop {
            let team = self.players[index].team as usize;
            let rank = self.players[index].ranks[3].max(1);
            let share = ability_spec(LOOMMOTH, 3).power_at(3, rank);
            let pop_dmg = 75.0 + 35.0 * f32::from(rank) + stored * share;
            let (sx, sz) = (self.spar[team].x, self.spar[team].z);
            let seat = self.players[index].seat;
            self.damage_spar_bot(team, pop_dmg);
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":LOOMMOTH,"slot":3,
                "zone":"umbral_pop","x":sx,"z":sz,"radius":2.6}));
        }
        if let Some(drop_at) = scrap_combat_drop {
            self.spawn_scrap_pile(index, drop_at);
        }
        if let Some((syaw, sphere_dmg)) = multiball_fire {
            self.fire_barnaby_multiball_orb(index, syaw, sphere_dmg, events);
        }
        if furnace_tick {
            let p = &self.players[index];
            let rank = p.ranks[1].max(1);
            let w_dmg = ability_spec(CINDERCLAW, 1).damage_at(1, rank, &p.stats()) * 0.13;
            let at = (p.runner.x, p.runner.z);
            let team = p.team;
            let seat = p.seat;
            for victim in self.champions_near(team, true, at, 3.6) {
                self.ability_strike(index, victim, 1, w_dmg, None, (0.0, 0.0), events);
                self.ignis_ignite(index, victim, 5.0, events);
            }
            if self.time >= DRAFT {
                self.blast_pets(index, at, 3.6, w_dmg, None, events);
            } else {
                let spar = &self.spar[team as usize];
                if (spar.x - at.0).hypot(spar.z - at.1) < 3.6 {
                    self.damage_spar_bot(team as usize, w_dmg);
                    self.ignis_add_heat(index, 8.0, events);
                }
            }
            events.push(json!({"kind":"crownfall_zone_pulse","zone":"blast_furnace",
                "seat":seat,"x":at.0,"z":at.1,"radius":3.6}));
        }
        if overheat_tick {
            let p = &self.players[index];
            let aura_dmg = 7.5 + 1.4 * f32::from(p.level) + 0.07 * p.stats().spell;
            let at = (p.runner.x, p.runner.z);
            let team = p.team;
            let seat = p.seat;
            for victim in self.champions_near(team, true, at, 3.2) {
                self.ability_strike(index, victim, 1, aura_dmg, None, (0.0, 0.0), events);
            }
            if self.time >= DRAFT {
                self.blast_pets(index, at, 3.2, aura_dmg, None, events);
            } else {
                let spar = &self.spar[team as usize];
                if (spar.x - at.0).hypot(spar.z - at.1) < 3.2 {
                    self.damage_spar_bot(team as usize, aura_dmg);
                }
            }
            events.push(json!({"kind":"crownfall_zone_pulse","zone":"overheat_aura",
                "seat":seat,"x":at.0,"z":at.1,"radius":3.2}));
        }
        if let Some(slush_pos) = sno_slush_drop {
            let at = self.layout().clamp_bounds(slush_pos);
            self.add_zone(index, ZoneKind::SnoSlush, at, 2.6, 0.0, 3.5, 0.0);
            events.push(json!({"kind":"crownfall_zone_pulse","zone":"sno_slush",
                "seat":self.players[index].seat,"x":at.0,"z":at.1,"radius":2.6}));
        }
        if sno_w_tick {
            let (seat, team, at, w_dmg, heal_tick) = {
                let p = &self.players[index];
                let rank = p.ranks[1].max(1);
                let stats = p.stats();
                let spec = ability_spec(6, 1);
                let missing = (stats.health - p.hp).max(0.0);
                (
                    p.seat,
                    p.team,
                    (p.runner.x, p.runner.z),
                    spec.damage_at(1, rank, &stats) * 0.55,
                    spec.heal_at(1, rank, &stats) * 0.25 + missing * 0.025,
                )
            };
            let mut hits = 0usize;
            for victim in self.champions_near(team, true, at, 4.0) {
                let slow = Some(Control { kind: EffectKind::Slow, seconds: 0.75, strength: 0.25 });
                self.ability_strike(index, victim, 1, w_dmg, slow, (0.0, 0.0), events);
                hits += 1;
            }
            if self.time >= DRAFT {
                self.blast_pets(index, at, 4.0, w_dmg * 0.75, None, events);
            } else {
                let spar = &self.spar[team as usize];
                if (spar.x - at.0).hypot(spar.z - at.1) < 4.0 {
                    self.damage_spar_bot(team as usize, w_dmg);
                    hits += 1;
                }
            }
            if hits > 0 {
                self.heal(index, heal_tick * (hits.min(4) as f32));
            }
            events.push(json!({"kind":"crownfall_zone_pulse","zone":"frostbite_melt",
                "seat":seat,"x":at.0,"z":at.1,"radius":4.0}));
        }
        if self.players[index].champ == RUMBLEHORN && self.active_in_arena(index) {
            // Marrow Passive (Bloodhound's Scent): sense enemies within 18 u for up to +35% MS
            // and reveal camouflaged/stealthed foes within 4.5 u!
            let (seat, team, px, pz) = {
                let p = &self.players[index];
                (p.seat, p.team, p.runner.x, p.runner.z)
            };
            let mut nearest_dist = f32::INFINITY;
            let mut to_reveal: Vec<usize> = Vec::new();
            for other in 0..self.players.len() {
                let e = &self.players[other];
                if e.team != team && e.in_play() {
                    let d = (e.runner.x - px).hypot(e.runner.z - pz);
                    if d <= 18.0 && d < nearest_dist {
                        nearest_dist = d;
                    }
                    if d <= 4.5 {
                        to_reveal.push(other);
                    }
                }
            }
            if self.time < DRAFT {
                let sp = &self.spar[team as usize];
                let d = (sp.x - px).hypot(sp.z - pz);
                if d <= 18.0 && d < nearest_dist {
                    nearest_dist = d;
                }
            }
            let active = nearest_dist <= 18.0;
            self.players[index].kit.scent_active = active;
            if active {
                let haste = (0.15 + 0.20 * (1.0 - (nearest_dist / 18.0).clamp(0.0, 1.0))).min(0.35);
                self.players[index].effects.apply(Effect::new(
                    EffectKind::Haste, Some(seat), TAG_PASSIVE, 0.35, haste,
                ));
            }
            for other in to_reveal {
                self.players[other].effects.apply(Effect::new(
                    EffectKind::Reveal, Some(seat), TAG_PASSIVE, 0.6, 0.0,
                ));
            }
        }
        if self.players[index].champ == SLEETJAW && self.active_in_arena(index) {
            // Velor Passive (Living Calligraphy), E (Shadow Submerged), & R (Final Stroke)!
            let seat = self.players[index].seat;
            let team = self.players[index].team;
            if self.players[index].kit.ink_blot_spar > 0.0 {
                self.players[index].kit.ink_blot_spar = (self.players[index].kit.ink_blot_spar - dt).max(0.0);
            }
            let on_ink = self.velor_on_ink(index);
            if on_ink {
                let p = &mut self.players[index];
                p.kit.ink_puddle_time = (p.kit.ink_puddle_time + dt).min(10.0);
                if p.kit.ink_puddle_time >= 1.0 && !p.effects.has(EffectKind::Reveal) {
                    p.kit.ink_camo = true;
                }
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_PASSIVE, 0.35, 0.25));
            } else {
                let p = &mut self.players[index];
                p.kit.ink_puddle_time = 0.0;
                p.kit.ink_camo = false;
            }
            if self.players[index].kit.ink_submerged > 0.0 {
                let next = (self.players[index].kit.ink_submerged - dt).max(0.0);
                if next <= 0.0 {
                    self.emerge_velor_submerged(index, events);
                } else {
                    let swim = if on_ink { 0.75 } else { 0.55 };
                    let p = &mut self.players[index];
                    p.kit.ink_submerged = next;
                    p.effects.apply(Effect::new(EffectKind::Untouchable, Some(seat), 2, 0.25, 0.0));
                    p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 2, 0.25, swim));
                }
            }
            if self.players[index].kit.final_stroke_window > 0.0 {
                let next = (self.players[index].kit.final_stroke_window - dt).max(0.0);
                self.players[index].kit.final_stroke_window = next;
                if next <= 0.0 {
                    let saved = self.players[index].kit.final_stroke_saved_cd;
                    self.players[index].kit.final_stroke_saved_cd = 0.0;
                    if saved > 0.0 && self.players[index].cooldown[3] <= 0.0 {
                        self.players[index].cooldown[3] = saved;
                    }
                }
            }
            let trigger_warrant = if let Some((target, left, rank)) = self.players[index].kit.death_warrant {
                let next = left - dt;
                if next <= 0.0 {
                    self.players[index].kit.death_warrant = None;
                    Some((target, rank))
                } else {
                    self.players[index].kit.death_warrant = Some((target, next, rank));
                    None
                }
            } else {
                None
            };
            if let Some((target, rank)) = trigger_warrant {
                let from = (self.players[index].runner.x, self.players[index].runner.z);
                let stats = self.players[index].stats();
                let spec = ability_spec(SLEETJAW, 3);
                let base_dmg = spec.damage_at(3, rank, &stats);
                let exec_scale = spec.power_at(3, rank);
                if target == usize::MAX && self.time < DRAFT {
                    let sp = (self.spar[team as usize].x, self.spar[team as usize].z);
                    let dx = sp.0 - from.0;
                    let dz = sp.1 - from.1;
                    let d = dx.hypot(dz).max(0.01);
                    let behind = self.layout().clamp_bounds((sp.0 + dx / d * 1.35, sp.1 + dz / d * 1.35));
                    let miss = (1.0 - self.spar[team as usize].hp / SPAR_HP).clamp(0.0, 1.0);
                    let raw = base_dmg * (1.0 + exec_scale * miss);
                    self.players[index].runner.x = behind.0;
                    self.players[index].runner.z = behind.1;
                    self.players[index].facing = (sp.0 - behind.0).atan2(sp.1 - behind.1);
                    self.players[index].kit.travel = None;
                    self.damage_spar_bot(team as usize, raw);
                    self.spawn_ink_puddle(index, sp, 2.6);
                    events.push(json!({"kind":"crownfall_blink","seat":seat,"champ":SLEETJAW,"slot":3,
                        "from_x":from.0,"from_z":from.1,"to_x":behind.0,"to_z":behind.1}));
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SLEETJAW,"slot":3,
                        "zone":"final_stroke","x":sp.0,"z":sp.1,"radius":3.2}));
                } else if let Some(tp) = self.players.get(target) {
                    if tp.in_play() && !tp.effects.untouchable() {
                        let tpos = (tp.runner.x, tp.runner.z);
                        let dx = tpos.0 - from.0;
                        let dz = tpos.1 - from.1;
                        let d = dx.hypot(dz).max(0.01);
                        let behind = self.layout().clamp_bounds((tpos.0 + dx / d * 1.35, tpos.1 + dz / d * 1.35));
                        let miss = (1.0 - tp.hp / tp.stats().health.max(1.0)).clamp(0.0, 1.0);
                        let raw = base_dmg * (1.0 + exec_scale * miss);
                        self.players[index].runner.x = behind.0;
                        self.players[index].runner.z = behind.1;
                        self.players[index].facing = (tpos.0 - behind.0).atan2(tpos.1 - behind.1);
                        self.players[index].kit.travel = None;
                        let landed = self.ability_strike(index, target, 3, raw, None, (0.0, 0.0), events);
                        if !landed.blocked {
                            self.mark(index, target, TAG_RAKE, 5.0, 0.0, "blot", events);
                        }
                        self.spawn_ink_puddle(index, tpos, 2.6);
                        events.push(json!({"kind":"crownfall_blink","seat":seat,"champ":SLEETJAW,"slot":3,
                            "from_x":from.0,"from_z":from.1,"to_x":behind.0,"to_z":behind.1}));
                        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SLEETJAW,"slot":3,
                            "zone":"final_stroke","x":tpos.0,"z":tpos.1,"radius":3.2}));
                    }
                }
            }
        }
        if self.players[index].champ == SOOTBARREL && self.active_in_arena(index) {
            let p = &mut self.players[index];
            if p.kit.gordie_onetimer_left > 0.0 {
                p.kit.gordie_onetimer_left = (p.kit.gordie_onetimer_left - dt).max(0.0);
                if p.kit.gordie_onetimer_left <= 0.0 {
                    p.kit.gordie_onetimer = 0;
                }
            }
            if p.kit.gordie_powerplay > 0.0 {
                p.kit.gordie_powerplay = (p.kit.gordie_powerplay - dt).max(0.0);
            }
            if p.kit.gordie_shred_next > 0.0 {
                p.kit.gordie_shred_next = (p.kit.gordie_shred_next - dt).max(0.0);
            }
            if let Some((ally, left, icd)) = p.kit.gordie_pass_link {
                let next_left = left - dt;
                let next_icd = (icd - dt).max(0.0);
                if next_left <= 0.0 {
                    p.kit.gordie_pass_link = None;
                } else {
                    p.kit.gordie_pass_link = Some((ally, next_left, next_icd));
                }
            }
        }
        if quirky_near_hidden {
            let (seat, team, px, pz) = {
                let p = &self.players[index];
                (p.seat, p.team, p.runner.x, p.runner.z)
            };
            self.players[index].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                TAG_PASSIVE, 0.6, 0.22));
            for other in 0..self.players.len() {
                let e = &self.players[other];
                if e.team != team && e.in_play() && (e.runner.x - px).hypot(e.runner.z - pz) <= 5.5 {
                    self.players[other].effects.apply(Effect::new(EffectKind::Reveal, Some(seat),
                        TAG_PASSIVE, 0.6, 0.0));
                }
            }
            if self.players[index].kit.sense_cd <= 0.0 {
                self.players[index].kit.sense_cd = 4.0;
                events.push(json!({"kind":"crownfall_passive","passive":"electro_sense",
                    "seat":seat,"x":px,"z":pz}));
            }
        }
        self.check_barkskin_pulse(index, events);
    }
    /// What the client shows of a champion's kit.
    pub(super) fn kit_view(&self, index: usize) -> Value {
        let p = &self.players[index];
        let kit = &p.kit;
        let round2 = |v: f32| (v * 100.0).round() / 100.0;
        let mut view = json!({
            "casting":kit.casting.map(|cast| json!({"slot":cast.slot,"left":cast.left,
                "seconds":cast.total,"yaw":cast.yaw})),
            "travel":kit.travel.map(|travel| json!({"slot":travel.slot,"left":travel.left,
                "seconds":travel.total,"x":travel.to.0,"z":travel.to.1})),
            "empower":kit.empower,"quick":kit.quick,"charges":kit.charges,
            "frenzy":kit.frenzy,"roost":kit.roost,"roost_age":kit.roost_age,
            "pods":POD_CHARGES.saturating_sub(kit.pods_used),"pod_timer":kit.pod_timer,
            "claw":p.champ == 1 && (kit.claw_primed
                || kit.unseen >= UNSEEN_SECONDS && kit.claw_cd <= 0.0),
            "claw_cd":kit.claw_cd,"veiled":kit.veiled,
            "salvage_stacks":kit.salvage_stacks,"barkskin":kit.barkskin,
            "misted_until":(kit.misted_until - self.time).max(0.0),
            "bubble_empowers":kit.bubble_empowers,"veil_reset_cd":kit.veil_reset_cd,
            "spin_left":round2(kit.spin_left),
            "steam":round2(kit.steam),"spite":kit.spite,"rhythm":kit.rhythm,
            "echo_stacks":kit.echo_stacks,"claw_heat":kit.claw_heat,
            "inflate":kit.inflate,"heavy_shell":kit.heavy_shell,"scrap":kit.scrap_stacks,"scrap_held":kit.scrap_held,
            "moon_stacks":kit.moon_stacks,"quartz_rock":kit.quartz_rock,
            "in_water":kit.in_water,
        });
        if p.champ == 6 {
            view["snow_mass"] = json!(kit.snow_mass.round() as u32);
            view["sno_w_left"] = json!(round2(kit.sno_w_left));
            view["sno_rolling"] = json!(kit.snowball.is_some());
        }
        if p.champ == CINDERCLAW {
            view["ignis_heat"] = json!(kit.ignis_heat.round() as u32);
            view["overheat_left"] = json!(round2(kit.overheat_left));
            view["furnace_left"] = json!(round2(kit.furnace_left));
            view["furnace_age"] = json!(round2(kit.furnace_age));
        }
        if p.champ == RUMBLEHORN {
            let bones = self.zones.iter()
                .filter(|z| z.owner == index && z.kind == ZoneKind::BuriedBone)
                .count() as u8;
            view["buried_bones"] = json!(bones);
            view["dig_cd"] = json!(round2(kit.dig_cd));
            view["fetch_left"] = json!(round2(kit.fetch_left));
            if kit.fetch_left > 0.0 {
                let fpos = if let Some(v) = kit.fetch_target {
                    self.players.get(v).filter(|o| o.in_play())
                        .map(|o| (o.runner.x, o.runner.z))
                        .or(kit.fetch_pos)
                } else if kit.fetch_spar && self.time < DRAFT {
                    Some((self.spar[p.team as usize].x, self.spar[p.team as usize].z))
                } else {
                    kit.fetch_pos
                };
                if let Some((fx, fz)) = fpos {
                    view["fetch_x"] = json!(round2(fx));
                    view["fetch_z"] = json!(round2(fz));
                }
            }
            view["scent_active"] = json!(kit.scent_active);
        }
        if p.champ == VOLTRAM {
            let e_rank = p.ranks[2].max(1);
            let max_zips = ability_spec(VOLTRAM, 2).power_at(2, e_rank).round() as u8;
            view["volt_zips"] = json!(max_zips.saturating_sub(kit.volt_zip_used));
            view["volt_zip_max"] = json!(max_zips);
            view["volt_zip_timer"] = json!(round2(kit.volt_zip_timer));
            view["storm_targets"] = json!(self.jolthare_marked_targets(index));
        }
        if p.champ == IRONPAW {
            view["anvil"] = json!(kit.anvil_pos.map(|(x, z)| json!({"x": round2(x), "z": round2(z)})));
            view["anvil_held"] = json!(kit.anvil_pos.is_none());
        }
        if p.champ == VESPERWING {
            view["feral"] = json!(kit.feral);
            view["alt_cooldowns"] = json!([
                round2(kit.alt_cooldown[0]),
                round2(kit.alt_cooldown[1]),
                round2(kit.alt_cooldown[2]),
            ]);
        }
        if matches!(p.champ, GLASSVEIL | HONEYGRIT | ECHOJAY) {
            let summon_kind = match p.champ {
                GLASSVEIL => ZoneKind::MirrorClone,
                HONEYGRIT => ZoneKind::HiveTitan,
                _ => ZoneKind::BansheeClone,
            };
            let summon_left = self.zones.iter()
                .filter(|z| z.owner == index && z.kind == summon_kind)
                .map(|z| z.left).fold(0.0f32, f32::max);
            view["summon_left"] = json!(round2(summon_left));
            if p.champ == GLASSVEIL {
                let ghost_left = self.zones.iter()
                    .filter(|z| z.owner == index && z.kind == ZoneKind::VeilGhost)
                    .map(|z| z.left).fold(0.0f32, f32::max);
                view["ghost_left"] = json!(round2(ghost_left));
            }
        }
        if p.champ == KESTREL {
            let spheres = self.skillshots.iter()
                .filter(|s| s.owner == index && matches!(s.slot, 0 | 3) && s.bounces > 0)
                .count() as u8;
            view["pinball_spheres"] = json!(spheres);
            view["jackpot_hits"] = json!(kit.jackpot_hits);
            view["jackpot_left"] = json!(round2(kit.jackpot_left));
            view["flip_q_cd"] = json!(round2(kit.flip_q_cd));
        }
        if p.champ == RIMEBULL {
            view["frost_cd"] = json!(round2(kit.shrine_bell_cd));
        }
        if p.champ == GRITFANG {
            view["grit"] = json!(kit.fury_stacks);
        }
        if p.champ == SLEETJAW {
            view["ink_camo"] = json!(kit.ink_camo);
            view["ink_submerged"] = json!(round2(kit.ink_submerged));
            view["final_stroke_window"] = json!(round2(kit.final_stroke_window));
        }
        if p.champ == SOOTBARREL {
            view["onetimers"] = json!(kit.gordie_onetimer);
            view["powerplay"] = json!(round2(kit.gordie_powerplay));
            view["shred_next"] = json!(kit.gordie_shred_next > 0.0);
        }
        if let Some((victim, left)) = kit.drag_victim {
            if let Some(v) = self.players.get(victim) {
                view["drag_target"] = json!(v.seat);
                view["drag_left"] = json!(round2(left));
            }
        } else if let Some((_, left)) = kit.drag_spar {
            view["drag_left"] = json!(round2(left));
        }
        if let Some((victim, is_ally, left, _, _)) = kit.swallow_victim {
            if let Some(v) = self.players.get(victim) {
                view["swallow_target"] = json!(v.seat);
                view["swallow_ally"] = json!(is_ally);
                view["swallow_left"] = json!(round2(left));
            }
        }
        if let Some(holder) = kit.swallowed_by {
            view["swallowed_by"] = json!(holder);
        }
        view
    }
    /// Prismink Passive (`Chroma Palette`): coats an enemy in paint (`1=Cyan, 2=Magenta, 3=Gold`).
    /// Applying a different color onto an already-Painted foe pops Color-Mix Reaction (Magic burst + 1.1s Stun + +28% Movement Speed)!
    pub(super) fn apply_paint(&mut self, from: usize, to: usize, color: u8, events: &mut Vec<Value>) {
        if !self.players[to].in_play() || self.players[to].effects.untouchable() {
            return;
        }
        let seat = self.players[from].seat;
        let existing = self.players[to]
            .effects
            .find(EffectKind::Mark, Some(seat), TAG_PAINTED)
            .map(|e| e.strength.round() as u8);
        if let Some(prev) = existing {
            if prev != color {
                self.players[to].effects.remove_from(EffectKind::Mark, Some(seat), TAG_PAINTED);
                let stats = self.players[from].stats();
                let lvl = self.players[from].level;
                let bonus = 30.0 + 4.5 * f32::from(lvl.saturating_sub(1)) + 0.16 * stats.spell;
                self.passive_hit(from, to, bonus, DamageType::Magic, events);
                self.apply_control(
                    to,
                    Some(from),
                    TAG_PASSIVE,
                    Control { kind: EffectKind::Stun, seconds: PAINT_MIX_STUN, strength: 0.0 },
                    (0.0, 0.0),
                    events,
                );
                self.players[from].effects.apply(Effect::new(
                    EffectKind::Haste,
                    Some(seat),
                    TAG_PASSIVE,
                    2.0,
                    PAINT_MIX_HASTE,
                ));
                let (vx, vz) = (self.players[to].runner.x, self.players[to].runner.z);
                let vseat = self.players[to].seat;
                self.pop(from, to, "paint_mix", bonus, events);
                events.push(json!({
                    "kind": "crownfall_paint_mix",
                    "seat": seat,
                    "victim": vseat,
                    "x": vx,
                    "z": vz,
                    "color_a": prev,
                    "color_b": color,
                    "damage": bonus,
                }));
                events.push(json!({
                    "kind": "pet_arena_blast",
                    "seat": seat,
                    "champ": PRISMINK,
                    "slot": 0,
                    "zone": "paint_mix",
                    "x": vx,
                    "z": vz,
                    "radius": 2.4,
                }));
                return;
            }
        }
        self.mark(from, to, TAG_PAINTED, PAINT_SECONDS, f32::from(color), "painted", events);
    }
    /// Draft Practice spar-bot Color-Mix tracking for Prismink.
    pub(super) fn apply_paint_spar(&mut self, from: usize, color: u8, events: &mut Vec<Value>) {
        let prev = self.players[from].kit.spar_paint_color;
        let seat = self.players[from].seat;
        let team = self.players[from].team as usize;
        if prev != 0 && prev != color {
            self.players[from].kit.spar_paint_color = 0;
            let stats = self.players[from].stats();
            let lvl = self.players[from].level;
            let bonus = 35.0 + 8.0 * f32::from(lvl.saturating_sub(1)) + 0.30 * stats.spell;
            self.damage_spar_bot(team, bonus);
            self.apply_control_spar(
                from,
                Some(Control { kind: EffectKind::Stun, seconds: PAINT_MIX_STUN, strength: 0.0 }),
                (self.spar[team].x, self.spar[team].z),
                events,
            );
            self.players[from].effects.apply(Effect::new(
                EffectKind::Haste,
                Some(seat),
                TAG_PASSIVE,
                2.0,
                PAINT_MIX_HASTE,
            ));
            let (sx, sz) = (self.spar[team].x, self.spar[team].z);
            events.push(json!({
                "kind": "crownfall_paint_mix",
                "seat": seat,
                "victim": seat,
                "x": sx,
                "z": sz,
                "color_a": prev,
                "color_b": color,
                "damage": bonus,
            }));
        } else {
            self.players[from].kit.spar_paint_color = color;
        }
    }
    /// Voltram Passive (`Live Circuit`): stacks Storm Charge (`1..=3`) on an enemy.
    /// At 3 stacks, calls down a skybolt for Magic burst + 1.25s Stun + 25 restored Mana!
    pub(super) fn apply_storm_charge(&mut self, from: usize, to: usize, events: &mut Vec<Value>) {
        if !self.players[to].in_play() || self.players[to].effects.untouchable() {
            return;
        }
        let seat = self.players[from].seat;
        let cur = self.players[to]
            .effects
            .find(EffectKind::Mark, Some(seat), TAG_STORM_CHARGE)
            .map_or(0u8, |e| e.strength.round() as u8);
        let next = cur.saturating_add(1);
        if next >= 3 {
            self.players[to].effects.remove_from(EffectKind::Mark, Some(seat), TAG_STORM_CHARGE);
            self.players[to].effects.remove_from(EffectKind::Mark, Some(seat), TAG_VOLT_ZIP_LOCK);
            let stats = self.players[from].stats();
            let lvl = self.players[from].level;
            let bonus = 45.0 + 10.0 * f32::from(lvl.saturating_sub(1)) + 0.35 * stats.spell;
            self.passive_hit(from, to, bonus, DamageType::Magic, events);
            self.apply_control(
                to,
                Some(from),
                TAG_PASSIVE,
                Control { kind: EffectKind::Stun, seconds: STORM_CHARGE_STUN, strength: 0.0 },
                (0.0, 0.0),
                events,
            );
            let mana_cap = stats.mana;
            self.players[from].mana = (self.players[from].mana + STORM_CHARGE_MANA).min(mana_cap);
            let (fx, fz) = (self.players[from].runner.x, self.players[from].runner.z);
            let (vx, vz) = (self.players[to].runner.x, self.players[to].runner.z);
            self.pop(from, to, "storm_charge", bonus, events);
            events.push(json!({
                "kind": "crownfall_electric_arc",
                "seat": seat,
                "x0": fx,
                "z0": fz,
                "x1": vx,
                "z1": vz,
                "slot": 4,
            }));
            events.push(json!({
                "kind": "pet_arena_blast",
                "seat": seat,
                "champ": VOLTRAM,
                "slot": 1,
                "zone": "storm_stun",
                "x": vx,
                "z": vz,
                "radius": 2.2,
            }));
        } else {
            self.mark(from, to, TAG_STORM_CHARGE, STORM_CHARGE_SECONDS, f32::from(next), "storm_charge", events);
        }
    }
    /// Marks a lane minion or jungle camp creature with Jolthare's Storm Charge for `STORM_CHARGE_SECONDS`.
    pub(super) fn mark_pet_storm(&mut self, from: usize, pet_id: u32) {
        let marks = &mut self.players[from].kit.pet_storm_marks;
        if let Some(entry) = marks.iter_mut().find(|(id, _)| *id == pet_id) {
            entry.1 = STORM_CHARGE_SECONDS;
        } else {
            marks.push((pet_id, STORM_CHARGE_SECONDS));
        }
    }
    /// Number of enemies (champions, lane/camp creatures, or Draft spar bot) currently tagged
    /// with this Jolthare's Storm Charge within Short Circuit (W) range.
    pub(super) fn jolthare_marked_targets(&self, index: usize) -> usize {
        let p = &self.players[index];
        let seat = p.seat;
        let team = p.team;
        let from = (p.runner.x, p.runner.z);
        let range = ability_spec(VOLTRAM, 1).range;
        let champs = self.players.iter().enumerate()
            .filter(|(vi, vp)| *vi != index && vp.team != team && vp.in_play() && !vp.effects.untouchable()
                && (vp.runner.x - from.0).hypot(vp.runner.z - from.1) <= range
                && vp.effects.find(EffectKind::Mark, Some(seat), TAG_STORM_CHARGE).is_some())
            .count();
        let pets = if self.time < DRAFT {
            0
        } else {
            self.minions.iter()
                .filter(|m| m.team != team && m.hp > 0.0
                    && (m.x - from.0).hypot(m.z - from.1) <= range
                    && p.kit.pet_storm_marks.iter().any(|&(id, left)| id == m.id && left > 0.0))
                .count()
        };
        let spar = usize::from(
            self.time < DRAFT
                && p.kit.spar_storm_stacks > 0
                && (self.spar[team as usize].x - from.0).hypot(self.spar[team as usize].z - from.1) <= range,
        );
        champs + pets + spar
    }
    /// Number of enemies (champions, lane/camp creatures, or Draft spar bot) currently inside
    /// Tuskram's E (`Tusk Fling`) grab radius — checking his W landing point when mid-W combo.
    pub(super) fn tuskram_fling_targets(&self, index: usize) -> usize {
        let p = &self.players[index];
        let team = p.team;
        let from = (p.runner.x, p.runner.z);
        let spec = ability_spec(TUSKRAM, 1);
        let hit_radius = spec.blast + 0.20;
        let at = if let Some(travel) = p.kit.travel.filter(|t| t.slot == 2) {
            let rem_dist = (travel.to.0 - from.0).hypot(travel.to.1 - from.1);
            let timed = travel.left <= travel.total * 0.55 || rem_dist <= spec.blast;
            if timed { travel.to } else { from }
        } else {
            from
        };
        let champs = self.champions_near(team, true, at, hit_radius).len();
        let pets = if self.time < DRAFT {
            0
        } else {
            self.minions.iter()
                .filter(|m| m.team != team && m.hp > 0.0
                    && (m.x - at.0).hypot(m.z - at.1) <= spec.blast)
                .count()
        };
        let spar = usize::from(
            self.time < DRAFT
                && (self.spar[team as usize].x - at.0).hypot(self.spar[team as usize].z - at.1) < hit_radius,
        );
        champs + pets + spar
    }
    /// Voltbun: applies Volt Mark (`TAG_STORM_CHARGE`, 6s, strength 1) without Kennen's 3-stack stun!
    pub(super) fn mark_volt_target(&mut self, from: usize, to: usize, events: &mut Vec<Value>) {
        if !self.players[to].in_play() || self.players[to].effects.untouchable() {
            return;
        }
        self.mark(from, to, TAG_STORM_CHARGE, STORM_CHARGE_SECONDS, 1.0, "volt_mark", events);
    }
    /// Number of Volt-Marked enemies within W range (`9.5u`) PLUS active Arc Nodes within `11.5u`.
    /// W (`Chain Discharge`) is pressable whenever at least 1 marked target OR 1 Arc Node is in range!
    pub(super) fn voltbun_w_targets(&self, index: usize) -> usize {
        let marked = self.jolthare_marked_targets(index);
        let p = &self.players[index];
        let from = (p.runner.x, p.runner.z);
        let nodes = self.zones.iter()
            .filter(|z| z.owner == index && z.kind == ZoneKind::TeslaSpike
                && (z.x - from.0).hypot(z.z - from.1) <= TESLA_ARC_RANGE)
            .count();
        marked + nodes
    }
    fn arc_node_base_damage(&self, owner: usize) -> f32 {
        let p = &self.players[owner];
        let stats = p.stats();
        30.0 + 1.6 * f32::from(p.level.saturating_sub(1)) + 0.07 * stats.spell
    }
    /// Voltbun Passive (`Arc Relay`): spawns a 60s Arc Node (max 5) at `at` whenever Q hits or R lands!
    pub(super) fn spawn_arc_node(&mut self, owner: usize, at: (f32, f32), events: &mut Vec<Value>) {
        let owned: Vec<usize> = self.zones.iter().enumerate()
            .filter(|(_, z)| z.owner == owner && z.kind == ZoneKind::TeslaSpike)
            .map(|(i, _)| i)
            .collect();
        if owned.len() >= TESLA_SPIKE_LIMIT {
            self.zones.remove(owned[0]);
        }
        let pos = self.layout().clamp_bounds(at);
        let base_dmg = self.arc_node_base_damage(owner);
        let id = self.add_active_zone(owner, ZoneKind::TeslaSpike, pos, 1.6, TESLA_SPIKE_SECONDS, base_dmg);
        // Immediate welcome spark to any existing Arc Nodes within 11.5u!
        self.pulse_arc_node(owner, id, pos, 0.65, false, 0, events);
    }
    /// Bounces crackling electricity along the beam `(a -> b)` and damages any enemy touching it!
    fn zap_arc_beam(
        &mut self,
        owner: usize,
        a: (f32, f32),
        b: (f32, f32),
        damage: f32,
        mark_hit: bool,
        slot: u8,
        events: &mut Vec<Value>,
    ) {
        let seat = self.players[owner].seat;
        let team = self.players[owner].team;
        events.push(json!({
            "kind": "crownfall_electric_arc", "seat": seat,
            "x0": a.0, "z0": a.1, "x1": b.0, "z1": b.1, "slot": slot,
        }));
        let hit_champs: Vec<usize> = self.players.iter().enumerate()
            .filter(|(vi, vp)| *vi != owner && vp.team != team && vp.in_play() && !vp.effects.untouchable()
                && point_in_beam(a, b, (vp.runner.x, vp.runner.z), 1.40))
            .map(|(vi, _)| vi)
            .collect();
        for vi in hit_champs {
            let landed = self.ability_strike(owner, vi, slot.min(3), damage, None, (0.0, 0.0), events);
            if !landed.blocked && mark_hit {
                self.mark_volt_target(owner, vi, events);
            }
        }
        if self.time < DRAFT {
            let sp = &self.spar[team as usize];
            if point_in_beam(a, b, (sp.x, sp.z), 1.45) {
                self.damage_spar_bot(team as usize, damage);
                if mark_hit {
                    self.players[owner].kit.spar_storm_stacks = 1;
                }
            }
        } else {
            let pet_ids: Vec<u32> = self.minions.iter()
                .filter(|m| m.team != team && m.hp > 0.0 && point_in_beam(a, b, (m.x, m.z), 1.35))
                .map(|m| m.id)
                .collect();
            for pid in pet_ids {
                if let Some(mi) = self.minions.iter().position(|m| m.id == pid && m.hp > 0.0) {
                    if !self.damage_pet(mi, damage, Some(owner), events) && mark_hit {
                        self.mark_pet_storm(owner, pid);
                    }
                }
            }
        }
    }
    /// Pulses one Arc Node: bounces electricity to every other Arc Node within 11.5u AND zaps adjacent foes!
    pub(super) fn pulse_arc_node(
        &mut self,
        owner: usize,
        node_id: u32,
        origin: (f32, f32),
        dmg_scale: f32,
        mark_hit: bool,
        slot: u8,
        events: &mut Vec<Value>,
    ) {
        let seat = self.players[owner].seat;
        let team = self.players[owner].team;
        let dmg = self.arc_node_base_damage(owner) * dmg_scale;
        let links: Vec<(f32, f32)> = self.zones.iter()
            .filter(|z| z.owner == owner && z.kind == ZoneKind::TeslaSpike && z.id != node_id
                && (z.x - origin.0).hypot(z.z - origin.1) <= TESLA_ARC_RANGE)
            .map(|z| (z.x, z.z))
            .collect();
        let has_links = !links.is_empty();
        for other in links {
            self.zap_arc_beam(owner, origin, other, dmg, mark_hit, slot, events);
        }
        // Local zap around the node itself (wider if solo node).
        let local_r = if has_links { 2.6 } else { 3.2 };
        let nearby = self.champions_near(team, true, origin, local_r);
        for vi in nearby {
            let vpos = (self.players[vi].runner.x, self.players[vi].runner.z);
            let landed = self.ability_strike(owner, vi, slot.min(3), dmg * 0.85, None, (0.0, 0.0), events);
            events.push(json!({
                "kind": "crownfall_electric_arc", "seat": seat,
                "x0": origin.0, "z0": origin.1, "x1": vpos.0, "z1": vpos.1, "slot": slot,
            }));
            if !landed.blocked && mark_hit {
                self.mark_volt_target(owner, vi, events);
            }
        }
        if self.time < DRAFT {
            let sp = &self.spar[team as usize];
            if (sp.x - origin.0).hypot(sp.z - origin.1) <= local_r {
                let sp_pos = (sp.x, sp.z);
                self.damage_spar_bot(team as usize, dmg * 0.85);
                events.push(json!({
                    "kind": "crownfall_electric_arc", "seat": seat,
                    "x0": origin.0, "z0": origin.1, "x1": sp_pos.0, "z1": sp_pos.1, "slot": slot,
                }));
                if mark_hit {
                    self.players[owner].kit.spar_storm_stacks = 1;
                }
            }
        }
    }
    /// Overloads ALL friendly Arc Nodes within `range` of `center` (used by W Chain Discharge & R Gigavolt Skyfall)!
    pub(super) fn overload_arc_grid(
        &mut self,
        owner: usize,
        center: (f32, f32),
        range: f32,
        dmg_scale: f32,
        mark_hit: bool,
        slot: u8,
        events: &mut Vec<Value>,
    ) {
        let seat = self.players[owner].seat;
        let team = self.players[owner].team;
        let dmg = self.arc_node_base_damage(owner) * dmg_scale;
        let nodes: Vec<(u32, (f32, f32))> = self.zones.iter()
            .filter(|z| z.owner == owner && z.kind == ZoneKind::TeslaSpike
                && (z.x - center.0).hypot(z.z - center.1) <= range)
            .map(|z| (z.id, (z.x, z.z)))
            .collect();
        if nodes.is_empty() {
            return;
        }
        // Arc directly from caster/crater into every overloaded node!
        for &(_, npos) in &nodes {
            if (npos.0 - center.0).hypot(npos.1 - center.1) > 0.35 {
                self.zap_arc_beam(owner, center, npos, dmg * 0.70, mark_hit, slot, events);
            }
        }
        // Bounce lightning between every linked pair of Arc Nodes simultaneously!
        for i in 0..nodes.len() {
            for j in (i + 1)..nodes.len() {
                let a = nodes[i].1;
                let b = nodes[j].1;
                if (a.0 - b.0).hypot(a.1 - b.1) <= TESLA_ARC_RANGE {
                    self.zap_arc_beam(owner, a, b, dmg * 0.55, mark_hit, slot, events);
                }
            }
            let origin = nodes[i].1;
            for vi in self.champions_near(team, true, origin, 2.8) {
                let vpos = (self.players[vi].runner.x, self.players[vi].runner.z);
                let landed = self.ability_strike(owner, vi, slot.min(3), dmg * 0.50, None, (0.0, 0.0), events);
                events.push(json!({
                    "kind": "crownfall_electric_arc", "seat": seat,
                    "x0": origin.0, "z0": origin.1, "x1": vpos.0, "z1": vpos.1, "slot": slot,
                }));
                if !landed.blocked && mark_hit {
                    self.mark_volt_target(owner, vi, events);
                }
            }
        }
    }
    /// Voltbun R (`Gigavolt Skyfall`): slams a massive sky-to-ground lightning bolt at `origin`,
    /// stunning & dropping a fresh Arc Node on Bolt #1, and overloading the entire Arc Node grid on all 3 bolts!
    pub(super) fn strike_gigavolt_skyfall(
        &mut self,
        owner: usize,
        origin: (f32, f32),
        radius: f32,
        damage: f32,
        stun_first: bool,
        events: &mut Vec<Value>,
    ) {
        let seat = self.players[owner].seat;
        let team = self.players[owner].team;
        let ctrl = stun_first.then(|| Control { kind: EffectKind::Stun, seconds: 1.25, strength: 0.0 });
        let struck = self.hit_circle(owner, 3, origin, radius, damage, ctrl, events);
        for &v in &struck {
            let vpos = (self.players[v].runner.x, self.players[v].runner.z);
            self.mark_volt_target(owner, v, events);
            events.push(json!({
                "kind": "crownfall_electric_arc", "seat": seat,
                "x0": origin.0, "z0": origin.1, "x1": vpos.0, "z1": vpos.1, "slot": 3,
            }));
        }
        if struck.len() >= 2 {
            let arc_bonus = damage * 0.25;
            for i in 0..struck.len() {
                let a = struck[i];
                let b = struck[(i + 1) % struck.len()];
                let apos = (self.players[a].runner.x, self.players[a].runner.z);
                let bpos = (self.players[b].runner.x, self.players[b].runner.z);
                let _ = self.ability_strike(owner, b, 3, arc_bonus, None, (0.0, 0.0), events);
                events.push(json!({
                    "kind": "crownfall_electric_arc", "seat": seat,
                    "x0": apos.0, "z0": apos.1, "x1": bpos.0, "z1": bpos.1, "slot": 3,
                }));
            }
        }
        if self.time < DRAFT {
            let sp = &self.spar[team as usize];
            if (sp.x - origin.0).hypot(sp.z - origin.1) < radius + 0.55 {
                let sp_pos = (sp.x, sp.z);
                self.damage_spar_bot(team as usize, damage);
                self.players[owner].kit.spar_storm_stacks = 1;
                if ctrl.is_some() {
                    self.apply_control_spar(owner, ctrl, origin, events);
                }
                events.push(json!({
                    "kind": "crownfall_electric_arc", "seat": seat,
                    "x0": origin.0, "z0": origin.1, "x1": sp_pos.0, "z1": sp_pos.1, "slot": 3,
                }));
            }
        }
        // Bolt #1 leaves a fresh Arc Node in the crater; ALL 3 bolts overload every Arc Node within 14u!
        if stun_first {
            self.spawn_arc_node(owner, origin, events);
        }
        self.overload_arc_grid(owner, origin, 14.0, if stun_first { 0.85 } else { 0.40 }, true, 3, events);
        events.push(json!({
            "kind": "pet_arena_blast", "seat": seat, "champ": VOLTRAM,
            "slot": 3, "zone": "gigavolt_strike", "x": origin.0, "z": origin.1, "radius": radius,
        }));
    }
    /// Fires one AoE static pulse from Voltram's moving Ball Lightning storm,
    /// sending electric waves from `origin` to every enemy inside `radius` and applying Storm Charge.
    pub(super) fn pulse_ball_lightning(
        &mut self,
        owner: usize,
        origin: (f32, f32),
        radius: f32,
        damage: f32,
        events: &mut Vec<Value>,
    ) {
        let seat = self.players[owner].seat;
        let team = self.players[owner].team;
        let struck = self.hit_circle(owner, 3, origin, radius, damage, None, events);
        for victim in struck {
            let (vx, vz) = (self.players[victim].runner.x, self.players[victim].runner.z);
            events.push(json!({
                "kind": "crownfall_electric_arc",
                "seat": seat,
                "x0": origin.0,
                "z0": origin.1,
                "x1": vx,
                "z1": vz,
                "slot": 3,
            }));
            self.apply_storm_charge(owner, victim, events);
        }
        if self.time >= DRAFT {
            let pet_ids: Vec<u32> = self.minions.iter()
                .filter(|m| m.team != team && m.hp > 0.0
                    && (m.x - origin.0).hypot(m.z - origin.1) <= radius + 0.5)
                .map(|m| m.id)
                .collect();
            for pid in pet_ids {
                self.mark_pet_storm(owner, pid);
            }
        }
        if self.time < DRAFT {
            let sp = &self.spar[team as usize];
            if (sp.x - origin.0).hypot(sp.z - origin.1) < radius + 0.55 {
                let (sx, sz) = (sp.x, sp.z);
                events.push(json!({
                    "kind": "crownfall_electric_arc",
                    "seat": seat,
                    "x0": origin.0,
                    "z0": origin.1,
                    "x1": sx,
                    "z1": sz,
                    "slot": 3,
                }));
                self.apply_storm_charge_spar(owner, events);
            }
        }
        events.push(json!({
            "kind": "pet_arena_blast",
            "seat": seat,
            "champ": VOLTRAM,
            "slot": 3,
            "zone": "ball_lightning",
            "x": origin.0,
            "z": origin.1,
            "radius": radius,
        }));
    }
    /// Draft Practice spar-bot Storm Charge stacking for Voltram.
    pub(super) fn apply_storm_charge_spar(&mut self, from: usize, events: &mut Vec<Value>) {
        let next = self.players[from].kit.spar_storm_stacks.saturating_add(1);
        let seat = self.players[from].seat;
        let team = self.players[from].team as usize;
        if next >= 3 {
            self.players[from].kit.spar_storm_stacks = 0;
            self.players[from].kit.spar_volt_zip_lock = 0.0;
            let stats = self.players[from].stats();
            let lvl = self.players[from].level;
            let bonus = 45.0 + 10.0 * f32::from(lvl.saturating_sub(1)) + 0.35 * stats.spell;
            self.damage_spar_bot(team, bonus);
            let (sx, sz) = (self.spar[team].x, self.spar[team].z);
            self.apply_control_spar(
                from,
                Some(Control { kind: EffectKind::Stun, seconds: STORM_CHARGE_STUN, strength: 0.0 }),
                (sx, sz),
                events,
            );
            let mana_cap = stats.mana;
            self.players[from].mana = (self.players[from].mana + STORM_CHARGE_MANA).min(mana_cap);
            events.push(json!({
                "kind": "crownfall_electric_arc",
                "seat": seat,
                "x0": self.players[from].runner.x,
                "z0": self.players[from].runner.z,
                "x1": sx,
                "z1": sz,
                "slot": 4,
            }));
        } else {
            self.players[from].kit.spar_storm_stacks = next;
        }
    }
    /// Voltram Q: plants a live Tesla Spike at `at` (capping at 3 per Voltram) and fires an instant spark to nearby Spikes or Charged foes!
    pub(super) fn plant_tesla_spike(&mut self, owner: usize, at: (f32, f32), q_dmg: f32, events: &mut Vec<Value>) {
        let seat = self.players[owner].seat;
        let team = self.players[owner].team;
        let existing: Vec<usize> = self.zones.iter().enumerate()
            .filter(|(_, z)| z.owner == owner && z.kind == ZoneKind::TeslaSpike)
            .map(|(i, _)| i)
            .collect();
        if existing.len() >= TESLA_SPIKE_LIMIT {
            if let Some(&oldest) = existing.first() {
                self.zones.remove(oldest);
            }
        }
        // Check for a nearby existing Tesla Spike or Storm-Charged enemy to immediately arc to!
        let near_spike = self.zones.iter()
            .filter(|z| z.owner == owner && z.kind == ZoneKind::TeslaSpike
                && (z.x - at.0).hypot(z.z - at.1) <= TESLA_ARC_RANGE
                && (z.x - at.0).hypot(z.z - at.1) > 0.3)
            .min_by(|a, b| (a.x - at.0).hypot(a.z - at.1).total_cmp(&(b.x - at.0).hypot(b.z - at.1)))
            .map(|z| (z.x, z.z));
        self.add_zone(owner, ZoneKind::TeslaSpike, at, 1.35, 0.0, TESLA_SPIKE_SECONDS, q_dmg);
        if let Some((sx, sz)) = near_spike {
            events.push(json!({
                "kind": "crownfall_electric_arc",
                "seat": seat,
                "x0": at.0,
                "z0": at.1,
                "x1": sx,
                "z1": sz,
                "slot": 0,
            }));
            // Damage enemies along the arc between the two Tesla Spikes!
            let arc_dmg = q_dmg * 0.45;
            let targets: Vec<usize> = self.players.iter().enumerate()
                .filter(|(i, p)| *i != owner && p.team != team && p.in_play()
                    && !p.effects.untouchable()
                    && point_in_beam(at, (sx, sz), (p.runner.x, p.runner.z), 1.45))
                .map(|(i, _)| i)
                .collect();
            for v in targets {
                self.ability_strike(owner, v, 0, arc_dmg, None, (0.0, 0.0), events);
            }
        } else if let Some((v, vx, vz)) = self.players.iter().enumerate()
            .filter(|(i, p)| *i != owner && p.team != team && p.in_play()
                && !p.effects.untouchable()
                && (p.runner.x - at.0).hypot(p.runner.z - at.1) <= TESLA_ARC_RANGE
                && (p.runner.x - at.0).hypot(p.runner.z - at.1) > 0.65)
            .min_by(|a, b| (a.1.runner.x - at.0).hypot(a.1.runner.z - at.1)
                .total_cmp(&(b.1.runner.x - at.0).hypot(b.1.runner.z - at.1)))
            .map(|(i, p)| (i, p.runner.x, p.runner.z))
        {
            events.push(json!({
                "kind": "crownfall_electric_arc",
                "seat": seat,
                "x0": at.0,
                "z0": at.1,
                "x1": vx,
                "z1": vz,
                "slot": 0,
            }));
            self.ability_strike(owner, v, 0, q_dmg * 0.45, None, (0.0, 0.0), events);
        }
    }
}
