//! Lasting effects on a champion: control, shields, haste, damage and
//! healing over time, marks. One row per effect, one stacking rule per kind.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectKind {
    Stun,
    Knock,
    Root,
    Silence,
    Slow,
    Shield,
    Untouchable,
    Haste,
    Burn,
    Mend,
    Wound,
    Mark,
    Reveal,
    Braced,
    /// Untouchable and unable to act: the Amber Shell.
    Stasis,
    /// The burst of speed on leaving the fountain; it fades as it runs.
    HomeRun,
    /// Attack Speed raised by a share: the Rally Horn.
    Rallied,
    /// Attack Speed cut by a share: the Stonehide Plate.
    Blunted,
    /// Emberhorn's buff: the holder's hits burn.
    Kindle,
    /// Tidecaller's buff: Haste and faster mana.
    Flow,
    /// Armor and Resist raised by an amount; only the largest counts.
    Fortify,
    /// Armor and Resist reduced by an amount; only the largest counts.
    Shred,
    /// Move Speed raised by a share that fades as it runs.
    Gust,
    /// Forced to walk toward and basic-attack the taunter; cannot cast.
    Taunt,
}
impl EffectKind {
    pub const ALL: [EffectKind; 24] = [
        EffectKind::Stun, EffectKind::Knock, EffectKind::Root, EffectKind::Silence,
        EffectKind::Slow, EffectKind::Shield, EffectKind::Untouchable, EffectKind::Haste,
        EffectKind::Burn, EffectKind::Mend, EffectKind::Wound, EffectKind::Mark,
        EffectKind::Reveal, EffectKind::Braced, EffectKind::Stasis, EffectKind::HomeRun,
        EffectKind::Rallied, EffectKind::Blunted, EffectKind::Kindle, EffectKind::Flow,
        EffectKind::Fortify, EffectKind::Shred, EffectKind::Gust, EffectKind::Taunt,
    ];
    pub fn code(self) -> &'static str {
        match self {
            EffectKind::Stun => "stun",
            EffectKind::Knock => "knock",
            EffectKind::Root => "root",
            EffectKind::Silence => "silence",
            EffectKind::Slow => "slow",
            EffectKind::Shield => "shield",
            EffectKind::Untouchable => "untouchable",
            EffectKind::Haste => "haste",
            EffectKind::Burn => "burn",
            EffectKind::Mend => "mend",
            EffectKind::Wound => "wound",
            EffectKind::Mark => "mark",
            EffectKind::Reveal => "reveal",
            EffectKind::Braced => "braced",
            EffectKind::Stasis => "stasis",
            EffectKind::HomeRun => "home_run",
            EffectKind::Rallied => "rallied",
            EffectKind::Blunted => "blunted",
            EffectKind::Kindle => "kindle",
            EffectKind::Flow => "flow",
            EffectKind::Fortify => "fortify",
            EffectKind::Shred => "shred",
            EffectKind::Gust => "gust",
            EffectKind::Taunt => "taunt",
        }
    }
    /// The word a player sees on the status pill.
    pub fn label(self) -> &'static str {
        match self {
            EffectKind::Stun => "Stunned",
            EffectKind::Knock => "Knocked",
            EffectKind::Root => "Rooted",
            EffectKind::Silence => "Silenced",
            EffectKind::Slow => "Slowed",
            EffectKind::Shield => "Shield",
            EffectKind::Untouchable => "Untouchable",
            EffectKind::Haste => "Haste",
            EffectKind::Burn => "Burning",
            EffectKind::Mend => "Mending",
            EffectKind::Wound => "Wounded",
            EffectKind::Mark => "Marked",
            EffectKind::Reveal => "Revealed",
            EffectKind::Braced => "Braced",
            EffectKind::Stasis => "Untouchable",
            EffectKind::HomeRun => "Home Run",
            EffectKind::Rallied => "Rallied",
            EffectKind::Blunted => "Blunted",
            EffectKind::Kindle => "Kindle",
            EffectKind::Flow => "Flow",
            EffectKind::Fortify => "Fortified",
            EffectKind::Shred => "Shredded",
            EffectKind::Gust => "Haste",
            EffectKind::Taunt => "Taunted",
        }
    }
    pub fn hard_control(self) -> bool {
        matches!(self, EffectKind::Stun | EffectKind::Knock | EffectKind::Taunt)
    }
    pub fn control(self) -> bool {
        matches!(self, EffectKind::Stun | EffectKind::Knock | EffectKind::Root
            | EffectKind::Silence | EffectKind::Slow | EffectKind::Taunt)
    }
    /// Kinds of which a champion holds one row at a time, the one with more
    /// time left. The others keep a row per source.
    fn single(self) -> bool {
        matches!(self, EffectKind::Stun | EffectKind::Knock | EffectKind::Root
            | EffectKind::Silence | EffectKind::Untouchable | EffectKind::Wound
            | EffectKind::Reveal | EffectKind::Braced | EffectKind::Stasis
            | EffectKind::HomeRun | EffectKind::Kindle | EffectKind::Flow
            | EffectKind::Gust | EffectKind::Taunt)
    }
}

pub const BRACED_SECONDS: f32 = 1.5;
pub const BRACED_SHARE: f32 = 0.5;
/// A wounded champion receives this share of healing and regeneration.
pub const WOUND_SHARE: f32 = 0.6;
pub const HOME_RUN_SECONDS: f32 = 5.0;
pub const HOME_RUN_SPEED: f32 = 0.5;
/// Seconds between the ticks of a Burn or a Mend.
pub const PULSE: f32 = 0.5;
/// Tags above the four ability slots and the basic attack (4).
pub const TAG_ITEM: u8 = 16;
pub const TAG_MAP: u8 = 17;
pub const TAG_FLASK: u8 = 18;
pub const TAG_KINDLE: u8 = 19;
pub const TAG_GLIDE: u8 = 20;
/// Marks, told apart by tag: the Rune Mark keeps the slot that applies it.
pub const TAG_RUNE: u8 = 1;
pub const TAG_SUNMARK: u8 = 21;
pub const TAG_KINDLING: u8 = 22;
pub const TAG_SOAK: u8 = 23;
pub const TAG_CHILL: u8 = 24;
pub const TAG_PASSIVE: u8 = 25;
pub const TAG_QUILL: u8 = 26;
pub const TAG_THORN: u8 = 27;
pub const TAG_HOOKED: u8 = 28;
pub const TAG_RAKE: u8 = 29;
pub const TAG_SHOVED: u8 = 30;
pub const TAG_TETHER: u8 = 31;
pub const TAG_CHORUS: u8 = 32;
pub const TAG_RATTLED: u8 = 33;
pub const TAG_LUMINOUS: u8 = 34;
pub const TAG_SOGGY: u8 = 35;
pub const TAG_HUNTED: u8 = 36;
pub const TAG_STARLIT: u8 = 37;
pub const TAG_VEIL: u8 = 38;
pub const TAG_FRACTURED: u8 = 39;
pub const TAG_MISTED: u8 = 40;
pub const TAG_TARGET_LOCK: u8 = 41;
pub const TAG_FORGED: u8 = 42;
pub const TAG_RIMEBOUND: u8 = 43;
pub const TAG_BLEED: u8 = 44;
pub const TAG_PREY: u8 = 45;
pub const TAG_MUTED: u8 = 46;
pub const TAG_FREEZE_STASIS: u8 = 47;
pub const TAG_STORM_WEAK: u8 = 48;
pub const TAG_SCORCH: u8 = 49;
pub const TAG_SPELL: u8 = 50;
pub const TAG_STEAM: u8 = 51;
pub const TAG_STOMP: u8 = 52;
pub const TAG_STICKY: u8 = 53;
pub const TAG_ECHO: u8 = 54;
pub const TAG_ACID: u8 = 55;
pub const TAG_GLUE: u8 = 56;
pub const TAG_HOURGLASS: u8 = 57;
pub const TAG_SIGHT: u8 = 58;
pub const TAG_VENOM: u8 = 59;
pub const TAG_FLUFF: u8 = 60;
pub const TAG_PAINTED: u8 = 61;
pub const TAG_STORM_CHARGE: u8 = 62;
pub const TAG_VOLT_ZIP_LOCK: u8 = 63;
/// Glide is renewed every tick on the stream and ends this soon after leaving it.
pub const GLIDE_LINGER: f32 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Effect {
    pub kind: EffectKind,
    /// Seat of the champion who applied it; none for towers, items and the map.
    pub source: Option<u8>,
    /// Which ability of the source applied it (0 to 3, 4 for a basic
    /// attack) or one of the `TAG_` values. With `source` it tells two
    /// burns apart and names a mark's owner.
    pub tag: u8,
    pub left: f32,
    /// A share for Slow and Haste, an amount for Shield, an amount a second
    /// for Burn and Mend.
    pub strength: f32,
    /// Units a second a Knock moves its victim.
    pub push: (f32, f32),
    /// How long it was given for.
    pub total: f32,
    pulse: f32,
}
impl Effect {
    pub fn new(kind: EffectKind, source: Option<u8>, tag: u8, seconds: f32, strength: f32) -> Self {
        Self { kind, source, tag, left: seconds, strength, push: (0.0, 0.0), total: seconds,
            pulse: PULSE }
    }
    pub fn timed(kind: EffectKind, seconds: f32) -> Self {
        Self::new(kind, None, TAG_MAP, seconds, 0.0)
    }
}

/// What a tick of the effect list asks the rules to carry out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pulse {
    Burn { source: Option<u8>, tag: u8, amount: f32 },
    Mend { source: Option<u8>, tag: u8, amount: f32 },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Effects {
    rows: Vec<Effect>,
}
impl Effects {
    pub fn rows(&self) -> &[Effect] {
        &self.rows
    }
    pub fn clear(&mut self) {
        self.rows.clear();
    }
    pub fn remap_source(&mut self, from: u8, to: u8) {
        for row in &mut self.rows {
            if row.source == Some(from) {
                row.source = Some(to);
            }
        }
    }
    /// Seconds left of the longest effect of a kind.
    pub fn left(&self, kind: EffectKind) -> f32 {
        self.rows.iter().filter(|row| row.kind == kind).map(|row| row.left).fold(0.0, f32::max)
    }
    pub fn has(&self, kind: EffectKind) -> bool {
        self.rows.iter().any(|row| row.kind == kind)
    }
    /// The largest strength among effects of a kind: only the strongest
    /// slow and the strongest haste count.
    pub fn strongest(&self, kind: EffectKind) -> f32 {
        self.rows.iter().filter(|row| row.kind == kind).map(|row| row.strength).fold(0.0, f32::max)
    }
    pub fn total(&self, kind: EffectKind) -> f32 {
        self.rows.iter().filter(|row| row.kind == kind).map(|row| row.strength).sum()
    }
    /// A mark of one kind, whoever left it.
    pub fn mark(&self, tag: u8) -> Option<&Effect> {
        self.rows.iter().find(|row| row.kind == EffectKind::Mark && row.tag == tag)
    }
    pub fn find(&self, kind: EffectKind, source: Option<u8>, tag: u8) -> Option<&Effect> {
        self.rows.iter().find(|row| row.kind == kind && row.source == source && row.tag == tag)
    }
    pub fn remove(&mut self, kind: EffectKind) {
        self.rows.retain(|row| row.kind != kind);
    }
    pub fn remove_from(&mut self, kind: EffectKind, source: Option<u8>, tag: u8) -> bool {
        let before = self.rows.len();
        self.rows.retain(|row| !(row.kind == kind && row.source == source && row.tag == tag));
        self.rows.len() != before
    }
    pub fn extend(&mut self, kind: EffectKind, source: Option<u8>, tag: u8, seconds: f32) -> bool {
        let mut extended = false;
        for row in &mut self.rows {
            if row.kind == kind && row.source == source && row.tag == tag {
                row.left += seconds;
                row.total += seconds;
                extended = true;
            }
        }
        extended
    }
    /// Consumes the basic-attack proc charge (`strength >= 1.0`) on a mark
    /// without removing the mark itself.
    pub fn clear_mark_proc(&mut self, source: Option<u8>, tag: u8) -> bool {
        if let Some(row) = self.rows.iter_mut().find(|row| row.kind == EffectKind::Mark
            && row.source == source && row.tag == tag && row.strength >= 1.0) {
            row.strength = 0.0;
            return true;
        }
        false
    }
    pub fn cannot_move(&self) -> bool {
        self.rows.iter().any(|row| matches!(row.kind, EffectKind::Stun | EffectKind::Knock
            | EffectKind::Root | EffectKind::Stasis))
    }
    pub fn cannot_attack(&self) -> bool {
        self.rows.iter().any(|row| matches!(row.kind, EffectKind::Stun | EffectKind::Knock
            | EffectKind::Stasis))
    }
    pub fn cannot_cast(&self) -> bool {
        self.rows.iter().any(|row| matches!(row.kind, EffectKind::Stun | EffectKind::Knock
            | EffectKind::Silence | EffectKind::Stasis | EffectKind::Taunt))
    }
    /// Seat of the champion currently taunting this fighter, if any.
    pub fn taunter(&self) -> Option<u8> {
        self.rows.iter().find(|row| row.kind == EffectKind::Taunt).and_then(|row| row.source)
    }
    /// Stunned, knocked or in stasis: nothing the champion is told to do
    /// starts until it ends.
    pub fn held(&self) -> f32 {
        self.left(EffectKind::Stun).max(self.left(EffectKind::Knock))
            .max(self.left(EffectKind::Stasis))
    }
    pub fn untouchable(&self) -> bool {
        self.has(EffectKind::Untouchable) || self.has(EffectKind::Stasis)
    }
    pub fn haste(&self) -> f32 {
        let home_run = self.left(EffectKind::HomeRun) / HOME_RUN_SECONDS * HOME_RUN_SPEED;
        let gust = self.rows.iter().filter(|row| row.kind == EffectKind::Gust)
            .map(|row| row.strength * row.left / row.total.max(0.01)).fold(0.0, f32::max);
        self.strongest(EffectKind::Haste).max(home_run).max(gust)
    }
    pub fn slow(&self) -> f32 {
        self.strongest(EffectKind::Slow)
    }
    pub fn shield(&self) -> f32 {
        self.total(EffectKind::Shield)
    }
    /// The share Attack Speed is changed by: the strongest rally less the
    /// strongest blunting.
    pub fn attack_speed(&self) -> f32 {
        self.strongest(EffectKind::Rallied) - self.strongest(EffectKind::Blunted)
    }
    /// Adds an effect under its kind's stacking rule and returns the row as
    /// kept. A hard control landing on a Braced champion lasts half as long.
    pub fn apply(&mut self, mut effect: Effect) -> Effect {
        if effect.kind.hard_control() && self.has(EffectKind::Braced) {
            effect.left *= BRACED_SHARE;
        }
        if effect.kind.single() {
            if let Some(row) = self.rows.iter_mut().find(|row| row.kind == effect.kind) {
                if matches!(effect.kind, EffectKind::Kindle | EffectKind::Flow) {
                    if effect.left > row.left || effect.strength > row.strength {
                        let keep_left = row.left.max(effect.left);
                        let keep_total = row.total.max(effect.total);
                        let keep_strength = row.strength.max(effect.strength);
                        *row = effect;
                        row.left = keep_left;
                        row.total = keep_total;
                        row.strength = keep_strength;
                    }
                } else if effect.left > row.left {
                    *row = effect;
                }
                return *row;
            }
        } else if effect.kind != EffectKind::Shield {
            if let Some(row) = self.rows.iter_mut().find(|row| row.kind == effect.kind
                && row.source == effect.source && row.tag == effect.tag) {
                let pulse = row.pulse;
                *row = effect;
                row.pulse = pulse;
                return *row;
            }
        }
        self.rows.push(effect);
        effect
    }
    /// A Knock stopped by a wall: what was left of it is served as a Stun.
    pub fn knock_into_wall(&mut self) {
        let left = self.left(EffectKind::Knock);
        let source = self.rows.iter().find(|row| row.kind == EffectKind::Knock)
            .map(|row| (row.source, row.tag));
        self.remove(EffectKind::Knock);
        let Some((source, tag)) = source else { return };
        match self.rows.iter_mut().find(|row| row.kind == EffectKind::Stun) {
            Some(row) => row.left = row.left.max(left),
            None => self.rows.push(Effect::new(EffectKind::Stun, source, tag, left, 0.0)),
        }
    }
    /// Adjusts the push velocity of an active Knock row (e.g. so Hookbill's W
    /// pulls all the way to his feet even when Braced shortens Knock duration).
    pub fn set_knock_push(&mut self, tag: u8, push: (f32, f32)) {
        for row in &mut self.rows {
            if row.kind == EffectKind::Knock && row.tag == tag && row.left > 0.01 {
                row.push = push;
            }
        }
    }
    /// Pairs a Stun onto the same ability hit as a Knock (e.g. Krakbeard W on a slowed foe) so
    /// one ability does not double-increment Braced against its own stun.
    pub fn attach_stun(&mut self, source: Option<u8>, tag: u8, seconds: f32) {
        if seconds <= 0.0 {
            return;
        }
        match self.rows.iter_mut().find(|row| row.kind == EffectKind::Stun) {
            Some(row) => {
                if seconds > row.left {
                    row.left = seconds;
                    row.total = row.total.max(seconds);
                    row.source = source;
                    row.tag = tag;
                }
            }
            None => self.rows.push(Effect::new(EffectKind::Stun, source, tag, seconds, 0.0)),
        }
    }
    /// Pairs a Taunt onto the same ability hit as a Knock (e.g. Krakbeard W on an unslowed foe) so
    /// the victim is taunted immediately after the pull without double-triggering Braced.
    pub fn attach_taunt(&mut self, source: Option<u8>, tag: u8, seconds: f32) {
        if seconds <= 0.0 {
            return;
        }
        match self.rows.iter_mut().find(|row| row.kind == EffectKind::Taunt) {
            Some(row) => {
                if seconds > row.left {
                    row.left = seconds;
                    row.total = row.total.max(seconds);
                    row.source = source;
                    row.tag = tag;
                }
            }
            None => self.rows.push(Effect::new(EffectKind::Taunt, source, tag, seconds, 0.0)),
        }
    }
    /// Continues an active Taunt for an additional duration (e.g. Krakbeard W -> Q continuing
    /// the taunt by +1.25 s instead of pulling a second time).
    pub fn extend_taunt(&mut self, source: Option<u8>, tag: u8, extra_seconds: f32) -> f32 {
        if extra_seconds <= 0.0 {
            return self.left(EffectKind::Taunt);
        }
        match self.rows.iter_mut().find(|row| row.kind == EffectKind::Taunt) {
            Some(row) => {
                row.left += extra_seconds;
                row.total = row.total.max(row.left);
                row.source = source;
                row.tag = tag;
                row.left
            }
            None => {
                self.rows.push(Effect::new(EffectKind::Taunt, source, tag, extra_seconds, 0.0));
                extra_seconds
            }
        }
    }
    /// Takes `amount` out of the shields, soonest to expire first, and
    /// returns what they absorbed.
    pub fn absorb(&mut self, amount: f32) -> f32 {
        let mut left = amount.max(0.0);
        let mut shields = self.rows.iter_mut().filter(|row| row.kind == EffectKind::Shield)
            .collect::<Vec<_>>();
        shields.sort_by(|a, b| a.left.total_cmp(&b.left));
        for shield in shields {
            let taken = shield.strength.min(left);
            shield.strength -= taken;
            left -= taken;
            if left <= 0.0 { break; }
        }
        self.rows.retain(|row| row.kind != EffectKind::Shield || row.strength > 0.0);
        amount.max(0.0) - left
    }
    /// Runs every effect down by `dt`. A Stun or Knock that ends leaves the
    /// champion Braced. Burns and Mends report what is due.
    pub fn tick(&mut self, dt: f32) -> Vec<Pulse> {
        let mut pulses = Vec::new();
        let mut braced = false;
        for row in &mut self.rows {
            if matches!(row.kind, EffectKind::Burn | EffectKind::Mend) {
                row.pulse -= dt;
                if row.pulse <= 0.0 || row.left <= dt {
                    let seconds = PULSE - row.pulse.max(0.0);
                    let amount = row.strength * seconds;
                    row.pulse = PULSE;
                    if amount > 0.0 {
                        pulses.push(if row.kind == EffectKind::Burn {
                            Pulse::Burn { source: row.source, tag: row.tag, amount }
                        } else {
                            Pulse::Mend { source: row.source, tag: row.tag, amount }
                        });
                    }
                }
            }
            row.left -= dt;
            if row.left <= 0.0 && row.kind.hard_control() { braced = true; }
        }
        self.rows.retain(|row| row.left > 0.0);
        if braced {
            self.rows.retain(|row| row.kind != EffectKind::Braced);
            self.rows.push(Effect::timed(EffectKind::Braced, BRACED_SECONDS));
        }
        pulses
    }
}
