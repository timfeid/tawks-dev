//! What an ability leaves on the map or on its caster after the cast:
//! circles that land late, zones that stay, traps, and a champion in the
//! middle of a leap.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ZoneKind {
    Cinderfall,
    Freeze,
    WildBloom,
    NetCast,
    /// The hiding patch Wild Bloom leaves: a snow pile for as long as it lasts.
    Thicket,
    Whiteout,
    ArcStorm,
    Sanctuary,
    HearthRing,
    LeyConduit,
    BreezeRibbon,
    Whirlpool,
    HighTide,
    Sunbell,
    Stampede,
    Moonbeam,
    SolsticeBloom,
    MagmaPool,
    Caldera,
    ClockTurret,
    Barrage,
    GravityOrb,
    OrbitingStars,
    Supernova,
    Tailwind,
    AcidPool,
    SmokeCloud,
    CatalystSpark,
    GrandElixir,
    AuroraVeil,
    NorthernLights,
    CrucibleSlam,
    GlacierFortress,
    WinterStorm,
    BoilerTrail,
    CavitationBubble,
    WildHive,
    SoundMirror,
    WebCanopy,
    AcidGlob,
    AmberDeluge,
    EclipseNova,
    MidnightToll,
    WaterPuddle,
    DustBath,
    PlushStorm,
    TempestBeacon,
    MirrorClone,
    HiveTitan,
    MothShadow,
    /// Quirkybill R: permanent linked wormhole portal (up to 2 active).
    WormholePortal,
    /// Bunkercrab R: 2.0s prismatic shell dome that catches & freezes enemy projectiles mid-air.
    PrismCatch,
    /// Gossamer R: glowing Silk Beacon anchor for single-target Fate Tethers.
    SilkBeacon,
    /// Flickerfang R: 1v1 Silk Thunderdome pocket arena boundary.
    SilkArena,
    /// Puffguard R: synchronized clone chorus duplicate.
    PuffClone,
    /// Shadepaw W: Zed-style Living Shadow that mimics Q and can be swapped with W.
    ShadeShadow,
    /// Thornhide R: 4.2 s Tectonic Bramble Fault pulsing 3 seismic aftershocks & final inward yank.
    BrambleFault,
    /// Glassveil W: glowing ghost anchor left on takeoff; press W again to snap back.
    VeilGhost,
    /// Spitjet R: angled crystal mirror pylon reflecting beams & Pressure Jets (+25% dmg/bounce).
    PrismMirror,
    /// Quillstride Q/R: Katarina-style spinning pickup blade triggering whirlwind slash + E reset.
    SpinBlade,
    /// Hookbill R: Soul Voodoo Effigy ripped out of target; 55% of damage & CC transfers to real foe.
    VoodooDoll,
    /// Hookbill E: Sea Buoy dropped on hit/landing; allies who touch it get shielded & ride back to Hookbill.
    HookBuoy,
    /// Kettleshell R: Reverse-Polarity Dome flipping enemy healing to damage and 45% ally damage to healing.
    InversionDome,
    /// Tinkertusk R: Arc-Magnet Spotlight curving all nearby linear skillshots straight toward its center.
    MagnetBeam,
    /// Kestrel R: Thermal Launch Pad catapulting any champion or spar bot 7.5u forward across walls.
    LaunchPad,
    /// Flintfinch Perched Q: 18u cross-screen Siege Artillery mortar crater with Armor shred & execute.
    SiegeShell,
    /// Prismink Q/W/E: 5s Paint Pool (variant 1=Cyan, 2=Magenta, 3=Gold) speeding allies & slowing foes.
    PaintPool,
    /// Prismink W: delayed Magenta paint bomb rooting & coating Magenta paint.
    PaintBomb,
    /// Prismink R: giant prismatic Masterpiece Canvas pulsing cycling paint & 2x Q/W recharge for Prismink.
    PaintCanvas,
    /// Voltram Q: planted live copper Tesla Spike (max 3, 8s) for Short Circuit & Volt Zip chaining.
    TeslaSpike,
    /// Voltram R: crackling sentient Ball Lightning bouncing between enemies/Spikes every 0.55s; recast R yanks back!
    BallLightning,
    /// Scrapclaw Passive: collectible ground trash/scrap pile granting permanent HP/Armor/MR/AD + heal.
    ScrapPile,
    /// Scrapclaw Q: top-shoulder mortar shell lobbed onto a target circle, shredding Armor & dropping Scrap.
    ScrapMortar,
    /// Scrapclaw R: giant overhead arcade toy-machine claw descending, hoisting, mouse-dragging 2.5s, and slamming.
    CraneClaw,
    /// Snapclaw E: warm incandescent lightbulb floodlight pool revealing & marking Sight.
    SightBeacon,
    /// Grimwail R (Phantom Encore): controllable Bound Wraith ghost that obeys R/Alt+Right-Click,
    /// mirrors Grimwail's Q Death Shriek, attacks nearby foes, and silences on expiry.
    BansheeClone,
    /// Grimwail R (Phantom Encore): autonomous AI Wild Haunt ghost that scrambles around enemies
    /// and fires reduced-power Q Death Shriek skillshots on its own.
    BansheeHaunt,
    /// Barnaby W (Spring Bumper): spring-loaded clockwork bumper (10s, max 3) that knocks enemies
    /// back on touch and supercharges colliding Kinetic Spheres with an AoE burst + shield.
    SpringBumper,
    /// Marrow Q (Bury & Dig): buried Cursed Femur proximity ward-trap (45s, max 3) that reveals
    /// nearby foes and can be excavated on Q recast for AoE damage + 1.0s Stun + Bone Club empower.
    BuriedBone,
    /// Marrow R (Mark Territory): 8s spectral bone-fenced arena (+40% AS, Braced, rapid Q resets
    /// inside; enemies crossing the outer fence are feared and knocked back inward).
    BoneTerritory,
    /// Sno Q (Packed Slag): collectible snow pile dropped on impact; Sno walks over it to absorb +20 Snow Mass!
    SnowPile,
    /// Sno Passive (Snow Accumulation): slippery melted slush patch slowing enemies by 30% for 3.5s.
    SnoSlush,
    /// Velor Passive/Q/W/E/R (Living Calligraphy): persistent 10s Ink Puddle (max 8) granting +25% MS
    /// and camouflaging Velor after 1s; links E Shadow Submerged rapid ink-swimming.
    InkPuddle,
}
impl ZoneKind {
    pub(super) fn code(self) -> &'static str {
        match self {
            ZoneKind::Cinderfall => "cinderfall",
            ZoneKind::Freeze => "freeze",
            ZoneKind::WildBloom => "wild_bloom",
            ZoneKind::NetCast => "net_cast",
            ZoneKind::Thicket => "thicket",
            ZoneKind::Whiteout => "whiteout",
            ZoneKind::ArcStorm => "arc_storm",
            ZoneKind::Sanctuary => "sanctuary",
            ZoneKind::HearthRing => "hearth_ring",
            ZoneKind::LeyConduit => "ley_conduit",
            ZoneKind::BreezeRibbon => "breeze_ribbon",
            ZoneKind::Whirlpool => "whirlpool",
            ZoneKind::HighTide => "high_tide",
            ZoneKind::Sunbell => "sunbell",
            ZoneKind::Stampede => "stampede",
            ZoneKind::Moonbeam => "moonbeam",
            ZoneKind::SolsticeBloom => "solstice_bloom",
            ZoneKind::MagmaPool => "magma_pool",
            ZoneKind::Caldera => "caldera",
            ZoneKind::ClockTurret => "clock_turret",
            ZoneKind::Barrage => "barrage",
            ZoneKind::GravityOrb => "gravity_orb",
            ZoneKind::OrbitingStars => "orbiting_stars",
            ZoneKind::Supernova => "supernova",
            ZoneKind::Tailwind => "tailwind",
            ZoneKind::AcidPool => "acid_pool",
            ZoneKind::SmokeCloud => "smoke_cloud",
            ZoneKind::CatalystSpark => "catalyst_spark",
            ZoneKind::GrandElixir => "grand_elixir",
            ZoneKind::AuroraVeil => "aurora_veil",
            ZoneKind::NorthernLights => "northern_lights",
            ZoneKind::CrucibleSlam => "crucible_slam",
            ZoneKind::GlacierFortress => "glacier_fortress",
            ZoneKind::WinterStorm => "winter_storm",
            ZoneKind::BoilerTrail => "boiler_trail",
            ZoneKind::CavitationBubble => "cavitation_bubble",
            ZoneKind::WildHive => "wild_hive",
            ZoneKind::SoundMirror => "sound_mirror",
            ZoneKind::WebCanopy => "web_canopy",
            ZoneKind::AcidGlob => "acid_glob",
            ZoneKind::AmberDeluge => "amber_deluge",
            ZoneKind::EclipseNova => "eclipse_nova",
            ZoneKind::MidnightToll => "midnight_toll",
            ZoneKind::WaterPuddle => "water_puddle",
            ZoneKind::DustBath => "dust_bath",
            ZoneKind::PlushStorm => "plush_storm",
            ZoneKind::TempestBeacon => "tempest_beacon",
            ZoneKind::MirrorClone => "mirror_clone",
            ZoneKind::HiveTitan => "hive_titan",
            ZoneKind::MothShadow => "moth_shadow",
            ZoneKind::WormholePortal => "wormhole_portal",
            ZoneKind::PrismCatch => "prism_catch",
            ZoneKind::SilkBeacon => "silk_beacon",
            ZoneKind::SilkArena => "silk_arena",
            ZoneKind::PuffClone => "puff_clone",
            ZoneKind::ShadeShadow => "shade_shadow",
            ZoneKind::BrambleFault => "bramble_fault",
            ZoneKind::VeilGhost => "veil_ghost",
            ZoneKind::PrismMirror => "prism_mirror",
            ZoneKind::SpinBlade => "spin_blade",
            ZoneKind::VoodooDoll => "voodoo_doll",
            ZoneKind::HookBuoy => "hook_buoy",
            ZoneKind::InversionDome => "inversion_dome",
            ZoneKind::MagnetBeam => "magnet_beam",
            ZoneKind::LaunchPad => "launch_pad",
            ZoneKind::SiegeShell => "siege_shell",
            ZoneKind::PaintPool => "paint_pool",
            ZoneKind::PaintBomb => "paint_bomb",
            ZoneKind::PaintCanvas => "paint_canvas",
            ZoneKind::TeslaSpike => "tesla_spike",
            ZoneKind::BallLightning => "ball_lightning",
            ZoneKind::ScrapPile => "scrap_pile",
            ZoneKind::ScrapMortar => "scrap_mortar",
            ZoneKind::CraneClaw => "crane_claw",
            ZoneKind::SightBeacon => "sight_beacon",
            ZoneKind::BansheeClone => "banshee_clone",
            ZoneKind::BansheeHaunt => "banshee_haunt",
            ZoneKind::SpringBumper => "spring_bumper",
            ZoneKind::BuriedBone => "buried_bone",
            ZoneKind::BoneTerritory => "bone_territory",
            ZoneKind::SnowPile => "snow_pile",
            ZoneKind::SnoSlush => "sno_slush",
            ZoneKind::InkPuddle => "ink_puddle",
        }
    }
    fn slot(self) -> u8 {
        match self {
            ZoneKind::MagmaPool | ZoneKind::GravityOrb | ZoneKind::AcidPool
            | ZoneKind::AcidGlob | ZoneKind::SiegeShell | ZoneKind::PaintPool
            | ZoneKind::TeslaSpike | ZoneKind::ScrapMortar | ZoneKind::ScrapPile
            | ZoneKind::BuriedBone | ZoneKind::SnowPile | ZoneKind::SnoSlush => 0,
            ZoneKind::Freeze | ZoneKind::ClockTurret | ZoneKind::OrbitingStars | ZoneKind::Tailwind
            | ZoneKind::SmokeCloud | ZoneKind::AuroraVeil | ZoneKind::SoundMirror
            | ZoneKind::WaterPuddle | ZoneKind::DustBath | ZoneKind::TempestBeacon
            | ZoneKind::MothShadow | ZoneKind::PaintBomb | ZoneKind::SpringBumper
            | ZoneKind::InkPuddle => 1,
            ZoneKind::HearthRing | ZoneKind::LeyConduit | ZoneKind::BreezeRibbon
            | ZoneKind::Whirlpool | ZoneKind::Moonbeam | ZoneKind::CatalystSpark
            | ZoneKind::CavitationBubble | ZoneKind::WildHive | ZoneKind::HookBuoy
            | ZoneKind::SightBeacon => 2,
            _ => 3,
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Zone {
    pub(super) id: u32,
    pub(super) owner: usize,
    pub(super) kind: ZoneKind,
    pub(super) rank: u8,
    pub(super) x: f32,
    pub(super) z: f32,
    /// The far end of a fire trail; the direction a wave rolls in.
    pub(super) end: (f32, f32),
    pub(super) radius: f32,
    /// Match time it was cast.
    pub(super) born: f32,
    /// Seconds until it lands.
    pub(super) delay: f32,
    pub(super) landed: bool,
    /// Seconds it stays once landed.
    pub(super) left: f32,
    pub(super) total: f32,
    /// Damage or healing before defence: a hit for a circle, a second's
    /// worth for a zone, a tick's worth for a fire trail.
    pub(super) raw: f32,
    pulse: f32,
    pub(super) travelled: f32,
    /// Seconds each enemy champion has spent inside.
    inside: Vec<(u8, f32)>,
    /// Champions and pets it has already dealt with once.
    pub(super) done: Vec<u8>,
    pub(super) done_pets: Vec<u32>,
    /// Per-pet cooldown timers (used by orbiting star orbs).
    pet_hits: Vec<(u32, f32)>,
    /// Melee/skillshot cooldown for summons (`MirrorClone`, `HiveTitan`, `BansheeClone`, `BansheeHaunt`).
    pub(super) attack_cd: f32,
    /// Remaining superheated ticks (Sootwhisker R) or boosted/variant state (Loommoth R-Shadow = 1).
    pub(super) superheat_ticks: u8,
    /// Remaining basic-attack hits before a destructible deployable (`ClockTurret`) breaks (`3 -> 0`).
    pub(super) hits: u8,
    /// Health and crowd-control timers for killable/stunnable summons (`HiveTitan` / Grizzle).
    pub(super) hp: f32,
    pub(super) max_hp: f32,
    pub(super) stun: f32,
    pub(super) root: f32,
    pub(super) slow: f32,
    /// Hookbill R (Voodoo Effigy): linked real enemy champion index (or spar bot when `linked_spar`).
    pub(super) linked_champ: Option<usize>,
    pub(super) linked_spar: bool,
}

impl Zone {
    /// Whether enemies can right-click / basic-attack this zone (`ClockTurret` or `HiveTitan`).
    pub(super) fn is_targetable_zone(&self) -> bool {
        (self.kind == ZoneKind::ClockTurret && self.hits > 0)
            || (self.kind == ZoneKind::HiveTitan && self.hp > 0.0 && self.left > 0.0)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct PlayerWall {
    pub(super) id: u32,
    pub(super) owner: usize,
    pub(super) team: u8,
    pub(super) x0: f32,
    pub(super) z0: f32,
    pub(super) x1: f32,
    pub(super) z1: f32,
    pub(super) half_thick: f32,
    pub(super) left: f32,
    pub(super) total: f32,
}

/// A cast between the key press and its release.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Casting {
    pub(super) slot: usize,
    pub(super) yaw: f32,
    pub(super) reach: f32,
    pub(super) end: Option<(f32, f32)>,
    pub(super) left: f32,
    pub(super) total: f32,
}

/// A champion carried from one point to another by its own ability.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Travel {
    pub(super) slot: usize,
    pub(super) from: (f32, f32),
    pub(super) to: (f32, f32),
    pub(super) left: f32,
    pub(super) total: f32,
    pub(super) raw: f32,
    pub(super) target: Option<u8>,
}

/// Tuskram R (Glacial Katamari): rolling snowball that scoops up minions & enemy champions.
#[derive(Clone, Debug)]
pub(super) struct SnowballRoll {
    pub(super) yaw: f32,
    pub(super) left: f32,
    pub(super) size: f32,
    pub(super) speed: f32,
    pub(super) raw: f32,
    pub(super) rank: u8,
    pub(super) carried_champs: Vec<usize>,
    pub(super) carried_pets: Vec<u32>,
    pub(super) carried_spar: bool,
}

/// Gossamer R (Twin Fate Tether): binds two enemy champions or an enemy to a glowing Silk Beacon.
#[derive(Clone, Debug)]
pub(super) struct FateTether {
    pub(super) owner: usize,
    pub(super) team: u8,
    pub(super) a_champ: Option<usize>,
    pub(super) a_spar: bool,
    pub(super) b_champ: Option<usize>,
    pub(super) beacon_pos: Option<(f32, f32)>,
    pub(super) max_len: f32,
    pub(super) left: f32,
    pub(super) total: f32,
}

/// Flickerfang R (1v1 Silk Thunderdome): isolated pocket dimension trapping 2 duelists.
#[derive(Clone, Copy, Debug)]
pub(super) struct DuelRealm {
    pub(super) owner: usize,
    pub(super) victim: Option<usize>,
    pub(super) spar_team: Option<u8>,
    pub(super) center: (f32, f32),
    pub(super) radius: f32,
    pub(super) left: f32,
}

/// Scrapclaw R (Crane Drop): arcade toy-machine claw dropping from above, hoisting a target
/// champion (or spar bot), slowly gliding toward Scrapclaw's live mouse cursor for 2.5 s,
/// then slamming them down for heavy damage and a 0.5 s stun.
#[derive(Clone, Copy, Debug)]
pub(super) struct CraneClaw {
    pub(super) zone_id: u32,
    pub(super) x: f32,
    pub(super) z: f32,
    pub(super) target: (f32, f32),
    /// Countdown while the claw descends from above (`0.35 -> 0.0`).
    pub(super) drop_left: f32,
    /// Countdown while carrying the hoisted target (`2.50 -> 0.0`).
    pub(super) carry_left: f32,
    pub(super) victim: Option<usize>,
    pub(super) spar_team: Option<usize>,
    pub(super) raw: f32,
    pub(super) rank: u8,
}

/// What a champion's kit remembers between casts.
#[derive(Clone, Debug, Default)]
pub(super) struct KitState {
    pub(super) casting: Option<Casting>,
    pub(super) travel: Option<Travel>,
    /// Seconds for which the next basic attack is empowered.
    pub(super) empower: f32,
    /// Seconds for which the next basic attack is made at once.
    pub(super) quick: f32,
    /// Voltkit's Static Build.
    pub(super) charges: u8,
    pub(super) charges_left: f32,
    pub(super) frenzy: f32,
    pub(super) roost: f32,
    pub(super) roost_age: f32,
    /// Spore Pod charges spent, and the seconds until one returns.
    pub(super) pods_used: u8,
    pub(super) pod_timer: f32,
    /// Seconds the enemy team has gone without sight of Shadepaw.
    pub(super) unseen: f32,
    pub(super) claw_cd: f32,
    pub(super) claw_primed: bool,
    pub(super) veiled: f32,
    /// Final Cut's victim, and until when its knock-out refunds the cooldown.
    pub(super) final_cut: Option<(u8, f32)>,
    /// When Bramble Coat last answered each attacking champion, by index.
    pub(super) bramble_stung: Vec<(usize, f32)>,
    /// Whether Thornhide's Barkskin shield is currently awaiting its end pulse.
    pub(super) barkskin: bool,
    /// Tempest Quiver Volley charges and remaining window.
    pub(super) volley_charges: u8,
    pub(super) volley_left: f32,
    /// Tinkertusk's Scrap Salvage stacks and timer.
    pub(super) salvage_stacks: u8,
    pub(super) salvage_left: f32,
    /// Miretoad's Thick Mucus cooldown.
    pub(super) mucus_cd: f32,
    /// Rumblehorn's Crystal Carapace cooldown.
    pub(super) carapace_cd: f32,
    /// Nightlynx's Veil Mark on a lane pet or camp creature, and in draft spar mode.
    pub(super) veil_pet: Option<(u32, f32)>,
    pub(super) veil_spar: f32,
    pub(super) veil_spar_proc: bool,
    pub(super) veil_reset_cd: f32,
    /// Sporeling's Ambush Spores cooldown.
    pub(super) ambush_cd: f32,
    /// Tidemink's Bubble -> Q empower window.
    pub(super) bubble_empowers: f32,
    /// Misttail's Q -> W echo window expiry timestamp.
    pub(super) misted_until: f32,
    /// Ironpaw's deployed Runic Frost-Anvil position (None when held).
    pub(super) anvil_pos: Option<(f32, f32)>,
    /// Rimebull's Shrine Bell cooldown, Horn Rush combo window, and Rime Bellow aura.
    pub(super) shrine_bell_cd: f32,
    pub(super) horn_rush_window: f32,
    pub(super) bellow_left: f32,
    pub(super) bellow_pulse: f32,
    pub(super) bellow_rank: u8,
    /// Gritfang's Cyclone Shred spin, Battle Grit fury stacks, and Guillotine window.
    pub(super) spin_left: f32,
    pub(super) spin_pulse: f32,
    pub(super) spin_rank: u8,
    pub(super) fury_stacks: u8,
    pub(super) fury_left: f32,
    pub(super) guillotine: Option<(u8, f32)>,
    /// Cragbeaver's Timber Mason shield cooldown.
    pub(super) timber_cd: f32,
    /// Vesperwing's Storm-Raven form toggle, independent alt-form cooldowns, and draft Prey.
    pub(super) feral: bool,
    pub(super) alt_cooldown: [f32; 3],
    pub(super) prey_spar: f32,
    pub(super) freeze_shatter: f32,
    /// Kettleshell steam (0..100) / Tuskram momentum (0..100) and Q bounce window.
    pub(super) steam: f32,
    pub(super) q_bounce_window: f32,
    /// Snapjaws hit counter for Cavitation Pop.
    pub(super) cavitation_hits: u8,
    /// Honeygrit spite stacks, Thick Pelt CD, and Don't Care berserk window.
    pub(super) spite: u8,
    pub(super) pelt_cd: f32,
    pub(super) berserk_left: f32,
    /// Quillstride Rhythm Step stacks and decay.
    pub(super) rhythm: u8,
    pub(super) rhythm_left: f32,
    pub(super) last_rhythm_basic: bool,
    /// Glassveil Color Shift empowerment.
    pub(super) shift_primed: bool,
    /// Echojay Perfect Pitch stacks, last slot, window, Sound Mirror position, and Spirit Rush dashes.
    pub(super) echo_stacks: u8,
    pub(super) echo_left: f32,
    pub(super) echo_last_slot: Option<u8>,
    pub(super) mirror_pos: Option<(f32, f32)>,
    pub(super) echo_rush_charges: u8,
    pub(super) echo_rush_left: f32,
    pub(super) echo_rush_cd: f32,
    /// Loommoth Moonlit Orbit stacks, Umbral Mark (victim, left, stored_dmg), draft spar mark,
    /// and Q dash-to-enemy -> return-to-origin recast chain.
    pub(super) moon_stacks: u8,
    pub(super) umbral_mark: Option<(usize, f32, f32)>,
    pub(super) umbral_spar: (f32, f32),
    pub(super) moth_q_stage: u8,
    pub(super) moth_q_left: f32,
    pub(super) moth_q_target: Option<usize>,
    pub(super) moth_q_hit_pos: (f32, f32),
    pub(super) moth_q_origin: (f32, f32),
    /// Clockowl Silent Feather empowerment.
    pub(super) silent_primed: bool,
    /// Spitjet standing in WaterPuddle or on Frozen River.
    pub(super) in_water: bool,
    /// Pebblepop Favorite Rock toggle, hit counter, and R slingshot cast-center anchor.
    pub(super) quartz_rock: bool,
    pub(super) rock_hits: u8,
    pub(super) slingshot_origin: Option<(f32, f32)>,
    /// Snapclaw Claw Heat stacks (0..4).
    pub(super) claw_heat: u8,
    /// Puffguard Inflate stacks (0..3), 3s Q machine-gun + overheat state, and E jump-spin-return state.
    pub(super) inflate: u8,
    pub(super) inflate_left: f32,
    pub(super) puff_mg_left: f32,
    pub(super) puff_mg_tick: f32,
    pub(super) puff_mg_raw: f32,
    pub(super) puff_overheat_left: f32,
    pub(super) puff_e_origin: (f32, f32),
    pub(super) puff_e_spin_left: f32,
    pub(super) puff_e_spin_raw: f32,
    /// High overhead arc timer when flung over Tuskram's head by E (Tusk Fling).
    pub(super) fling_arc_left: f32,
    /// Scrapclaw (#45): permanent Scrap Salvage stacks, combat scrap timer, active Crane Drop ult,
    /// and seat of Scrapclaw currently hoisting this champion in the arcade claw.
    pub(super) heavy_shell: u8,
    pub(super) still_time: f32,
    pub(super) shell_cd: f32,
    pub(super) scrap_stacks: u16,
    pub(super) scrap_held: u8,
    pub(super) scrap_combat_cd: f32,
    pub(super) crane_claw: Option<CraneClaw>,
    pub(super) crane_hoisted_by: Option<u8>,
    /// Axlbloom Regrow internal CD.
    pub(super) regrow_cd: f32,
    /// Quirkybill Electro-Sense event CD.
    pub(super) sense_cd: f32,
    /// Cinderclaw E: active 1.2s claw haul `(victim_index, seconds_left)`.
    pub(super) drag_victim: Option<(usize, f32)>,
    /// Cinderclaw E in Draft Practice: active 1.2s claw haul on sparring bot `(team, seconds_left)`.
    pub(super) drag_spar: Option<(usize, f32)>,
    /// Miretoad R: active belly swallow `(victim_index, is_ally, seconds_left, raw_damage, soggy_bite)`.
    pub(super) swallow_victim: Option<(usize, bool, f32, f32, bool)>,
    /// Miretoad R in Draft Practice: active belly swallow on sparring bot `(team, seconds_left, raw_damage)`.
    pub(super) swallow_spar: Option<(usize, f32, f32)>,
    /// Seat of Miretoad currently holding this champion inside its belly.
    pub(super) swallowed_by: Option<u8>,
    /// Anti-ping-pong cooldown after warping through a Quirkybill Wormhole Portal.
    pub(super) portal_cd: f32,
    /// Sootbarrel R (Kiln Mimic): most recently cast basic ability slot (`0=Q, 1=W, 2=E`).
    pub(super) mimic_slot: Option<u8>,
    /// Tuskram R (Glacial Katamari): active rolling snowball state.
    pub(super) snowball: Option<SnowballRoll>,
    /// Axlbloom R (Immortal Vial): 4s cannot-drop-below-1-HP debt pool.
    pub(super) death_debt_left: f32,
    pub(super) death_debt_stored: f32,
    pub(super) death_debt_rank: u8,
    /// Axlbloom R (Mortal Vial on enemy): 4s cursed vial pooling damage taken to detonate on expiry.
    pub(super) mortal_vial_left: f32,
    pub(super) mortal_vial_stored: f32,
    pub(super) mortal_vial_caster: Option<(usize, f32)>,
    /// Chinchime R (Scale Chime): `0.45` = Shrunk enemy, `1.85` = Colossus ally (`0.0` = normal).
    pub(super) scale_mult: f32,
    pub(super) scale_left: f32,
    pub(super) colossus_shove_cd: f32,
    /// Frostmole Q: 3-charge ammo bank (`0..=3` spent) + recharge timer + stacking chill stacks on victim.
    pub(super) frost_q_used: u8,
    pub(super) frost_q_timer: f32,
    pub(super) chill_stacks: u8,
    pub(super) chill_left: f32,
    /// Loommoth R (Puppet Strings): `(caster_index, seconds_left, friendly_fire_cd)`.
    pub(super) puppet_by: Option<(usize, f32, f32)>,
    /// Glassveil E (Mirror Cyclone): Dr. Mundo W-style spinning blade orbit around Glassveil.
    pub(super) mirror_spin_left: f32,
    pub(super) mirror_spin_pulse: f32,
    pub(super) mirror_spin_raw: f32,
    /// Shadepaw E (Shadow Slash): 3.0s free recast window after Cross-Swap to snap back to the other shadow.
    pub(super) shadow_e_recast: f32,
    /// Shadepaw W (Living Shadow): brief 0.35s debounce after swapping so rapid presses don't double-bounce.
    pub(super) shadow_w_cd: f32,
    /// Echojay R (Past-Self Encore): 3-second delayed history `(x, z, yaw, Option<(slot, yaw)>)` + active replay timer.
    pub(super) echo_history: Vec<(f32, f32, f32, Option<(u8, f32)>)>,
    pub(super) echo_sample_cd: f32,
    pub(super) echo_replay_left: f32,
    pub(super) echo_ghost_pos: Option<(f32, f32, f32)>,
    /// Spitjet R (Prism Ricochet): 6.0s window granting 4 wall/mirror bounces (+25% dmg/bounce) to Q.
    pub(super) prism_mirror_left: f32,
    /// Misttail W + R: last shielded ally stamped as Misttail's Magnetic Polarity Anchor.
    pub(super) magnetic_anchor: Option<usize>,
    /// Snapclaw Passive (Cooldown Vampire): remaining seconds ticking enemy Q/W/E cooldowns backward,
    /// plus internal cooldown on Snapclaw's own Q/W/E refund to prevent uncapped AoE resets.
    pub(super) siphon_left: f32,
    pub(super) siphon_icd: f32,
    /// Kestrel R (Thermal Launch Pad): anti-loop cooldown before this champion can launch again.
    pub(super) pad_cd: f32,
    /// Hookbill Q/W/E: seconds while Hookbill's single pirate hook is still retracting/reeling in.
    pub(super) hook_busy: f32,
    /// Hookbill Practice sparring bot Hooked mark timer so Q -> W / W -> Q does 50% + 50% full pull.
    pub(super) spar_hooked: f32,
    /// Voltram E (Volt Zip): 4..=7 charges by rank, recharge timer, and crisp 0.22s lockout.
    pub(super) volt_zip_used: u8,
    pub(super) volt_zip_timer: f32,
    pub(super) volt_zip_cd: f32,
    /// Jolthare Storm Charge marks on lane minions & jungle camp creatures `(minion_id, seconds_left)`.
    pub(super) pet_storm_marks: Vec<(u32, f32)>,
    /// Draft Practice spar bot tracking for Prismink paint color (1/2/3) & Jolthare Storm Charge (0..=3).
    pub(super) spar_paint_color: u8,
    pub(super) spar_storm_stacks: u8,
    pub(super) spar_volt_zip_lock: f32,
    /// Starweaver Q (Gravity Orb): current persistent orb anchor `(x, z)` while within leash range.
    pub(super) gravity_orb_pos: Option<(f32, f32)>,
    /// Starweaver R (Abyssal Bloom): 2.4 s orb tentacle grab holding enemies to the Jelly Orb
    /// while Q & W reset and swing them around for distance-scaled magic damage!
    pub(super) abyssal_grab_left: f32,
    pub(super) abyssal_grab_rank: u8,
    pub(super) abyssal_grab_victims: Vec<usize>,
    pub(super) abyssal_grab_spar: bool,
    pub(super) abyssal_grab_pos: (f32, f32),
    pub(super) abyssal_grab_dist: f32,
    pub(super) abyssal_grab_ticked_dist: f32,
    /// Steampango R (Overpressure Meltdown): remaining fuse seconds (`1.35 -> 0.0`) and cached blast damage.
    pub(super) boiler_fuse_left: f32,
    pub(super) boiler_fuse_raw: f32,
    /// Barnaby (Rift Pinballer): Multiball JACKPOT counter (`0..5`), timer, sequential cone burst, E wall-reset tracker, and Q flipper recast debounce.
    pub(super) jackpot_hits: u8,
    pub(super) jackpot_left: f32,
    pub(super) multiball_burst: Option<(u8, f32, f32, f32)>,
    pub(super) flip_reset_used: bool,
    pub(super) flip_reset_cd: f32,
    pub(super) flip_q_cd: f32,
    /// Ignis, the Ashen Forgemaster: Hearth-Fire Fuel Heat (`0..100`), 6s Overheat timer, and W Blast Furnace pulse/recast timers.
    pub(super) ignis_heat: f32,
    pub(super) overheat_left: f32,
    pub(super) overheat_pulse: f32,
    pub(super) furnace_left: f32,
    pub(super) furnace_age: f32,
    pub(super) furnace_pulse: f32,
    /// Marrow, the Graveyard Hound: Q Dig debounce, W Fetch embedded rib-bone window/target/pos, and P Scent Trail flag.
    pub(super) dig_cd: f32,
    pub(super) fetch_left: f32,
    pub(super) fetch_target: Option<usize>,
    pub(super) fetch_pos: Option<(f32, f32)>,
    pub(super) fetch_spar: bool,
    pub(super) scent_active: bool,
    /// Sno, the Winter's Wrath (#6): Snow Mass (0..100), slush melt ICD, and W Frostbite Melt aura timers.
    pub(super) snow_mass: f32,
    pub(super) snow_melt_cd: f32,
    pub(super) sno_w_left: f32,
    pub(super) sno_w_pulse: f32,
    /// Velor, the Inkblade (#12): Ink Puddle camo prime, active camo, E Shadow Submerged timer/rank,
    /// R Death Warrant pending blink `(target_idx_or_MAX, delay, rank)`, R 8s takedown refresh window,
    /// and Practice Yard spar Blot mark timer.
    pub(super) ink_puddle_time: f32,
    pub(super) ink_camo: bool,
    pub(super) ink_submerged: f32,
    pub(super) ink_submerge_rank: u8,
    pub(super) death_warrant: Option<(usize, f32, u8)>,
    pub(super) final_stroke_window: f32,
    pub(super) final_stroke_saved_cd: f32,
    pub(super) ink_blot_spar: f32,
    /// Gordie, the Frozen Snipe (#37): One-Timer puck charges (0..=3), timer, R Power Play timer,
    /// E Power Skate Armor Shred arm timer, W Give & Go Pass Link `(ally_idx, left, icd)`.
    pub(super) gordie_onetimer: u8,
    pub(super) gordie_onetimer_left: f32,
    pub(super) gordie_powerplay: f32,
    pub(super) gordie_shred_next: f32,
    pub(super) gordie_pass_link: Option<(usize, f32, f32)>,
}

#[derive(Clone, Debug)]
pub(super) struct Trap {
    pub(super) owner: usize,
    /// Voltkit's snare or Sporeling's pod.
    pub(super) champ: usize,
    pub(super) damage: f32,
    pub(super) x: f32,
    pub(super) z: f32,
    pub(super) arm: f32,
    pub(super) remaining: f32,
    /// Size multiplier (`1.0` base; Sporeling E grows Spore Pods to `2.0..=3.5`).
    pub(super) scale: f32,
}

pub(super) fn closest_on_segment(from: (f32, f32), to: (f32, f32), point: (f32, f32)) -> (f32, f32) {
    let (dx, dz) = (to.0 - from.0, to.1 - from.1);
    let length_sq = dx * dx + dz * dz;
    let along = if length_sq < 1.0e-6 { 0.0 } else {
        (((point.0 - from.0) * dx + (point.1 - from.1) * dz) / length_sq).clamp(0.0, 1.0)
    };
    (from.0 + along * dx, from.1 + along * dz)
}

pub(super) fn gap_to_segment(from: (f32, f32), to: (f32, f32), point: (f32, f32)) -> f32 {
    let closest = closest_on_segment(from, to, point);
    (point.0 - closest.0).hypot(point.1 - closest.1)
}

impl PetArena {
    pub(super) fn add_zone(&mut self, owner: usize, kind: ZoneKind, at: (f32, f32),
        radius: f32, delay: f32, seconds: f32, raw: f32) -> u32 {
        let id = self.next_zone_id;
        self.next_zone_id = self.next_zone_id.wrapping_add(1);
        let rank = self.players[owner].ranks[usize::from(kind.slot())].max(1);
        let max_hp = if kind == ZoneKind::HiveTitan {
            let base = [1200.0, 2000.0, 2800.0][usize::from(rank.clamp(1, 3)) - 1];
            base + 0.15 * self.players[owner].stats().health
        } else {
            0.0
        };
        self.zones.push(Zone { id, owner, kind, rank, x: at.0, z: at.1, end: at, radius,
            born: self.time, delay,
            landed: false, left: seconds, total: seconds, raw, pulse: 0.0, travelled: 0.0, inside: Vec::new(),
            done: Vec::new(), done_pets: Vec::new(), pet_hits: Vec::new(), attack_cd: 0.0, superheat_ticks: 0,
            hits: if kind == ZoneKind::ClockTurret { TURRET_HITS } else { 0 },
            hp: max_hp, max_hp, stun: 0.0, root: 0.0, slow: 0.0,
            linked_champ: None, linked_spar: false });
        id
    }
    /// Enemy basic attack against a targetable zone (`ClockTurret` or `HiveTitan` / Grizzle).
    pub(super) fn hit_turret_or_summon(&mut self, id: u32, by: usize, events: &mut Vec<Value>) {
        if let Some(kind) = self.zones.iter().find(|z| z.id == id).map(|z| z.kind) {
            if kind == ZoneKind::HiveTitan {
                let stats = self.players[by].stats();
                let mut dmg = stats.attack;
                if self.players[by].kit.empower > 0.0 {
                    dmg *= 1.25;
                }
                self.damage_summon(id, dmg, Some(by), events);
                return;
            }
        }
        self.hit_turret(id, by, events);
    }
    /// Deals damage to a killable summon (`HiveTitan` / Grizzle). Returns `true` if killed.
    pub(super) fn damage_summon(&mut self, id: u32, amount: f32, by: Option<usize>,
        events: &mut Vec<Value>) -> bool {
        if amount <= 0.0 { return false; }
        let Some(at) = self.zones.iter().position(|z|
            z.id == id && z.kind == ZoneKind::HiveTitan && z.hp > 0.0) else { return false };
        let owner_team = self.players[self.zones[at].owner].team;
        if let Some(by) = by {
            if self.players[by].team == owner_team { return false; }
        }
        let zone = &mut self.zones[at];
        let dealt = amount.min(zone.hp);
        zone.hp = (zone.hp - dealt).max(0.0);
        let (x, z, hp, dead) = (zone.x, zone.z, zone.hp, zone.hp <= 0.0);
        let seat = by.map(|b| self.players[b].seat);
        events.push(json!({"kind":"pet_minion_hit","seat":seat,"id":id,"x":x,"z":z,"damage":dealt}));
        if dead {
            let bounty: u16 = 50;
            self.zones.remove(at);
            if let Some(by) = by {
                self.players[by].earn(bounty);
            }
            events.push(json!({"kind":"pet_arena_blast","seat":seat.unwrap_or(0),
                "champ":HONEYGRIT,"slot":3,"zone":"hive_titan_death","x":x,"z":z,"radius":2.4}));
        } else if hp < 1.0 {
            self.zones[at].hp = 1.0;
        }
        dead
    }
    /// Applies crowd control (Stun, Knock, Root, Slow, Taunt) to a killable summon (`HiveTitan`).
    pub(super) fn control_summon(&mut self, id: u32, control: Option<Control>, from: Option<(f32, f32)>) {
        let Some(c) = control else { return };
        let Some(at) = self.zones.iter().position(|z|
            z.id == id && z.kind == ZoneKind::HiveTitan && z.hp > 0.0) else { return };
        let layout = self.layout();
        let zone = &mut self.zones[at];
        match c.kind {
            EffectKind::Stun => {
                zone.stun = zone.stun.max(c.seconds);
            }
            EffectKind::Knock => {
                zone.stun = zone.stun.max(c.seconds.max(0.25));
                if let Some((fx, fz)) = from {
                    let (ox, oz) = (zone.x - fx, zone.z - fz);
                    let d = ox.hypot(oz);
                    if d > 0.05 {
                        let push = c.strength.clamp(0.4, 3.0);
                        let raw = (zone.x + ox / d * push, zone.z + oz / d * push);
                        let clamped = layout.clamp_bounds(raw);
                        if !layout.in_wall(clamped.0, clamped.1, 0.40) {
                            zone.x = clamped.0;
                            zone.z = clamped.1;
                        }
                    }
                }
            }
            EffectKind::Root => {
                zone.root = zone.root.max(c.seconds);
            }
            EffectKind::Slow => {
                zone.slow = zone.slow.max(c.seconds);
            }
            EffectKind::Taunt => {
                if let Some(pos) = from {
                    zone.end = pos;
                }
            }
            _ => {}
        }
    }
    /// Hits and applies CC to every enemy killable summon (`HiveTitan`) inside a circle.
    pub(super) fn blast_summons(&mut self, owner: usize, at: (f32, f32), radius: f32, damage: f32,
        control: Option<Control>, events: &mut Vec<Value>) {
        let team = self.players[owner].team;
        let ids: Vec<u32> = self.zones.iter()
            .filter(|z| z.kind == ZoneKind::HiveTitan && z.hp > 0.0
                && self.players[z.owner].team != team
                && (z.x - at.0).hypot(z.z - at.1) < radius + 0.85)
            .map(|z| z.id)
            .collect();
        for id in ids {
            if !self.damage_summon(id, damage, Some(owner), events) {
                self.control_summon(id, control, Some(at));
            }
        }
    }
    /// Hits and applies CC to every enemy killable summon (`HiveTitan`) inside a cone.
    pub(super) fn cone_summons(&mut self, owner: usize, damage: f32, control: Option<Control>,
        range: f32, yaw: f32, cone: f32, events: &mut Vec<Value>) {
        let p = &self.players[owner];
        let (x, z, team) = (p.runner.x, p.runner.z, p.team);
        let (dx, dz) = direction(yaw);
        let ids: Vec<u32> = self.zones.iter()
            .filter(|zone| {
                if zone.kind != ZoneKind::HiveTitan || zone.hp <= 0.0
                    || self.players[zone.owner].team == team {
                    return false;
                }
                let (ox, oz) = (zone.x - x, zone.z - z);
                let dist = ox.hypot(oz);
                dist <= range + 0.85 && (dist < 0.05 || (ox * dx + oz * dz) / dist >= cone)
            })
            .map(|zone| zone.id)
            .collect();
        for id in ids {
            if !self.damage_summon(id, damage, Some(owner), events) {
                self.control_summon(id, control, Some((x, z)));
            }
        }
    }
    /// One enemy basic attack against a deployable `ClockTurret` (3 shots destroy it).
    pub(super) fn hit_turret(&mut self, id: u32, by: usize, events: &mut Vec<Value>) {
        let Some(at) = self.zones.iter().position(|z| z.id == id && z.kind == ZoneKind::ClockTurret) else { return };
        let zone = &mut self.zones[at];
        let owner_team = self.players[zone.owner].team;
        if self.players[by].team == owner_team { return; }
        zone.hits = zone.hits.saturating_sub(1);
        let (x, z, hits) = (zone.x, zone.z, zone.hits);
        if hits == 0 {
            self.zones.remove(at);
            self.players[by].earn(TURRET_GOLD);
        }
        events.push(json!({"kind":"crownfall_turret_hit","seat":self.players[by].seat,
            "id":id,"team":owner_team,"hits":hits,"gold":if hits == 0 { TURRET_GOLD } else { 0 },
            "x":x,"z":z}));
    }
    pub(super) fn add_active_zone(&mut self, owner: usize, kind: ZoneKind, at: (f32, f32),
        radius: f32, seconds: f32, raw: f32) -> u32 {
        let id = self.add_zone(owner, kind, at, radius, 0.0, seconds, raw);
        if let Some(zone) = self.zones.last_mut() {
            zone.landed = true;
        }
        id
    }
    pub(super) fn spawn_wall(&mut self, owner: usize, p0: (f32, f32), p1: (f32, f32), seconds: f32) -> u32 {
        let owned = self.walls.iter().filter(|w| w.owner == owner).count();
        if owned >= WALL_MAX_ACTIVE {
            if let Some(oldest) = self.walls.iter().position(|w| w.owner == owner) {
                self.walls.remove(oldest);
            }
        }
        let layout = self.layout();
        let p0 = layout.clamp_bounds(p0);
        let p1 = layout.clamp_bounds(p1);
        let id = self.next_wall_id;
        self.next_wall_id = self.next_wall_id.wrapping_add(1);
        let team = self.players[owner].team;
        let duration = if self.weather.kind == WeatherKind::DeepFreeze {
            seconds * WEATHER_FREEZE_WALL_SCALE
        } else {
            seconds
        };
        self.walls.push(PlayerWall {
            id,
            owner,
            team,
            x0: p0.0,
            z0: p0.1,
            x1: p1.0,
            z1: p1.1,
            half_thick: WALL_HALF_THICK,
            left: duration,
            total: duration,
        });
        // Immediately nudge any overlapping enemy champions cleanly out to the nearest
        // clear side of the newly spawned wall (trying both sides so they never stay
        // trapped between an ice wall and static jungle terrain).
        let in_match = self.time >= DRAFT;
        for vi in 0..self.players.len() {
            if self.players[vi].team == team || !self.players[vi].in_play() {
                continue;
            }
            let vp = (self.players[vi].runner.x, self.players[vi].runner.z);
            let pteam = self.players[vi].team;
            if self.point_in_enemy_wall(pteam, vp, CHAMPION_RADIUS) {
                let safe = self.nudge_clear_of_enemy_walls(pteam, vp, CHAMPION_RADIUS, in_match);
                self.players[vi].runner.x = safe.0;
                self.players[vi].runner.z = safe.1;
            }
        }
        id
    }
    pub(super) fn step_walls(&mut self, dt: f32) {
        if self.kind != 1 { return; }
        for wall in &mut self.walls {
            wall.left -= dt;
        }
        self.walls.retain(|wall| wall.left > 0.0);
    }
    pub(super) fn point_in_enemy_wall(&self, team_of_victim: u8, pos: (f32, f32), radius: f32) -> bool {
        self.walls.iter().any(|w| w.team != team_of_victim && w.left > 0.0
            && gap_to_segment((w.x0, w.z0), (w.x1, w.z1), pos) < w.half_thick + radius)
    }
    pub(super) fn push_out_of_enemy_walls(&self, team_of_unit: u8, mut pos: (f32, f32), radius: f32) -> (f32, f32) {
        let layout = self.layout();
        // Run up to 4 projection passes with small clearance epsilon so multi-wall
        // corners (e.g. Detecpanda R's 3-wall Glacier Fortress) resolve cleanly.
        for _ in 0..4 {
            let mut moved = false;
            for w in &self.walls {
                if w.team == team_of_unit || w.left <= 0.0 { continue; }
                let closest = closest_on_segment((w.x0, w.z0), (w.x1, w.z1), pos);
                let (ox, oz) = (pos.0 - closest.0, pos.1 - closest.1);
                let dist = ox.hypot(oz);
                let min_dist = w.half_thick + radius + 0.04;
                if dist < min_dist {
                    let (nx, nz) = if dist > 1.0e-4 {
                        (ox / dist, oz / dist)
                    } else {
                        let (wx, wz) = (w.x1 - w.x0, w.z1 - w.z0);
                        let wlen = wx.hypot(wz).max(1.0e-4);
                        (-wz / wlen, wx / wlen)
                    };
                    pos = layout.clamp_bounds((closest.0 + nx * min_dist, closest.1 + nz * min_dist));
                    moved = true;
                }
            }
            if !moved {
                break;
            }
        }
        pos
    }
    /// Resolves a unit overlapping one or more enemy player walls to the nearest
    /// legal non-wall position—falling back to the opposite side of the wall or
    /// `walk_target` if the primary push hits static jungle terrain.
    pub(super) fn nudge_clear_of_enemy_walls(
        &self,
        team_of_unit: u8,
        pos: (f32, f32),
        radius: f32,
        check_static_walls: bool,
    ) -> (f32, f32) {
        let layout = self.layout();
        let primary = self.push_out_of_enemy_walls(team_of_unit, pos, radius);
        if !check_static_walls || !layout.in_wall(primary.0, primary.1, radius) {
            return primary;
        }
        // Primary side is blocked by static terrain: try pushing out to the opposite side
        // of the nearest overlapping enemy wall, then resolve any remaining walls.
        if let Some(w) = self.walls.iter()
            .filter(|w| w.team != team_of_unit && w.left > 0.0)
            .min_by(|a, b| {
                gap_to_segment((a.x0, a.z0), (a.x1, a.z1), pos)
                    .total_cmp(&gap_to_segment((b.x0, b.z0), (b.x1, b.z1), pos))
            })
        {
            let closest = closest_on_segment((w.x0, w.z0), (w.x1, w.z1), pos);
            let (ox, oz) = (pos.0 - closest.0, pos.1 - closest.1);
            let dist = ox.hypot(oz);
            let (nx, nz) = if dist > 1.0e-4 {
                (-ox / dist, -oz / dist)
            } else {
                let (wx, wz) = (w.x1 - w.x0, w.z1 - w.z0);
                let wlen = wx.hypot(wz).max(1.0e-4);
                (wz / wlen, -wx / wlen)
            };
            let min_dist = w.half_thick + radius + 0.08;
            let flipped = layout.clamp_bounds((closest.0 + nx * min_dist, closest.1 + nz * min_dist));
            let resolved = self.push_out_of_enemy_walls(team_of_unit, flipped, radius);
            if !layout.in_wall(resolved.0, resolved.1, radius) {
                return resolved;
            }
        }
        let escape = layout.walk_target(primary);
        if !self.point_in_enemy_wall(team_of_unit, escape, radius) {
            escape
        } else {
            primary
        }
    }
    #[allow(dead_code)]
    pub(super) fn hits_any_wall(&self, team_of_victim: u8, pos: (f32, f32), radius: f32) -> bool {
        (self.time >= DRAFT && (self.layout().in_wall(pos.0, pos.1, radius)
            || self.paths.keep_out(pos, pos) != pos))
            || self.point_in_enemy_wall(team_of_victim, pos, radius)
            || !self.layout().in_bounds(pos)
    }
    pub(super) fn trigger_timber_mason(&mut self, index: usize, events: &mut Vec<Value>) {
        if self.players[index].champ != CRAGBEAVER || !self.players[index].in_play() {
            return;
        }
        let seat = self.players[index].seat;
        let level = self.players[index].level;
        let at = (self.players[index].runner.x, self.players[index].runner.z);
        self.players[index].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
            TAG_PASSIVE, TIMBER_MASON_HASTE_SECONDS, TIMBER_MASON_HASTE));
        if self.players[index].kit.timber_cd <= 0.0 {
            self.players[index].kit.timber_cd = TIMBER_MASON_COOLDOWN;
            let shield = 35.0 + 6.0 * f32::from(level);
            self.add_shield(index, shield, TIMBER_MASON_SHIELD_SECONDS, Some(seat), TAG_PASSIVE);
            events.push(json!({"kind":"crownfall_passive","passive":"timber_mason",
                "seat":seat,"x":at.0,"z":at.1,"shield":shield}));
        }
    }
    pub(super) fn zone_end(&mut self, id: u32, end: (f32, f32)) {
        if let Some(zone) = self.zones.iter_mut().find(|zone| zone.id == id) { zone.end = end; }
    }
    pub(super) fn zone_angle(&mut self, id: u32, angle: f32) {
        if let Some(zone) = self.zones.iter_mut().find(|zone| zone.id == id) { zone.travelled = angle; }
    }
    /// The snow pile or hiding patch a point is inside, if any.
    pub(super) fn pile_at(&self, x: f32, z: f32) -> Option<usize> {
        let brush = self.layout().brush;
        (0..brush.len())
            .find(|&index| point_in_brush(self.map, index, x, z))
            .or_else(|| self.zones.iter().find(|zone| zone.kind == ZoneKind::Thicket
                && (x - zone.x).hypot(z - zone.z) < zone.radius)
                .map(|zone| brush.len() + zone.id as usize))
    }
    pub(super) fn champions_near(&self, team: u8, enemies: bool, at: (f32, f32), radius: f32)
        -> Vec<usize> {
        self.players.iter().enumerate()
            .filter(|(_, p)| (p.team != team) == enemies && p.in_play()
                && (p.runner.x - at.0).hypot(p.runner.z - at.1) < radius)
            .map(|(index, _)| index).collect()
    }
    /// One landing on a circle: every enemy champion, pet and, in the
    /// draft, the sparring bot inside it. Returns the champions it touched.
    pub(super) fn hit_circle(&mut self, owner: usize, slot: u8, at: (f32, f32), radius: f32,
        raw: f32, control: Option<Control>, events: &mut Vec<Value>) -> Vec<usize> {
        let team = self.players[owner].team;
        let mut touched = Vec::new();
        let victims: Vec<usize> = self.players.iter().enumerate()
            .filter(|(idx, p)| p.team != team && p.in_play()
                && self.same_duel_realm(*idx, Some(owner))
                && (p.runner.x - at.0).hypot(p.runner.z - at.1) < radius + champion_gameplay_radius(p.champ))
            .map(|(idx, _)| idx)
            .collect();
        for victim in victims {
            if !self.ability_strike(owner, victim, slot, raw, control, (0.0, 0.0), events).blocked {
                touched.push(victim);
            }
        }
        if self.time < DRAFT {
            let spar = &self.spar[team as usize];
            if (spar.x - at.0).hypot(spar.z - at.1) < radius + 0.55 {
                self.damage_spar_bot(team as usize, raw);
                self.apply_control_spar(owner, control, at, events);
            }
            self.blast_summons(owner, at, radius, raw, control, events);
        } else {
            self.blast_pets(owner, at, radius, raw, control, events);
        }
        self.splash_voodoo_dolls(owner, slot, at, radius, raw, control, &touched, events);
        touched
    }
    /// Evaluates Starweaver's Jelly Orb position & distance traveled at `age` seconds,
    /// mirroring the client's `starweaver_orb_pos` trajectory so contact damage hits on the exact frame!
    pub(super) fn gravity_orb_eval(
        origin: (f32, f32),
        at: (f32, f32),
        age: f32,
        is_whip: bool,
        bulge: f32,
    ) -> ((f32, f32), f32, bool) {
        let (dx, dz) = (at.0 - origin.0, at.1 - origin.1);
        let dist = dx.hypot(dz);
        let curved = is_whip && bulge.abs() > 0.05;
        let path_len = if curved { dist + bulge.abs() * 1.45 } else { dist };
        let flight = (path_len / if curved { 16.0 } else { 14.0 }).clamp(0.20, 0.85);
        if dist <= 0.20 || age >= flight {
            return (at, path_len, true);
        }
        let u = (age / flight).clamp(0.0, 1.0);
        let eased = u * u * (3.0 - 2.0 * u);
        let pos = if curved {
            let (px, pz) = (-dz / dist, dx / dist);
            let ctrl = ((origin.0 + at.0) * 0.5 + px * bulge, (origin.1 + at.1) * 0.5 + pz * bulge);
            let inv = 1.0 - eased;
            (
                origin.0 * inv * inv + ctrl.0 * 2.0 * inv * eased + at.0 * eased * eased,
                origin.1 * inv * inv + ctrl.1 * 2.0 * inv * eased + at.1 * eased * eased,
            )
        } else {
            (origin.0 + dx * eased, origin.1 + dz * eased)
        };
        (pos, path_len * eased, false)
    }

    /// Sweeps Starweaver's Jelly Orb across `[prev_age, cur_age]`, hitting each enemy once
    /// on the exact tick the orb passes through them, with distance-scaled damage (`65%..160%`).
    fn step_gravity_orb_sweep(
        &mut self,
        zone: &mut Zone,
        prev_age: f32,
        cur_age: f32,
        events: &mut Vec<Value>,
    ) {
        let owner = zone.owner;
        let seat = self.players[owner].seat;
        let team = self.players[owner].team;
        let at = (zone.x, zone.z);
        let origin = zone.end;
        let is_whip = zone.superheat_ticks > 0;
        let slot: u8 = if is_whip { 1 } else { 0 };
        let spec = ability_spec(self.players[owner].champ, usize::from(slot));
        let control = if is_whip { None } else { spec.control };
        let (prev_pos, _, _) = Self::gravity_orb_eval(origin, at, prev_age, is_whip, zone.travelled);
        let (cur_pos, traveled, arrived) = Self::gravity_orb_eval(origin, at, cur_age, is_whip, zone.travelled);
        let path_width = if is_whip { 1.65 } else { 1.55 };
        let hit_now = |pt: (f32, f32)| -> bool {
            gap_to_segment(prev_pos, cur_pos, pt) < path_width
                || (arrived && (pt.0 - at.0).hypot(pt.1 - at.1) < zone.radius)
        };
        let mult = 0.65 + 0.95 * (traveled / 12.0).clamp(0.0, 1.0);
        let scaled_raw = zone.raw * mult;
        let playing = self.time >= DRAFT;
        let mut hits = 0usize;
        let mut touched = Vec::new();
        for vi in 0..self.players.len() {
            if zone.done.contains(&(vi as u8)) {
                continue;
            }
            let p = &self.players[vi];
            if p.team == team || !p.in_play() {
                continue;
            }
            let vpos = (p.runner.x, p.runner.z);
            if !hit_now(vpos) {
                continue;
            }
            zone.done.push(vi as u8);
            if is_whip && !self.players[vi].effects.untouchable() {
                let (ox, oz) = (at.0 - vpos.0, at.1 - vpos.1);
                let gap = ox.hypot(oz);
                if gap > 0.55 {
                    let pull = 1.65f32.min(gap - 0.45);
                    let (ux, uz) = (ox / gap, oz / gap);
                    let mut cur = vpos;
                    let steps = (pull / 0.25).ceil().max(1.0) as usize;
                    for step in 1..=steps {
                        let gone = pull * step as f32 / steps as f32;
                        let next = (vpos.0 + ux * gone, vpos.1 + uz * gone);
                        if playing && (self.layout().in_wall(next.0, next.1, 0.45)
                            || !self.layout().in_bounds(next)) {
                            break;
                        }
                        cur = if playing { self.paths.keep_out(next, cur) } else { next };
                    }
                    self.players[vi].runner.x = cur.0;
                    self.players[vi].runner.z = cur.1;
                }
            }
            let res = self.ability_strike(owner, vi, slot, scaled_raw, control, (0.0, 0.0), events);
            if !res.blocked {
                hits += 1;
                touched.push(vi);
                if is_whip {
                    self.players[vi].effects.apply(Effect::new(
                        EffectKind::Shred, Some(seat), 1, 3.5, 14.0,
                    ));
                }
            }
        }
        if self.time < DRAFT {
            if !zone.done.contains(&250) {
                let sp = &self.spar[team as usize];
                let spos = (sp.x, sp.z);
                if hit_now(spos) {
                    zone.done.push(250);
                    if is_whip {
                        let (ox, oz) = (at.0 - spos.0, at.1 - spos.1);
                        let gap = ox.hypot(oz);
                        if gap > 0.55 {
                            let pull = 1.65f32.min(gap - 0.45);
                            let drag_secs = 0.20;
                            self.knock_spar(owner, (ox / gap) * pull / drag_secs,
                                (oz / gap) * pull / drag_secs, drag_secs);
                        }
                    }
                    self.damage_spar_bot(team as usize, scaled_raw);
                    self.apply_control_spar(owner, control, cur_pos, events);
                }
            }
            if arrived && !zone.done.contains(&251) {
                zone.done.push(251);
                self.blast_summons(owner, at, zone.radius, scaled_raw, control, events);
            }
        } else {
            for minion in 0..self.minions.len() {
                let m = &self.minions[minion];
                if m.team != team && m.hp > 0.0 && !zone.done_pets.contains(&m.id) && hit_now((m.x, m.z)) {
                    let mid = m.id;
                    zone.done_pets.push(mid);
                    if !self.damage_pet(minion, scaled_raw, Some(owner), events) {
                        self.control_pet(minion, control);
                    }
                }
            }
        }
        if hits > 0 {
            self.astral_echo(owner, hits, events);
        }
        if arrived {
            zone.hits = 1;
            self.splash_voodoo_dolls(owner, slot, at, zone.radius, scaled_raw, control, &touched, events);
            if !is_whip {
                events.push(json!({"kind":"pet_arena_blast","seat":seat,
                    "champ":self.players[owner].champ,"slot":0,
                    "zone":"gravity_orb","x":at.0,"z":at.1,"radius":zone.radius}));
            }
        }
    }

    fn zone_lands(&mut self, zone: &mut Zone, catalysts: &mut Vec<(usize, f32, (f32, f32))>,
        events: &mut Vec<Value>) {
        let at = (zone.x, zone.z);
        let owner = zone.owner;
        let spec = ability_spec(self.players[owner].champ, usize::from(zone.kind.slot()));
        let seat = self.players[owner].seat;
        let team = self.players[owner].team;
        if matches!(zone.kind, ZoneKind::Freeze | ZoneKind::Cinderfall | ZoneKind::WildBloom
            | ZoneKind::NetCast | ZoneKind::ArcStorm | ZoneKind::Moonbeam
            | ZoneKind::SolsticeBloom | ZoneKind::Barrage
            | ZoneKind::Supernova | ZoneKind::CatalystSpark | ZoneKind::CrucibleSlam
            | ZoneKind::GlacierFortress | ZoneKind::CavitationBubble | ZoneKind::WildHive
            | ZoneKind::AmberDeluge | ZoneKind::EclipseNova | ZoneKind::WaterPuddle
            | ZoneKind::TempestBeacon | ZoneKind::SiegeShell | ZoneKind::PaintBomb
            | ZoneKind::PaintCanvas | ZoneKind::ScrapMortar) {
            let owner_champ = self.players[owner].champ;
            let blast_slot = if zone.kind == ZoneKind::NetCast {
                match owner_champ {
                    CLOCKOWL | LOOMMOTH => 1,
                    SOOTBARREL if zone.superheat_ticks == 0 => 1,
                    RIMEBULL => 2,
                    _ => zone.kind.slot(),
                }
            } else {
                zone.kind.slot()
            };
            events.push(json!({"kind":"pet_arena_blast","seat":seat,
                "champ":owner_champ,"slot":blast_slot,
                "zone":zone.kind.code(),"x":at.0,"z":at.1,"radius":zone.radius}));
        }
        match zone.kind {
            ZoneKind::Freeze => {
                self.hit_circle(owner, 1, at, zone.radius, zone.raw, spec.control, events);
            }
            ZoneKind::ScrapMortar => {
                // Scrapclaw Q (Shoulder Mortar): heavy scrap canister splash, slow, -12 Armor shred, + drops collectible Scrap!
                for victim in self.champions_near(team, true, at, zone.radius + 0.45) {
                    let landed = self.ability_strike(owner, victim, 0, zone.raw, spec.control, (0.0, 0.0), events);
                    if !landed.blocked && !landed.killed {
                        self.players[victim].effects.apply(Effect::new(
                            EffectKind::Shred, Some(seat), 0, 3.0, 12.0,
                        ));
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) <= zone.radius + 0.55 {
                        self.damage_spar_bot(team as usize, zone.raw);
                        self.slow_spar(owner, 1.75);
                    }
                } else {
                    self.blast_pets(owner, at, zone.radius, zone.raw, spec.control, events);
                }
                self.spawn_scrap_pile(owner, at);
            }
            ZoneKind::CrucibleSlam => {
                let playing = self.time >= DRAFT;
                for victim in self.champions_near(team, true, at, zone.radius + 0.45) {
                    if !self.players[victim].effects.untouchable() {
                        let vpos = (self.players[victim].runner.x, self.players[victim].runner.z);
                        let (ox, oz) = (at.0 - vpos.0, at.1 - vpos.1);
                        let gap = ox.hypot(oz);
                        if gap > 1.35 {
                            let pull = 2.2f32.min(gap - 1.30);
                            let (px, pz) = (ox / gap, oz / gap);
                            let mut pulled = vpos;
                            let steps = (pull / 0.2).ceil().max(1.0) as usize;
                            for step in 1..=steps {
                                let gone = pull * step as f32 / steps as f32;
                                let next = (vpos.0 + px * gone, vpos.1 + pz * gone);
                                if playing && (self.layout().in_wall(next.0, next.1, 0.45)
                                    || !self.layout().in_bounds(next)) {
                                    break;
                                }
                                pulled = if playing { self.paths.keep_out(next, pulled) } else { next };
                            }
                            self.players[victim].runner.x = pulled.0;
                            self.players[victim].runner.z = pulled.1;
                        }
                    }
                    self.ability_strike(owner, victim, 3, zone.raw, spec.control, (0.0, 0.0), events);
                }
                if self.time < DRAFT {
                    let (sx, sz) = (self.spar[team as usize].x, self.spar[team as usize].z);
                    if (sx - at.0).hypot(sz - at.1) < zone.radius {
                        let (ox, oz) = (at.0 - sx, at.1 - sz);
                        let gap = ox.hypot(oz);
                        if gap > 1.35 {
                            let pull = 2.2f32.min(gap - 1.30);
                            let secs = 0.22;
                            self.knock_spar(owner, ox / gap * pull / secs, oz / gap * pull / secs, secs);
                        }
                        self.damage_spar_bot(team as usize, zone.raw);
                        self.apply_control_spar(owner, spec.control, at, events);
                    }
                } else {
                    self.blast_pets(owner, at, zone.radius, zone.raw, spec.control, events);
                }
            }
            ZoneKind::Cinderfall => {
                for victim in self.champions_near(team, true, at, zone.radius) {
                    let p = &self.players[victim];
                    let core = (p.runner.x - at.0).hypot(p.runner.z - at.1) < CINDERFALL_CORE;
                    let tindered = p.effects.find(EffectKind::Mark, Some(seat), TAG_KINDLING)
                        .is_some();
                    let raw = zone.raw * if core || tindered { 1.0 + CINDERFALL_CORE_SHARE } else { 1.0 };
                    self.ability_strike(owner, victim, 3, raw, None, (0.0, 0.0), events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                        self.damage_spar_bot(team as usize, zone.raw);
                        self.burn_spar(owner, 2.5);
                        self.kindle_spar(owner, KINDLING_SECONDS);
                    }
                } else {
                    self.blast_pets(owner, at, zone.radius, zone.raw, None, events);
                }
            }
            ZoneKind::SiegeShell => {
                // Flintfinch Perched Q: heavy Physical + up to +40% missing-HP execute + 15 Armor shred + 2-bounce shrapnel!
                let mut primary_victim: Option<usize> = None;
                for victim in self.champions_near(team, true, at, zone.radius + 0.45) {
                    if primary_victim.is_none() { primary_victim = Some(victim); }
                    let max_hp = self.players[victim].stats().health.max(1.0);
                    let missing = (1.0 - self.players[victim].hp / max_hp).clamp(0.0, 1.0);
                    let raw = zone.raw * (1.0 + 0.40 * missing);
                    let landed = self.ability_strike(owner, victim, 0, raw, None, (0.0, 0.0), events);
                    if !landed.blocked && !landed.killed {
                        self.players[victim].effects.apply(Effect::new(
                            EffectKind::Shred, Some(seat), 0, 4.0, SIEGE_SHELL_SHRED,
                        ));
                    }
                }
                // Shrapnel bounce to up to 2 nearby enemies within 3.6u of impact.
                let bounce_raw = zone.raw * RICOCHET_SHARE;
                let mut bounces = 0usize;
                for extra in self.champions_near(team, true, at, zone.radius + 3.6) {
                    if Some(extra) == primary_victim || bounces >= 2 { continue; }
                    if (self.players[extra].runner.x - at.0).hypot(self.players[extra].runner.z - at.1) <= zone.radius + 0.45 {
                        continue;
                    }
                    bounces += 1;
                    self.ability_strike(owner, extra, 0, bounce_raw, None, (0.0, 0.0), events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius + 0.55 {
                        let missing = (1.0 - spar.hp / 1000.0).clamp(0.0, 1.0);
                        self.damage_spar_bot(team as usize, zone.raw * (1.0 + 0.40 * missing));
                    }
                } else {
                    self.blast_pets(owner, at, zone.radius, zone.raw, None, events);
                }
            }
            ZoneKind::PaintBomb => {
                // Prismink W: Magenta Splatter -> roots 0.85s, coats Magenta (2), triggers Color-Mix, leaves Magenta PaintPool!
                let struck = self.hit_circle(owner, 1, at, zone.radius, zone.raw, spec.control, events);
                for victim in struck {
                    self.apply_paint(owner, victim, 2, events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius + 0.55 {
                        self.apply_paint_spar(owner, 2, events);
                    }
                }
                let pool_secs = spec.seconds_at(1, zone.rank);
                let pid = self.add_zone(owner, ZoneKind::PaintPool, at, PAINT_POOL_RADIUS, 0.0, pool_secs, 0.0);
                if let Some(pz) = self.zones.iter_mut().find(|z| z.id == pid) {
                    pz.superheat_ticks = 2; // Magenta pool
                }
            }
            ZoneKind::PaintCanvas => {
                // Prismink R: Masterpiece Canvas -> heavy impact + 1.5s Root + Gold/Cyan Color-Mix!
                let struck = self.hit_circle(owner, 3, at, zone.radius, zone.raw, spec.control, events);
                for victim in struck {
                    self.apply_paint(owner, victim, 3, events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius + 0.55 {
                        self.apply_paint_spar(owner, 3, events);
                    }
                }
                zone.superheat_ticks = 1; // Starts cycling colors on subsequent 1.0s pulses
            }
            ZoneKind::WildBloom => {
                self.hit_circle(owner, 3, at, zone.radius, zone.raw, spec.control, events);
                let seconds = spec.seconds_at(3, zone.rank);
                self.add_zone(owner, ZoneKind::Thicket, at, zone.radius, 0.0, seconds, 0.0);
                let w_spec = ability_spec(9, 1);
                let w_rank = self.players[owner].ranks[1].max(1);
                let w_dmg = w_spec.damage_at(1, w_rank, &self.players[owner].stats());
                if self.seed_traps.iter().filter(|trap| trap.owner == owner).count() >= POD_LIMIT {
                    if let Some(oldest) = self.seed_traps.iter().position(|trap| trap.owner == owner) {
                        self.seed_traps.remove(oldest);
                    }
                }
                self.seed_traps.push(Trap { owner, champ: 9, damage: w_dmg, x: at.0, z: at.1,
                    arm: 0.0, remaining: w_spec.seconds_at(1, w_rank), scale: 1.0 });
            }
            ZoneKind::NetCast => {
                let owner_champ = self.players[owner].champ;
                match owner_champ {
                    ECHOJAY => {
                        let mut trimmed = false;
                        for victim in self.champions_near(team, true, at, zone.radius + 0.45) {
                            let echoed = !self.players[victim].effects.untouchable()
                                && self.players[victim].effects.remove_from(EffectKind::Mark, Some(seat), TAG_ECHO);
                            let raw = if echoed { zone.raw * 1.25 } else { zone.raw };
                            let landed = self.ability_strike(owner, victim, 3, raw, spec.control, (0.0, 0.0), events);
                            if echoed && !landed.blocked {
                                trimmed = true;
                                self.pop(owner, victim, "echo", raw - zone.raw, events);
                            }
                        }
                        if trimmed {
                            self.players[owner].cooldown[0] = (self.players[owner].cooldown[0] - 2.0).max(0.0);
                        }
                        if self.time < DRAFT {
                            let spar = &self.spar[team as usize];
                            if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                                self.damage_spar_bot(team as usize, zone.raw);
                            }
                        } else {
                            self.blast_pets(owner, at, zone.radius, zone.raw, spec.control, events);
                        }
                        // Encore second blast from SoundMirror (superheat_ticks == 0 prevents recursion).
                        if zone.superheat_ticks == 0 {
                            let echo_at = self.players[owner].kit.mirror_pos
                                .unwrap_or((self.players[owner].runner.x, self.players[owner].runner.z));
                            let id = self.add_zone(owner, ZoneKind::NetCast, echo_at, zone.radius * 0.85,
                                0.45, 0.0, zone.raw * 0.60);
                            if let Some(z) = self.zones.iter_mut().find(|z| z.id == id) {
                                z.superheat_ticks = 1;
                            }
                        }
                    }
                    SOOTBARREL => {
                        let slot: u8 = if zone.superheat_ticks > 0 { 3 } else { 1 };
                        let w_spec = ability_spec(SOOTBARREL, 1);
                        let r_spec = ability_spec(SOOTBARREL, usize::from(slot));
                        // Mimicked W (slot 3) is an empowered Spark Capsule and must keep W's stun.
                        let control = w_spec.control;
                        for victim in self.champions_near(team, true, at, zone.radius + 0.45) {
                            let acid = !self.players[victim].effects.untouchable()
                                && self.players[victim].effects.remove_from(EffectKind::Mark, Some(seat), TAG_ACID);
                            let raw = if acid { zone.raw * 1.35 } else { zone.raw };
                            let landed = self.ability_strike(owner, victim, slot, raw, control, (0.0, 0.0), events);
                            if acid && !landed.blocked {
                                self.pop(owner, victim, "acid", raw - zone.raw, events);
                            }
                            if slot == 3 && !landed.blocked && !landed.killed {
                                self.mark(owner, victim, TAG_ACID, 4.0, 0.0, "acid", events);
                            }
                        }
                        if self.time < DRAFT {
                            let spar = &self.spar[team as usize];
                            if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                                self.damage_spar_bot(team as usize, zone.raw);
                                self.stun_spar(owner, w_spec.stun_seconds(), events);
                            }
                        } else {
                            self.blast_pets(owner, at, zone.radius, zone.raw, control, events);
                        }
                        self.detonate_acid_globs(owner, at, zone.radius + 1.2, zone.raw * 0.35, events);
                        if slot == 3 {
                            let secs = r_spec.seconds_at(3, zone.rank);
                            self.add_active_zone(owner, ZoneKind::AcidGlob, at, zone.radius, secs, zone.raw * 0.35);
                        }
                    }
                    GOSSAMER => {
                        let w_spec = ability_spec(GOSSAMER, 1);
                        for victim in self.champions_near(team, true, at, zone.radius + 0.45) {
                            let glued = !self.players[victim].effects.untouchable()
                                && self.players[victim].effects.find(EffectKind::Mark, Some(seat), TAG_GLUE).is_some();
                            let control = w_spec.control.map(|mut c| {
                                if glued { c.seconds += 0.5; }
                                c
                            });
                            let raw = if glued { zone.raw * 1.20 } else { zone.raw };
                            self.ability_strike(owner, victim, 1, raw, control, (0.0, 0.0), events);
                        }
                        if self.time < DRAFT {
                            let spar = &self.spar[team as usize];
                            if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                                self.damage_spar_bot(team as usize, zone.raw);
                                self.root_spar(owner, 1.3);
                            }
                        } else {
                            self.blast_pets(owner, at, zone.radius, zone.raw, w_spec.control, events);
                        }
                        let (fx, fz) = direction(self.players[owner].facing);
                        let (px, pz) = (-fz, fx);
                        self.spawn_wall(owner, (at.0 - px * 2.0, at.1 - pz * 2.0),
                            (at.0 + px * 2.0, at.1 + pz * 2.0), 3.0);
                    }
                    CLOCKOWL => {
                        let w_spec = ability_spec(CLOCKOWL, 1);
                        let primed = self.players[owner].kit.silent_primed;
                        self.players[owner].kit.silent_primed = false;
                        let dur = w_spec.seconds_at(1, zone.rank) + if primed { 1.0 } else { 0.0 };
                        let raw = if primed { zone.raw * 1.15 } else { zone.raw };
                        for victim in self.hit_circle(owner, 1, at, zone.radius, raw, w_spec.control, events) {
                            self.mark(owner, victim, TAG_HOURGLASS, dur, zone.raw * 0.40, "hourglass", events);
                        }
                    }
                    PEBBLEPOP => {
                        let touched = self.hit_circle(owner, 3, at, zone.radius, zone.raw, spec.control, events);
                        if !touched.is_empty() || self.time < DRAFT {
                            let p = &mut self.players[owner];
                            p.cooldown[0] *= 0.50;
                            p.cooldown[1] *= 0.50;
                        }
                    }
                    QUIRKYBILL => {
                        for victim in self.champions_near(team, true, at, zone.radius + 0.45) {
                            let venomed = !self.players[victim].effects.untouchable()
                                && self.players[victim].effects.remove_from(EffectKind::Mark, Some(seat), TAG_VENOM);
                            let raw = if venomed { zone.raw * 1.30 } else { zone.raw };
                            let landed = self.ability_strike(owner, victim, 3, raw, spec.control, (0.0, 0.0), events);
                            if !landed.blocked {
                                self.players[victim].effects.apply(Effect::new(EffectKind::Reveal, Some(seat),
                                    3, 3.5, 0.0));
                                self.apply_control(victim, Some(owner), 3, Control {
                                    kind: EffectKind::Slow, seconds: 2.0, strength: 0.35,
                                }, (0.0, 0.0), events);
                                if venomed {
                                    self.pop(owner, victim, "venom", raw - zone.raw, events);
                                }
                            }
                        }
                        if self.time < DRAFT {
                            let spar = &self.spar[team as usize];
                            if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                                self.damage_spar_bot(team as usize, zone.raw);
                                self.stun_spar(owner, spec.stun_seconds(), events);
                            }
                        } else {
                            self.blast_pets(owner, at, zone.radius, zone.raw, spec.control, events);
                        }
                    }
                    RIMEBULL => {
                        let e_spec = ability_spec(RIMEBULL, 2);
                        for victim in self.hit_circle(owner, 2, at, zone.radius, zone.raw, e_spec.control, events) {
                            if self.players[victim].in_play() {
                                self.players[victim].effects.apply(Effect::new(EffectKind::Shred,
                                    Some(seat), 2, 3.5, 15.0));
                            }
                        }
                    }
                    LOOMMOTH => {
                        let w_spec = ability_spec(LOOMMOTH, 1);
                        self.hit_circle(owner, 1, at, zone.radius, zone.raw, w_spec.control, events);
                    }
                    _ => {
                        let control = spec.control.map(|control| Control {
                            seconds: spec.seconds_at(3, zone.rank), ..control });
                        let hit_list = self.hit_circle(owner, 3, at, zone.radius, zone.raw, control, events);
                        for &victim in &hit_list {
                            self.players[victim].effects.apply(Effect::new(EffectKind::Reveal, Some(seat),
                                3, NET_REVEAL, 0.0));
                        }
                        // Hookbill R (Soul Voodoo Effigy): rip a glowing 4.5s Voodoo Doll out of the caught foe;
                        // 55% of all damage and CC dealt to the doll transfers straight to the real target!
                        if owner_champ == HOOKBILL {
                            self.zones.retain(|z| !(z.owner == owner && z.kind == ZoneKind::VoodooDoll));
                            if let Some(&first_victim) = hit_list.first() {
                                let vpos = (self.players[first_victim].runner.x, self.players[first_victim].runner.z);
                                let did = self.add_active_zone(owner, ZoneKind::VoodooDoll, vpos, 1.6, 4.5, 0.0);
                                if let Some(dz) = self.zones.iter_mut().find(|z| z.id == did) {
                                    dz.linked_champ = Some(first_victim);
                                }
                            } else if self.time < DRAFT {
                                let spar = (self.spar[team as usize].x, self.spar[team as usize].z);
                                let pos = if (spar.0 - at.0).hypot(spar.1 - at.1) <= zone.radius + 1.0 { spar } else { at };
                                let did = self.add_active_zone(owner, ZoneKind::VoodooDoll, pos, 1.6, 4.5, 0.0);
                                if let Some(dz) = self.zones.iter_mut().find(|z| z.id == did) {
                                    dz.linked_spar = true;
                                }
                            }
                        }
                    }
                }
            }
            ZoneKind::ArcStorm => {
                for victim in self.champions_near(team, true, at, zone.radius) {
                    if let Some(control) = spec.control {
                        if self.apply_control(victim, Some(owner), 3, control, (0.0, 0.0), events)
                            .is_some() {
                            self.rune_mark(owner, victim, events);
                        }
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) <= zone.radius + 0.5 {
                        self.spar[team as usize].rune_mark = 3.5;
                        self.apply_control_spar(owner, spec.control, at, events);
                    }
                }
            }
            ZoneKind::Sunbell => {
                self.sunbell_pulse(zone);
            }
            ZoneKind::Moonbeam => {
                let caster_stats = self.players[owner].stats();
                let detonated = self.champions_near(team, true, at, zone.radius).into_iter()
                    .filter(|&victim| self.players[victim].effects.remove_from(
                        EffectKind::Mark, Some(seat), TAG_LUMINOUS))
                    .collect::<Vec<_>>();
                let bonus = 55.0 + 0.40 * caster_stats.spell;
                for &victim in &detonated {
                    self.passive_hit(owner, victim, bonus, DamageType::Magic, events);
                    self.pop(owner, victim, "luminous", bonus, events);
                }
                self.hit_circle(owner, 2, at, zone.radius, zone.raw, None, events);
                for victim in detonated {
                    self.players[victim].effects.remove_from(EffectKind::Mark, Some(seat),
                        TAG_LUMINOUS);
                }
            }
            ZoneKind::SolsticeBloom => {
                self.hit_circle(owner, 3, at, zone.radius, zone.raw, spec.control, events);
                let heal = spec.heal_at(3, zone.rank, &self.players[owner].stats());
                for ally in self.champions_near(team, false, at, zone.radius) {
                    let e = &mut self.players[ally].effects;
                    e.remove(EffectKind::Slow);
                    e.remove(EffectKind::Root);
                    e.remove(EffectKind::Silence);
                    e.remove(EffectKind::Taunt);
                    let healed = self.kit_heal(owner, ally, heal, events);
                    let target = &self.players[ally];
                    events.push(json!({"kind":"pet_arena_support","seat":seat,
                        "target":target.seat,"effect":"mend","healed":healed,"shielded":0.0,
                        "x":target.runner.x,"z":target.runner.z}));
                }
            }
            ZoneKind::BrambleFault => {}
            ZoneKind::MagmaPool => {
                self.hit_circle(owner, 0, at, zone.radius, zone.raw, spec.control, events);
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                        self.burn_spar(owner, 2.5);
                    }
                }
            }
            ZoneKind::Caldera => {
                zone.done.push(0);
                self.hit_circle(owner, 3, at, 2.6, zone.raw, spec.control, events);
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < 2.6 {
                        self.burn_spar(owner, 2.5);
                    }
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,
                    "champ":CINDERCLAW,"slot":3,"zone":"caldera","x":at.0,"z":at.1,
                    "radius":2.6}));
            }
            ZoneKind::GravityOrb => {
                // Starweaver's Jelly Orb glides smoothly from `zone.end` -> `at` and applies
                // damage progressively in `zone_step` at the exact tick it touches each enemy!
                // Only trigger immediate arrival here when cast point-blank right on top of the orb.
                let origin = zone.end;
                let dist = (at.0 - origin.0).hypot(at.1 - origin.1);
                if dist <= 0.25 {
                    self.step_gravity_orb_sweep(zone, 0.0, 1.0, events);
                }
            }
            ZoneKind::Barrage => {
                let slot = zone.kind.slot();
                let mut control = spec.control;
                if zone.superheat_ticks > 0 {
                    if let Some(c) = &mut control {
                        c.strength = 0.40;
                    }
                }
                self.hit_circle(owner, slot, at, zone.radius, zone.raw, control, events);
            }
            ZoneKind::Supernova => {
                // Starweaver R (Abyssal Bloom): grabs every enemy within 4.6u of the Jelly Orb
                // for 2.4 s, immediately resets Q & W cooldowns, and lets Aurelia sling them
                // around with Q & W for magic damage scaled by distance dragged!
                let grab_raw = zone.raw * 0.40;
                let grab_ctrl = Some(Control {
                    kind: EffectKind::Stun,
                    seconds: 0.45,
                    strength: 0.0,
                });
                let touched = self.hit_circle(owner, 3, at, zone.radius, grab_raw, grab_ctrl, events);
                self.astral_echo(owner, touched.len(), events);
                // Ensure Aurelia has a live GravityOrb anchored at `at` to swing victims with.
                if !self.zones.iter().any(|z| z.owner == owner && z.kind == ZoneKind::GravityOrb) {
                    let q_spec = ability_spec(STARWEAVER, 0);
                    let id = self.add_zone(owner, ZoneKind::GravityOrb, at, q_spec.shape.radius(), 0.0,
                        q_spec.seconds_at(0, 1), 0.0);
                    self.zone_end(id, at);
                    if let Some(z) = self.zones.iter_mut().find(|z| z.id == id) {
                        z.hits = 1;
                    }
                    self.players[owner].kit.gravity_orb_pos = Some(at);
                }
                let mut grabbed_spar = false;
                if self.time < DRAFT {
                    let sp = &self.spar[team as usize];
                    if (sp.x - at.0).hypot(sp.z - at.1) <= zone.radius + 0.65 {
                        grabbed_spar = true;
                    }
                }
                let victims: Vec<usize> = touched.into_iter()
                    .filter(|&vi| self.players[vi].in_play() && !self.players[vi].effects.untouchable())
                    .collect();
                // Immediately reset Q and W cooldowns so Aurelia can swing grabbed foes right away!
                self.players[owner].cooldown[0] = 0.0;
                self.players[owner].cooldown[1] = 0.0;
                let kit = &mut self.players[owner].kit;
                kit.abyssal_grab_left = 2.4;
                kit.abyssal_grab_rank = zone.rank.max(1);
                kit.abyssal_grab_victims = victims;
                kit.abyssal_grab_spar = grabbed_spar;
                kit.abyssal_grab_pos = at;
                kit.abyssal_grab_dist = 0.0;
                kit.abyssal_grab_ticked_dist = 0.0;
            }
            ZoneKind::Tailwind => {
                for ally in self.champions_near(team, false, at, zone.radius + 0.35) {
                    let e = &mut self.players[ally].effects;
                    e.apply(Effect::new(EffectKind::Haste, Some(seat), 1, 0.75, 0.42));
                    e.apply(Effect::new(EffectKind::Rallied, Some(seat), 1, 0.75, 0.25));
                }
            }
            ZoneKind::AcidPool => {
                for victim in self.hit_circle(owner, 0, at, zone.radius, zone.raw, None, events) {
                    self.players[victim].effects.apply(Effect::new(EffectKind::Shred, Some(seat),
                        0, 1.5, 9.0));
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                        self.burn_spar(owner, 2.5);
                    }
                }
            }
            ZoneKind::SmokeCloud => {
                for victim in self.hit_circle(owner, 1, at, zone.radius, zone.raw, spec.control,
                    events) {
                    self.players[victim].effects.apply(Effect::new(EffectKind::Blunted, Some(seat),
                        1, 0.8, 0.30));
                }
                for ally in self.champions_near(team, false, at, zone.radius) {
                    self.players[ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                        1, 0.8, 0.18));
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                        self.slow_spar(owner, 0.8);
                        self.blunt_spar(owner, 0.8);
                    }
                }
            }
            ZoneKind::CatalystSpark => {
                self.hit_circle(owner, 2, at, zone.radius, zone.raw, None, events);
                catalysts.push((owner, zone.raw, at));
            }
            ZoneKind::AuroraVeil => {
                self.aurora_veil_step(zone, &spec, events);
            }
            ZoneKind::NorthernLights => {
                for ally in self.champions_near(team, false, at, zone.radius) {
                    self.players[ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                        3, 0.6, 0.22));
                }
            }
            ZoneKind::GlacierFortress => {
                let playing = self.time >= DRAFT;
                for victim in self.champions_near(team, true, at, zone.radius + 0.45) {
                    if !self.players[victim].effects.untouchable() {
                        let vpos = (self.players[victim].runner.x, self.players[victim].runner.z);
                        let (ox, oz) = (at.0 - vpos.0, at.1 - vpos.1);
                        let gap = ox.hypot(oz);
                        if gap > 0.5 {
                            let pull = 1.6f32.min(gap - 0.45);
                            let (px, pz) = (ox / gap, oz / gap);
                            let mut pulled = vpos;
                            let steps = (pull / 0.2).ceil().max(1.0) as usize;
                            for step in 1..=steps {
                                let gone = pull * step as f32 / steps as f32;
                                let next = (vpos.0 + px * gone, vpos.1 + pz * gone);
                                if playing && (self.layout().in_wall(next.0, next.1, 0.45)
                                    || !self.layout().in_bounds(next)) {
                                    break;
                                }
                                pulled = if playing { self.paths.keep_out(next, pulled) } else { next };
                            }
                            self.players[victim].runner.x = pulled.0;
                            self.players[victim].runner.z = pulled.1;
                        }
                    }
                    self.ability_strike(owner, victim, 3, zone.raw, spec.control, (0.0, 0.0), events);
                }
                if self.time < DRAFT {
                    let (sx, sz) = (self.spar[team as usize].x, self.spar[team as usize].z);
                    if (sx - at.0).hypot(sz - at.1) < zone.radius {
                        let (ox, oz) = (at.0 - sx, at.1 - sz);
                        let gap = ox.hypot(oz);
                        if gap > 0.5 {
                            let pull = 1.6f32.min(gap - 0.45);
                            let secs = 0.22;
                            self.knock_spar(owner, ox / gap * pull / secs, oz / gap * pull / secs, secs);
                        }
                        self.damage_spar_bot(team as usize, zone.raw);
                        self.apply_control_spar(owner, spec.control, at, events);
                    }
                } else {
                    self.blast_pets(owner, at, zone.radius, zone.raw, spec.control, events);
                }
                let (fx, fz) = if zone.end.0.hypot(zone.end.1) > 0.01 {
                    zone.end
                } else {
                    direction(self.players[owner].facing)
                };
                let (rx, rz) = (-fz, fx);
                let r = 3.2;
                let back_l = (at.0 + fx * r - rx * r, at.1 + fz * r - rz * r);
                let back_r = (at.0 + fx * r + rx * r, at.1 + fz * r + rz * r);
                let front_l = (at.0 - fx * 1.2 - rx * r, at.1 - fz * 1.2 - rz * r);
                let front_r = (at.0 - fx * 1.2 + rx * r, at.1 - fz * 1.2 + rz * r);
                let wall_secs = spec.seconds_at(3, zone.rank);
                self.spawn_wall(owner, back_l, back_r, wall_secs);
                self.spawn_wall(owner, front_l, back_l, wall_secs);
                self.spawn_wall(owner, front_r, back_r, wall_secs);
                self.trigger_timber_mason(owner, events);
                self.players[owner].cooldown[0] = 0.0;
            }
            ZoneKind::WinterStorm => {
                self.winter_storm_pulse(zone, events);
            }
            ZoneKind::OrbitingStars => {
                self.orbiting_stars_step(zone, 0.0, events);
            }
            ZoneKind::BoilerTrail => {
                self.hit_circle(owner, 3, at, zone.radius, zone.raw * 0.25, spec.control, events);
            }
            ZoneKind::CavitationBubble => {
                let level = self.players[owner].level;
                let atk = self.players[owner].stats().attack;
                let burst = if zone.raw > 0.0 { zone.raw } else { 29.0 + 6.0 * f32::from(level) + 0.36 * atk };
                self.hit_circle(owner, 2, at, zone.radius, burst, None, events);
                events.push(json!({"kind":"crownfall_passive","passive":"cavitation_pop",
                    "seat":seat,"x":at.0,"z":at.1,"radius":zone.radius}));
            }
            ZoneKind::WildHive => {
                self.hit_circle(owner, 2, at, zone.radius, zone.raw, spec.control, events);
            }
            ZoneKind::SoundMirror => {
                self.players[owner].kit.mirror_pos = Some(at);
            }
            ZoneKind::WebCanopy => {
                for victim in self.champions_near(team, true, at, zone.radius) {
                    self.apply_control(victim, Some(owner), 3, Control {
                        kind: EffectKind::Slow, seconds: 0.8, strength: 0.35,
                    }, (0.0, 0.0), events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                        self.slow_spar(owner, 0.8);
                    }
                }
            }
            ZoneKind::AcidGlob => {
                for victim in self.hit_circle(owner, 0, at, zone.radius, zone.raw * 0.30, None, events) {
                    self.players[victim].effects.apply(Effect::new(EffectKind::Shred, Some(seat), 0, 2.0, 12.0));
                    self.mark(owner, victim, TAG_ACID, 4.0, 0.0, "acid", events);
                }
            }
            ZoneKind::AmberDeluge => {
                for victim in self.hit_circle(owner, 3, at, zone.radius, zone.raw, spec.control, events) {
                    self.mark(owner, victim, TAG_GLUE, 4.0, 0.0, "glue", events);
                }
            }
            ZoneKind::EclipseNova => {
                for victim in self.hit_circle(owner, 3, at, zone.radius, zone.raw, spec.control, events) {
                    self.apply_control(victim, Some(owner), 3, Control {
                        kind: EffectKind::Silence, seconds: 0.8, strength: 0.0,
                    }, (0.0, 0.0), events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                        self.silence_spar(owner, 0.8);
                    }
                }
                zone.left = 3.0;
                zone.total = 3.0;
            }
            ZoneKind::MidnightToll => {
                for victim in self.champions_near(team, true, at, zone.radius) {
                    self.apply_control(victim, Some(owner), 3, Control {
                        kind: EffectKind::Slow, seconds: 0.8, strength: 0.45,
                    }, (0.0, 0.0), events);
                    if !self.players[victim].effects.untouchable() {
                        self.mark(owner, victim, TAG_HOURGLASS, 3.5, zone.raw * 0.25, "hourglass", events);
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                        self.slow_spar(owner, 0.8);
                    }
                }
            }
            ZoneKind::BallLightning => {
                self.strike_gigavolt_skyfall(owner, at, zone.radius, zone.raw, true, events);
            }
            ZoneKind::WaterPuddle => {
                self.hit_circle(owner, 1, at, zone.radius, zone.raw, spec.control, events);
            }
            ZoneKind::DustBath => {
                self.dust_bath_pulse(zone, events);
            }
            ZoneKind::PlushStorm => {
                self.plush_storm_pulse(zone, &spec, events);
            }
            ZoneKind::TempestBeacon => {
                self.hit_circle(owner, 1, at, zone.radius, zone.raw * 0.50, None, events);
            }
            _ => {}
        }
    }
    /// Starweaver W: 4 glowing star-balls orbit around Starweaver, damaging & shredding enemy champions and pets on contact.
    fn orbiting_stars_step(&mut self, zone: &mut Zone, dt: f32, events: &mut Vec<Value>) {
        const HIT_RADIUS: f32 = 0.95;
        const PER_TARGET_CD: f32 = 0.35;
        let owner = zone.owner;
        if self.players[owner].respawn > 0.0 || self.players[owner].busy {
            zone.left = 0.0;
            return;
        }
        let center = self.players[owner]
            .kit
            .gravity_orb_pos
            .unwrap_or((self.players[owner].runner.x, self.players[owner].runner.z));
        zone.x = center.0;
        zone.z = center.1;
        zone.travelled += ORBITING_STARS_SPEED * dt;

        for entry in &mut zone.inside {
            entry.1 -= dt;
        }
        zone.inside.retain(|entry| entry.1 > 0.0);
        for entry in &mut zone.pet_hits {
            entry.1 -= dt;
        }
        zone.pet_hits.retain(|entry| entry.1 > 0.0);

        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        let ball_dmg = zone.raw * 0.55;

        for ball in 0..ORBITING_STARS_COUNT {
            let angle = zone.travelled
                + ball as f32 * std::f32::consts::TAU / ORBITING_STARS_COUNT as f32;
            let bx = zone.x + angle.cos() * zone.radius;
            let bz = zone.z + angle.sin() * zone.radius;

            // Enemy champions struck by this orbiting ball.
            for victim in self.champions_near(team, true, (bx, bz), HIT_RADIUS + 0.45) {
                let victim_seat = self.players[victim].seat;
                if zone.inside.iter().any(|&(s, _)| s == victim_seat) {
                    continue;
                }
                zone.inside.push((victim_seat, PER_TARGET_CD));
                let landed = self.ability_strike(owner, victim, 1, ball_dmg, None, (0.0, 0.0), events);
                if !landed.blocked {
                    self.players[victim].effects.apply(Effect::new(EffectKind::Shred, Some(seat),
                        1, 3.5, 14.0));
                    if !zone.done.contains(&victim_seat) {
                        zone.done.push(victim_seat);
                        if zone.done.len() >= 2 && zone.superheat_ticks == 0 {
                            zone.superheat_ticks = 1;
                            self.astral_echo(owner, zone.done.len(), events);
                        }
                    }
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":"orbiting_stars",
                        "id":zone.id,"x":bx,"z":bz,"radius":1.0}));
                }
            }

            if self.time < DRAFT {
                if !zone.inside.iter().any(|&(s, _)| s == u8::MAX) {
                    let spar = &self.spar[team as usize];
                    if (spar.x - bx).hypot(spar.z - bz) < HIT_RADIUS + 0.45 {
                        zone.inside.push((u8::MAX, PER_TARGET_CD));
                        self.damage_spar_bot(team as usize, ball_dmg);
                        events.push(json!({"kind":"crownfall_zone_pulse","zone":"orbiting_stars",
                            "id":zone.id,"x":bx,"z":bz,"radius":1.0}));
                    }
                }
            } else {
                // Enemy lane pets & neutral jungle camp pets struck by this orbiting ball.
                let hit_pets: Vec<(usize, u32)> = self.minions.iter().enumerate()
                    .filter(|(_, m)| m.team != team && m.hp > 0.0
                        && (m.x - bx).hypot(m.z - bz) < HIT_RADIUS + 0.35
                        && !zone.pet_hits.iter().any(|&(id, _)| id == m.id))
                    .map(|(i, m)| (i, m.id))
                    .collect();
                for (minion, pet_id) in hit_pets {
                    zone.pet_hits.push((pet_id, PER_TARGET_CD));
                    self.damage_pet(minion, ball_dmg, Some(owner), events);
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":"orbiting_stars",
                        "id":zone.id,"x":bx,"z":bz,"radius":1.0}));
                }
            }
        }
    }
    fn aurora_veil_step(&mut self, zone: &mut Zone, spec: &AbilitySpec, events: &mut Vec<Value>) {
        let at = (zone.x, zone.z);
        let owner = zone.owner;
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        let stats = self.players[owner].stats();
        let shield = spec.shield_at(1, zone.rank, &stats, stats.health);
        for ally in self.champions_near(team, false, at, zone.radius) {
            self.players[ally].effects.apply(Effect::new(EffectKind::Rallied, Some(seat),
                1, 1.0, AURORA_VEIL_RALLIED));
            let ally_seat = self.players[ally].seat;
            if !zone.done.contains(&ally_seat) {
                zone.done.push(ally_seat);
                self.kit_shield(owner, ally, shield, spec.shield_seconds, 1, events);
            }
        }
    }
    fn sunbell_pulse(&mut self, zone: &Zone) {
        let at = (zone.x, zone.z);
        let owner = zone.owner;
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        for victim in self.champions_near(team, true, at, zone.radius) {
            self.players[victim].effects.apply(Effect::new(EffectKind::Reveal, Some(seat),
                TAG_ITEM, SUNBELL_PULSE_SECONDS, 0.0));
        }
        for ally in self.champions_near(team, false, at, zone.radius) {
            let effects = &mut self.players[ally].effects;
            effects.apply(Effect::new(EffectKind::Rallied, Some(seat), TAG_ITEM,
                SUNBELL_PULSE_SECONDS, SUNBELL_RALLY));
            effects.apply(Effect::new(EffectKind::Fortify, Some(seat), TAG_ITEM,
                SUNBELL_PULSE_SECONDS, SUNBELL_FORTIFY));
        }
    }
    fn winter_storm_pulse(&mut self, zone: &Zone, events: &mut Vec<Value>) {
        let at = (zone.x, zone.z);
        let owner = zone.owner;
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        for victim in self.champions_near(team, true, at, zone.radius) {
            self.apply_control(victim, Some(owner), TAG_SPELL, Control {
                kind: EffectKind::Slow,
                seconds: 0.8,
                strength: 0.35,
            }, (0.0, 0.0), events);
            self.apply_control(victim, Some(owner), TAG_SPELL, Control {
                kind: EffectKind::Blunted,
                seconds: 0.8,
                strength: 0.25,
            }, (0.0, 0.0), events);
            if !self.players[victim].effects.untouchable() {
                self.players[victim].effects.apply(Effect::new(
                    EffectKind::Mark,
                    Some(seat),
                    TAG_STORM_WEAK,
                    0.8,
                    0.30,
                ));
            }
        }
        if self.time < DRAFT {
            let spar = &self.spar[usize::from(team)];
            if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                self.slow_spar(owner, 0.8);
                self.blunt_spar(owner, 0.8);
            }
        }
        events.push(json!({
            "kind": "crownfall_zone_pulse",
            "zone": zone.kind.code(),
            "id": zone.id,
            "x": at.0,
            "z": at.1,
            "radius": zone.radius,
        }));
    }
    fn dust_bath_pulse(&mut self, zone: &Zone, events: &mut Vec<Value>) {
        let at = (zone.x, zone.z);
        let owner = zone.owner;
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        for ally in self.champions_near(team, false, at, zone.radius) {
            self.players[ally].effects.remove(EffectKind::Slow);
            self.players[ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat), 1, 0.8, 0.20));
            if zone.raw > 0.0 {
                self.kit_shield(owner, ally, zone.raw * 0.16, 1.5, 1, events);
            }
        }
        events.push(json!({
            "kind": "crownfall_zone_pulse",
            "zone": zone.kind.code(),
            "id": zone.id,
            "x": at.0,
            "z": at.1,
            "radius": zone.radius,
        }));
    }
    fn plush_storm_pulse(&mut self, zone: &Zone, spec: &AbilitySpec, events: &mut Vec<Value>) {
        let at = (zone.x, zone.z);
        let owner = zone.owner;
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        let stats = self.players[owner].stats();
        let heal = spec.heal_at(3, zone.rank, &stats) * 0.30;
        let shield = spec.shield_at(3, zone.rank, &stats, stats.health) * 0.25;
        for ally in self.champions_near(team, false, at, zone.radius) {
            self.players[ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat), 3, 0.8, 0.22));
            if heal > 0.0 {
                self.kit_heal(owner, ally, heal, events);
            }
            if shield > 0.0 {
                self.kit_shield(owner, ally, shield, 1.5, 3, events);
            }
        }
        let dmg = 17.5 + 0.13 * stats.spell;
        for victim in self.champions_near(team, true, at, zone.radius) {
            let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
            let (ox, oz) = (vp.0 - at.0, vp.1 - at.1);
            let gap = ox.hypot(oz);
            let push = if gap > 0.05 { (ox / gap * 3.0, oz / gap * 3.0) } else { (3.0, 0.0) };
            let control = Some(Control { kind: EffectKind::Slow, seconds: 0.9, strength: 0.30 });
            self.ability_strike(owner, victim, 3, dmg, control, (0.0, 0.0), events);
            let _ = push;
        }
        if self.time < DRAFT {
            let spar = &self.spar[team as usize];
            if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                self.damage_spar_bot(team as usize, dmg);
                self.slow_spar(owner, 0.9);
            }
        } else {
            self.blast_pets(owner, at, zone.radius, dmg, None, events);
        }
        events.push(json!({
            "kind": "crownfall_zone_pulse",
            "zone": zone.kind.code(),
            "id": zone.id,
            "x": at.0,
            "z": at.1,
            "radius": zone.radius,
        }));
    }
    pub(super) fn echo_sound_mirror(&mut self, owner: usize, events: &mut Vec<Value>) {
        let mirrors: Vec<(u32, (f32, f32), f32, u8)> = self.zones.iter()
            .filter(|z| z.owner == owner && z.kind == ZoneKind::SoundMirror && z.left > 0.0)
            .map(|z| (z.id, (z.x, z.z), z.radius, z.rank))
            .collect();
        if mirrors.is_empty() { return; }
        let stats = self.players[owner].stats();
        let seat = self.players[owner].seat;
        let team = self.players[owner].team;
        let dmg = 34.0 + 0.30 * stats.spell;
        for (id, at, radius, _) in mirrors {
            for victim in self.champions_near(team, true, at, radius) {
                self.ability_strike(owner, victim, 1, dmg, Some(Control {
                    kind: EffectKind::Slow, seconds: 1.0, strength: 0.25,
                }), (0.0, 0.0), events);
            }
            if self.time < DRAFT {
                let spar = &self.spar[team as usize];
                if (spar.x - at.0).hypot(spar.z - at.1) < radius {
                    self.damage_spar_bot(team as usize, dmg);
                }
            } else {
                self.blast_pets(owner, at, radius, dmg, None, events);
            }
            events.push(json!({"kind":"crownfall_zone_pulse","zone":"sound_mirror",
                "id":id,"seat":seat,"x":at.0,"z":at.1,"radius":radius}));
        }
    }
    pub(super) fn detonate_acid_globs(&mut self, owner: usize, at: (f32, f32), radius: f32,
        burst: f32, events: &mut Vec<Value>) -> bool {
        let mut detonated = Vec::new();
        let mut kept = Vec::with_capacity(self.zones.len());
        for zone in std::mem::take(&mut self.zones) {
            if zone.owner == owner && zone.kind == ZoneKind::AcidGlob && zone.left > 0.0
                && (zone.x - at.0).hypot(zone.z - at.1) <= zone.radius + radius {
                detonated.push((zone.x, zone.z, zone.radius));
            } else {
                kept.push(zone);
            }
        }
        self.zones = kept;
        if detonated.is_empty() { return false; }
        let seat = self.players[owner].seat;
        let level = self.players[owner].level;
        let stats = self.players[owner].stats();
        let pop_dmg = burst.max(20.0 + 4.0 * f32::from(level) + 0.22 * stats.spell);
        for (gx, gz, gr) in detonated {
            let touched = self.hit_circle(owner, 0, (gx, gz), gr + 0.6, pop_dmg, None, events);
            for victim in touched {
                self.players[victim].effects.remove_from(EffectKind::Mark, Some(seat), TAG_ACID);
                self.pop(owner, victim, "acid", pop_dmg, events);
            }
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SOOTBARREL,
                "slot":0,"zone":"acid_glob","x":gx,"z":gz,"radius":gr + 0.6}));
        }
        events.push(json!({"kind":"crownfall_passive","passive":"dual_gland","seat":seat,
            "x":at.0,"z":at.1}));
        true
    }
    fn zone_ends(&mut self, zone: &Zone, events: &mut Vec<Value>) {
        let at = (zone.x, zone.z);
        let owner = zone.owner;
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        match zone.kind {
            ZoneKind::GravityOrb => {
                if self.players[owner].kit.gravity_orb_pos == Some(at) {
                    self.players[owner].kit.gravity_orb_pos = None;
                }
            }
            ZoneKind::AmberDeluge => {
                for victim in self.champions_near(team, true, at, zone.radius) {
                    self.apply_control(victim, Some(owner), 3, Control {
                        kind: EffectKind::Root, seconds: 1.25, strength: 0.0,
                    }, (0.0, 0.0), events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                        self.root_spar(owner, 1.25);
                    }
                }
            }
            ZoneKind::MidnightToll => {
                let spec = ability_spec(CLOCKOWL, 3);
                for victim in self.champions_near(team, true, at, zone.radius + 0.45) {
                    let hg = self.players[victim].effects.remove_from(EffectKind::Mark, Some(seat), TAG_HOURGLASS);
                    let raw = if hg { zone.raw * 1.25 } else { zone.raw };
                    let landed = self.ability_strike(owner, victim, 3, raw, spec.control, (0.0, 0.0), events);
                    if hg && !landed.blocked {
                        self.pop(owner, victim, "hourglass", raw - zone.raw, events);
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                        self.damage_spar_bot(team as usize, zone.raw);
                        self.stun_spar(owner, spec.stun_seconds(), events);
                    }
                } else {
                    self.blast_pets(owner, at, zone.radius, zone.raw, spec.control, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":CLOCKOWL,"slot":3,
                    "zone":"midnight_toll","x":at.0,"z":at.1,"radius":zone.radius}));
            }
            ZoneKind::SoundMirror => {
                if self.players[owner].kit.mirror_pos == Some(at) {
                    self.players[owner].kit.mirror_pos = None;
                }
            }
            ZoneKind::MirrorClone => {
                // Shaco-style hallucinate pop: prismatic explosion + stun on expiry/owner KO.
                let stun_ctrl = Some(Control { kind: EffectKind::Stun, seconds: 1.10, strength: 0.0 });
                self.hit_circle(owner, 3, at, zone.radius, zone.raw, stun_ctrl, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GLASSVEIL,"slot":3,
                    "zone":"mirror_clone_pop","x":at.0,"z":at.1,"radius":zone.radius}));
            }
            ZoneKind::BansheeClone => {
                // Grimwail Bound Wraith expiry: haunting spectral shriek + silence!
                let silence_ctrl = Some(Control { kind: EffectKind::Silence, seconds: 1.0, strength: 0.0 });
                self.hit_circle(owner, 3, at, zone.radius, zone.raw * 0.65, silence_ctrl, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":ECHOJAY,"slot":3,
                    "zone":"banshee_clone_pop","x":at.0,"z":at.1,"radius":zone.radius}));
            }
            ZoneKind::BansheeHaunt => {
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":ECHOJAY,"slot":3,
                    "zone":"banshee_haunt_pop","x":at.0,"z":at.1,"radius":1.8}));
            }
            ZoneKind::PrismCatch => {
                self.release_prism_catch(owner, zone.rank, zone.raw, events);
            }
            ZoneKind::ArcStorm => {
                // Runewisp R (Orbital Singularity): tangent slingshot fling on collapse!
                for victim in self.champions_near(team, true, at, zone.radius + 0.8) {
                    let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (vp.0 - at.0, vp.1 - at.1);
                    let d = ox.hypot(oz).max(0.01);
                    // Tangent + outward slingshot vector!
                    let (tx, tz) = ((-oz / d) * 0.65 + (ox / d) * 0.75, (ox / d) * 0.65 + (oz / d) * 0.75);
                    self.apply_control(victim, Some(owner), 3, Control {
                        kind: EffectKind::Knock, seconds: 0.42, strength: 3.4,
                    }, (tx * 8.0, tz * 8.0), events);
                }
                if self.time < DRAFT {
                    let (sx, sz) = (self.spar[team as usize].x, self.spar[team as usize].z);
                    let (ox, oz) = (sx - at.0, sz - at.1);
                    let d = ox.hypot(oz);
                    if d <= zone.radius + 0.8 {
                        let denom = d.max(0.01);
                        let (tx, tz) = if d > 0.05 {
                            ((-oz / denom) * 0.65 + (ox / denom) * 0.75, (ox / denom) * 0.65 + (oz / denom) * 0.75)
                        } else {
                            (1.0, 0.0)
                        };
                        self.knock_spar(owner, tx * 8.5, tz * 8.5, 0.42);
                    }
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":2,"slot":3,
                    "zone":"orbital_sling","x":at.0,"z":at.1,"radius":zone.radius}));
            }
            _ => {}
        }
    }
    /// A zone that stays does its work a pulse at a time.
    fn zone_pulse(&mut self, zone: &mut Zone, dt: f32, events: &mut Vec<Value>) {
        let at = (zone.x, zone.z);
        let owner = zone.owner;
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        let spec = ability_spec(self.players[owner].champ, usize::from(zone.kind.slot()));
        zone.pulse += dt;
        match zone.kind {
            ZoneKind::SightBeacon => {
                for victim in self.champions_near(team, true, at, zone.radius) {
                    if self.players[victim].effects.untouchable() { continue; }
                    self.players[victim].effects.apply(Effect::new(EffectKind::Reveal, Some(seat), 2, 0.6, 0.0));
                    if self.players[victim].effects.find(EffectKind::Mark, Some(seat), TAG_SIGHT).is_none() {
                        self.mark(owner, victim, TAG_SIGHT, 4.5, 0.0, "sight", events);
                    }
                }
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    self.hit_circle(owner, 2, at, zone.radius, zone.raw * 0.25, None, events);
                }
            }
            ZoneKind::Whiteout => {
                let owner_champ = self.players[owner].champ;
                match owner_champ {
                    GLASSVEIL => {
                        for victim in self.champions_near(team, true, at, zone.radius) {
                            if self.players[victim].effects.untouchable() { continue; }
                            self.players[victim].effects.apply(Effect::new(EffectKind::Slow, Some(seat), 3, 0.4, 0.30));
                        }
                        if self.time < DRAFT {
                            let spar = &self.spar[team as usize];
                            if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                                self.slow_spar(owner, 0.4);
                            }
                        }
                        if zone.pulse >= PULSE {
                            zone.pulse -= PULSE;
                            self.hit_circle(owner, 3, at, zone.radius, zone.raw * 0.25, None, events);
                        }
                    }
                    SNAPCLAW => {
                        for victim in self.champions_near(team, true, at, zone.radius) {
                            if self.players[victim].effects.untouchable() { continue; }
                            self.players[victim].effects.apply(Effect::new(EffectKind::Reveal, Some(seat), 2, 0.6, 0.0));
                            if self.players[victim].effects.find(EffectKind::Mark, Some(seat), TAG_SIGHT).is_none() {
                                self.mark(owner, victim, TAG_SIGHT, 4.5, 0.0, "sight", events);
                            }
                        }
                        if zone.pulse >= PULSE {
                            zone.pulse -= PULSE;
                            self.hit_circle(owner, 2, at, zone.radius, zone.raw * 0.25, None, events);
                        }
                    }
                    CHINCHIME => {
                        if zone.pulse >= PULSE {
                            zone.pulse -= PULSE;
                            let mut rooted_any = false;
                            for victim in self.champions_near(team, true, at, zone.radius) {
                                let fluffed = !self.players[victim].effects.untouchable()
                                    && self.players[victim].effects.remove_from(EffectKind::Mark, Some(seat), TAG_FLUFF);
                                let ctrl = fluffed.then_some(Control {
                                    kind: EffectKind::Root, seconds: 1.1, strength: 0.0,
                                });
                                let landed = self.ability_strike(owner, victim, 2, zone.raw * 0.35, ctrl, (0.0, 0.0), events);
                                if fluffed && !landed.blocked {
                                    rooted_any = true;
                                    self.pop(owner, victim, "fluff", 25.0, events);
                                } else if !landed.blocked && !landed.killed {
                                    self.mark(owner, victim, TAG_FLUFF, 4.0, 0.0, "fluff", events);
                                }
                            }
                            if rooted_any {
                                let level = self.players[owner].level;
                                let shield = 25.0 + 4.0 * f32::from(level) + 0.20 * self.players[owner].stats().spell;
                                for ally in self.champions_near(team, false, at, 4.0) {
                                    self.kit_shield(owner, ally, shield, 2.5, 2, events);
                                }
                            }
                            if self.time >= DRAFT {
                                self.blast_pets(owner, at, zone.radius, zone.raw * 0.35, None, events);
                            } else {
                                let spar = &self.spar[team as usize];
                                if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                                    self.damage_spar_bot(team as usize, zone.raw * 0.35);
                                    if zone.done.contains(&u8::MAX) {
                                        self.root_spar(owner, 1.1);
                                    } else {
                                        zone.done.push(u8::MAX);
                                    }
                                }
                            }
                        }
                    }
                    _ => {
                        let strength = spec.power_at(3, zone.rank);
                        for victim in self.champions_near(team, true, at, zone.radius) {
                            let p = &mut self.players[victim];
                            if p.effects.untouchable() { continue; }
                            p.effects.apply(Effect::new(EffectKind::Slow, Some(seat), 3, 0.3, strength));
                            let victim_seat = p.seat;
                            let spent = match zone.inside.iter_mut().find(|row| row.0 == victim_seat) {
                                Some(row) => { row.1 += dt; row.1 }
                                None => { zone.inside.push((victim_seat, dt)); dt }
                            };
                            if spent >= WHITEOUT_STUN_AFTER && !zone.done.contains(&victim_seat) {
                                zone.done.push(victim_seat);
                                if let Some(control) = spec.control {
                                    self.apply_control(victim, Some(owner), 3, control, (0.0, 0.0), events);
                                }
                            }
                        }
                        if self.time < DRAFT {
                            let spar = &self.spar[team as usize];
                            if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                                self.slow_spar(owner, 0.3);
                                let spent = match zone.inside.iter_mut().find(|row| row.0 == u8::MAX) {
                                    Some(row) => { row.1 += dt; row.1 }
                                    None => { zone.inside.push((u8::MAX, dt)); dt }
                                };
                                if spent >= WHITEOUT_STUN_AFTER && !zone.done.contains(&u8::MAX) {
                                    zone.done.push(u8::MAX);
                                    self.apply_control_spar(owner, spec.control, at, events);
                                }
                            }
                        }
                        if zone.pulse >= PULSE {
                            zone.pulse -= PULSE;
                            for victim in self.champions_near(team, true, at, zone.radius) {
                                self.ability_strike(owner, victim, 3, zone.raw * PULSE, None, (0.0, 0.0),
                                    events);
                            }
                            if self.time >= DRAFT {
                                self.blast_pets(owner, at, zone.radius, zone.raw * PULSE, None, events);
                            } else {
                                let spar = &self.spar[team as usize];
                                if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                                    self.damage_spar_bot(team as usize, zone.raw * PULSE);
                                }
                            }
                        }
                    }
                }
            }
            ZoneKind::ArcStorm => {
                if zone.pulse >= 1.0 {
                    zone.pulse -= 1.0;
                    for victim in self.champions_near(team, true, at, zone.radius) {
                        self.ability_strike(owner, victim, 3, zone.raw, None, (0.0, 0.0), events);
                    }
                    if self.time >= DRAFT {
                        self.blast_pets(owner, at, zone.radius, zone.raw, None, events);
                    } else {
                        let spar = &self.spar[team as usize];
                        if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                            self.damage_spar_bot(team as usize, zone.raw);
                        }
                    }
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":zone.kind.code(),
                        "id":zone.id,"x":at.0,"z":at.1,"radius":zone.radius}));
                }
            }
            ZoneKind::WinterStorm => {
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    self.winter_storm_pulse(zone, events);
                }
            }
            ZoneKind::Sanctuary => {
                let allies = self.champions_near(team, false, at, zone.radius);
                for &ally in &allies {
                    self.players[ally].effects.apply(Effect::new(EffectKind::Fortify, Some(seat),
                        3, 0.3, SANCTUARY_DEFENCE));
                }
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    for ally in allies {
                        self.kit_heal(owner, ally, zone.raw * PULSE, events);
                    }
                }
            }
            ZoneKind::HearthRing => {
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    for victim in self.champions_near(team, true, at, zone.radius) {
                        self.ability_strike(owner, victim, 2, zone.raw, None, (0.0, 0.0), events);
                    }
                    if self.time >= DRAFT {
                        self.blast_pets(owner, at, zone.radius, zone.raw, None, events);
                    } else {
                        let spar = &self.spar[team as usize];
                        if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                            self.damage_spar_bot(team as usize, zone.raw);
                            self.burn_spar(owner, 1.2);
                            self.kindle_spar(owner, KINDLING_SECONDS);
                        }
                    }
                    for ally in self.champions_near(team, false, at, zone.radius) {
                        self.players[ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                            2, HEARTH_RING_HASTE_SECONDS, HEARTH_RING_HASTE));
                    }
                }
            }
            ZoneKind::LeyConduit => {
                if zone.pulse >= 1.0 {
                    zone.pulse -= 1.0;
                    for ally in self.champions_near(team, false, at, LEY_CONDUIT_MANA_RANGE) {
                        let p = &mut self.players[ally];
                        let cap = p.stats().mana;
                        p.mana = (p.mana + LEY_CONDUIT_MANA).min(cap);
                    }
                }
            }
            ZoneKind::BreezeRibbon => {
                let Shape::Wave { width, speed } = spec.shape else { return };
                let before = zone.travelled;
                zone.travelled = (zone.travelled + speed * dt).min(spec.range);
                let (dx, dz) = zone.end;
                let caught = |x: f32, z: f32| {
                    let along = (x - at.0) * dx + (z - at.1) * dz;
                    let aside = ((x - at.0) * dz - (z - at.1) * dx).abs();
                    aside <= width * 0.5 + 0.45 && along >= before - 0.6
                        && along <= zone.travelled + 0.3
                };
                let heal = spec.heal_at(2, zone.rank, &self.players[owner].stats());
                for index in 0..self.players.len() {
                    let p = &self.players[index];
                    if !p.in_play() || index == owner || zone.done.contains(&p.seat)
                        || !caught(p.runner.x, p.runner.z) { continue; }
                    let victim_seat = p.seat;
                    zone.done.push(victim_seat);
                    if p.team == team {
                        self.players[index].effects.remove(EffectKind::Slow);
                        let healed = self.kit_heal(owner, index, heal, events);
                        let target = &mut self.players[index];
                        target.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 2,
                            BREEZE_HASTE_SECONDS, BREEZE_HASTE));
                        events.push(json!({"kind":"pet_arena_support","seat":seat,
                            "target":target.seat,"effect":"mend","healed":healed,
                            "shielded":0.0,"x":target.runner.x,"z":target.runner.z}));
                    } else {
                        let side = ((p.runner.x - at.0) * dz - (p.runner.z - at.1) * dx).signum();
                        let side = if side == 0.0 { 1.0 } else { side };
                        let push = spec.control.map_or((0.0, 0.0), |control| {
                            let nudge_speed = control.strength / control.seconds.max(0.01);
                            let nx = dz * side * 0.8 + dx * 0.6;
                            let nz = -dx * side * 0.8 + dz * 0.6;
                            let norm = nx.hypot(nz).max(0.01);
                            (nx / norm * nudge_speed, nz / norm * nudge_speed)
                        });
                        let misted = !self.players[index].effects.untouchable()
                            && self.players[index].effects.remove_from(EffectKind::Mark,
                                Some(seat), TAG_MISTED);
                        let landed = self.ability_strike(owner, index, 2, zone.raw, spec.control,
                            push, events);
                        if misted && !landed.blocked && !landed.killed {
                            self.apply_control(index, Some(owner), 2, Control {
                                kind: EffectKind::Root, seconds: 0.85, strength: 0.0,
                            }, (0.0, 0.0), events);
                            self.pop(owner, index, "misted", 0.0, events);
                        }
                    }
                }
                if self.time >= DRAFT {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team == team || m.hp <= 0.0 || zone.done_pets.contains(&m.id)
                            || !caught(m.x, m.z) { continue; }
                        zone.done_pets.push(m.id);
                        self.damage_pet(minion, zone.raw, Some(owner), events);
                    }
                } else {
                    let spar = &self.spar[team as usize];
                    if caught(spar.x, spar.z) && !zone.done.contains(&u8::MAX) {
                        zone.done.push(u8::MAX);
                        self.damage_spar_bot(team as usize, zone.raw);
                        self.apply_control_spar(owner, spec.control, at, events);
                    }
                }
            }
            ZoneKind::Whirlpool => {
                let playing = self.time >= DRAFT;
                for victim in self.champions_near(team, true, at, zone.radius) {
                    if self.players[victim].effects.untouchable() { continue; }
                    let from = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (at.0 - from.0, at.1 - from.1);
                    let gap = ox.hypot(oz);
                    if gap > 0.25 {
                        let step = (WHIRLPOOL_PULL_SPEED * dt).min(gap - 0.25);
                        let next = (from.0 + ox / gap * step, from.1 + oz / gap * step);
                        let safe = if playing {
                            if self.layout().in_wall(next.0, next.1, 0.45)
                                || !self.layout().in_bounds(next) {
                                from
                            } else {
                                self.paths.keep_out(next, from)
                            }
                        } else if self.layout().in_bounds(next) {
                            next
                        } else {
                            from
                        };
                        self.players[victim].runner.x = safe.0;
                        self.players[victim].runner.z = safe.1;
                    }
                }
                if !playing {
                    let spar = &mut self.spar[team as usize];
                    let (ox, oz) = (at.0 - spar.x, at.1 - spar.z);
                    let gap = ox.hypot(oz);
                    if gap < zone.radius && gap > 0.25 {
                        let step = (WHIRLPOOL_PULL_SPEED * dt).min(gap - 0.25);
                        spar.x += ox / gap * step;
                        spar.z += oz / gap * step;
                    }
                }
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    let tick_dmg = zone.raw * 0.28;
                    for victim in self.champions_near(team, true, at, zone.radius) {
                        self.ability_strike(owner, victim, 2, tick_dmg, None, (0.0, 0.0), events);
                    }
                    if self.time >= DRAFT {
                        self.blast_pets(owner, at, zone.radius, tick_dmg, None, events);
                    } else {
                        let spar = &self.spar[team as usize];
                        if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                            self.damage_spar_bot(team as usize, tick_dmg);
                        }
                    }
                }
            }
            ZoneKind::HighTide => {
                let Shape::Wave { width, speed } = spec.shape else { return };
                let before = zone.travelled;
                zone.travelled = (zone.travelled + speed * dt).min(spec.range);
                let (dx, dz) = zone.end;
                let caught = |x: f32, z: f32| {
                    let along = (x - at.0) * dx + (z - at.1) * dz;
                    let aside = ((x - at.0) * dz - (z - at.1) * dx).abs();
                    aside <= width * 0.5 + 0.45 && along >= before - 0.6
                        && along <= zone.travelled + 0.3
                };
                for index in 0..self.players.len() {
                    let p = &self.players[index];
                    if !p.in_play() || index == owner || zone.done.contains(&p.seat)
                        || !caught(p.runner.x, p.runner.z) { continue; }
                    let victim_seat = p.seat;
                    zone.done.push(victim_seat);
                    if p.team == team {
                        let base = spec.shield_at(3, zone.rank, &self.players[owner].stats(),
                            self.players[index].stats().health);
                        let amount = if zone.superheat_ticks > 0 { base * 1.25 } else { base };
                        self.kit_shield(owner, index, amount, spec.shield_seconds, 3, events);
                        continue;
                    }
                    let soaked = p.effects.find(EffectKind::Mark, Some(seat), TAG_SOAK).is_some();
                    let (px, pz) = (p.runner.x, p.runner.z);
                    if soaked && zone.superheat_ticks == 0 {
                        zone.superheat_ticks = 1;
                        let owner_stats = self.players[owner].stats();
                        for ally in 0..self.players.len() {
                            if ally != owner && self.players[ally].team == team
                                && self.players[ally].in_play()
                                && zone.done.contains(&self.players[ally].seat) {
                                let bonus = spec.shield_at(3, zone.rank, &owner_stats,
                                    self.players[ally].stats().health) * 0.25;
                                self.kit_shield(owner, ally, bonus, spec.shield_seconds, 3, events);
                            }
                        }
                    }
                    let along = (px - at.0) * dx + (pz - at.1) * dz;
                    let carry = (spec.range - along).clamp(0.5, HIGH_TIDE_CARRY);
                    let control = Control { kind: EffectKind::Knock, seconds: carry / speed,
                        strength: carry };
                    let dmg = if soaked { zone.raw * 1.20 } else { zone.raw };
                    self.ability_strike(owner, index, 3, dmg, Some(control),
                        (dx * speed, dz * speed), events);
                }
                if self.time >= DRAFT {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team == team || m.hp <= 0.0 || zone.done_pets.contains(&m.id)
                            || !caught(m.x, m.z) { continue; }
                        zone.done_pets.push(m.id);
                        self.damage_pet(minion, zone.raw, Some(owner), events);
                    }
                } else {
                    let spar = &self.spar[team as usize];
                    if caught(spar.x, spar.z) && !zone.done.contains(&u8::MAX) {
                        zone.done.push(u8::MAX);
                        self.damage_spar_bot(team as usize, zone.raw);
                        self.apply_control_spar(owner, spec.control, at, events);
                    }
                }
            }
            ZoneKind::Sunbell => {
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    self.sunbell_pulse(zone);
                }
            }
            ZoneKind::Stampede => {
                let Shape::Wave { width, speed } = spec.shape else { return };
                let before = zone.travelled;
                zone.travelled = (zone.travelled + speed * dt).min(spec.range);
                let (dx, dz) = zone.end;
                let caught = |x: f32, z: f32| {
                    let along = (x - at.0) * dx + (z - at.1) * dz;
                    let aside = ((x - at.0) * dz - (z - at.1) * dx).abs();
                    aside <= width * 0.5 + 0.45 && along >= before - 0.6
                        && along <= zone.travelled + 0.3
                };
                for index in 0..self.players.len() {
                    let p = &self.players[index];
                    if !p.in_play() || index == owner || zone.done.contains(&p.seat)
                        || !caught(p.runner.x, p.runner.z) { continue; }
                    let victim_seat = p.seat;
                    zone.done.push(victim_seat);
                    if p.team == team {
                        self.players[index].effects.apply(Effect::new(EffectKind::Haste,
                            Some(seat), 3, 3.5, 0.35));
                    } else {
                        let side = ((p.runner.x - at.0) * dz - (p.runner.z - at.1) * dx).signum();
                        let side = if side == 0.0 { 1.0 } else { side };
                        let push = match spec.control {
                            Some(control) if control.kind == EffectKind::Knock => {
                                let push_speed = control.strength / control.seconds.max(0.01);
                                let nx = dz * side * 0.7 + dx * 0.7;
                                let nz = -dx * side * 0.7 + dz * 0.7;
                                let norm = nx.hypot(nz).max(0.01);
                                (nx / norm * push_speed, nz / norm * push_speed)
                            }
                            _ => (0.0, 0.0),
                        };
                        self.ability_strike(owner, index, 3, zone.raw, spec.control, push, events);
                    }
                }
                if self.time >= DRAFT {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team == team || m.hp <= 0.0 || zone.done_pets.contains(&m.id)
                            || !caught(m.x, m.z) { continue; }
                        zone.done_pets.push(m.id);
                        self.damage_pet(minion, zone.raw, Some(owner), events);
                    }
                } else {
                    let spar = &self.spar[team as usize];
                    if caught(spar.x, spar.z) && !zone.done.contains(&u8::MAX) {
                        zone.done.push(u8::MAX);
                        self.damage_spar_bot(team as usize, zone.raw);
                        self.apply_control_spar(owner, spec.control, at, events);
                    }
                }
            }
            ZoneKind::Moonbeam => {
                for victim in self.champions_near(team, true, at, zone.radius) {
                    self.players[victim].effects.apply(Effect::new(EffectKind::Reveal, Some(seat),
                        2, 0.3, 0.0));
                }
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    let heal = spec.heal_at(2, zone.rank, &self.players[owner].stats());
                    for ally in self.champions_near(team, false, at, zone.radius) {
                        let healed = self.kit_heal(owner, ally, heal, events);
                        let target = &self.players[ally];
                        if healed > 0.0 {
                            events.push(json!({"kind":"pet_arena_support","seat":seat,
                                "target":target.seat,"effect":"mend","healed":healed,
                                "shielded":0.0,"x":target.runner.x,"z":target.runner.z}));
                        }
                    }
                }
            }
            ZoneKind::BrambleFault => {
                if zone.superheat_ticks == 2 {
                    // Continental Clamp (R): two giant stone ridges grind inward for 0.65 s, then
                    // SLAM TOGETHER, crushing everyone caught between into the center for 1.5 s stun
                    // and transforming into a detonatable Volatile Fault Line along the crushed seam!
                    if zone.left <= 0.05 && zone.done.is_empty() {
                        zone.done.push(1);
                        let layout = self.layout();
                        let clamp_stun = Some(Control { kind: EffectKind::Stun, seconds: STUN_HEAVY, strength: 0.0 });
                        let enemies = self.champions_near(team, true, at, zone.radius);
                        for victim in enemies {
                            let thorned = self.players[victim].effects
                                .find(EffectKind::Mark, Some(seat), TAG_THORN)
                                .is_some();
                            let dmg = if thorned { zone.raw * 1.20 } else { zone.raw };
                            // Crush victim 72% of the way straight into the center seam!
                            let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                            let crushed = (vp.0 + (at.0 - vp.0) * 0.72, vp.1 + (at.1 - vp.1) * 0.72);
                            let safe = if self.time >= DRAFT {
                                self.paths.keep_out(layout.clamp_bounds(crushed), vp)
                            } else {
                                layout.clamp_bounds(crushed)
                            };
                            self.players[victim].runner.x = safe.0;
                            self.players[victim].runner.z = safe.1;
                            self.ability_strike(owner, victim, 3, dmg, clamp_stun, (0.0, 0.0), events);
                            if self.players[victim].in_play() {
                                self.players[victim].effects.apply(Effect::new(
                                    EffectKind::Mark, Some(seat), TAG_THORN, 4.0, 0.0,
                                ));
                            }
                        }
                        if self.time >= DRAFT {
                            self.blast_pets(owner, at, zone.radius, zone.raw, clamp_stun, events);
                        } else {
                            let (sx, sz, thorned) = {
                                let sp = &self.spar[team as usize];
                                (sp.x, sp.z, sp.thorn > 0.0)
                            };
                            if (sx - at.0).hypot(sz - at.1) <= zone.radius + 0.55 {
                                let dmg = if thorned { zone.raw * 1.20 } else { zone.raw };
                                let crushed = layout.clamp_bounds((
                                    sx + (at.0 - sx) * 0.72,
                                    sz + (at.1 - sz) * 0.72,
                                ));
                                self.spar[team as usize].x = crushed.0;
                                self.spar[team as usize].z = crushed.1;
                                self.damage_spar_bot(team as usize, dmg);
                                self.stun_spar(owner, STUN_HEAVY, events);
                                self.spar[team as usize].thorn = 4.0;
                            }
                            self.blast_summons(owner, at, zone.radius, zone.raw, clamp_stun, events);
                        }
                        events.push(json!({
                            "kind": "pet_arena_blast", "seat": seat, "champ": 3, "slot": 3,
                            "zone": "continental_clamp",
                            "x": at.0, "z": at.1, "yaw": zone.travelled, "radius": zone.radius
                        }));
                        events.push(json!({
                            "kind": "pet_arena_groundbreak", "seat": seat, "champ": 3, "slot": 3,
                            "x": at.0, "z": at.1, "yaw": zone.travelled, "range": zone.radius
                        }));
                        // Transform the crushed seam into a 1.15 s detonatable Volatile Fault Line!
                        zone.superheat_ticks = 1;
                        zone.radius = 3.1;
                        zone.left = 1.15;
                        zone.total = 1.15;
                        zone.raw *= 0.45;
                        zone.done.clear();
                        zone.pulse = 0.0;
                    }
                } else if zone.left <= 0.05 && zone.done.is_empty() {
                    // Volatile Fault Line (from Q Fault Slam or post-R seam): erupts automatically!
                    zone.done.push(1);
                    self.erupt_bramble_fault(owner, at, zone.radius, zone.raw, false, events);
                }
            }
            ZoneKind::MagmaPool => {
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    let tick_dmg = zone.raw * 0.16;
                    let trail_slow = Some(Control { kind: EffectKind::Slow, seconds: 0.9, strength: 0.40 });
                    let enemies = self.champions_near(team, true, at, zone.radius);
                    for victim in enemies {
                        self.ability_strike(owner, victim, 0, tick_dmg, trail_slow, (0.0, 0.0), events);
                        self.ignis_ignite(owner, victim, 8.0, events);
                    }
                    if self.time >= DRAFT {
                        for minion in 0..self.minions.len() {
                            let m = &self.minions[minion];
                            if m.team != team && m.hp > 0.0
                                && (m.x - at.0).hypot(m.z - at.1) < zone.radius {
                                if !self.damage_pet(minion, tick_dmg, Some(owner), events) {
                                    self.control_pet(minion, trail_slow);
                                }
                            }
                        }
                    } else {
                        let spar = &self.spar[team as usize];
                        if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                            self.damage_spar_bot(team as usize, tick_dmg);
                            self.burn_spar(owner, 2.5);
                            self.ignis_add_heat(owner, 8.0, events);
                        }
                    }
                }
            }
            ZoneKind::Caldera => {
                // Ignis R (Cataclysmic Inferno): 6s stationary volcanic Inferno Field scorching all foes every 0.5s!
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    let center = (zone.x, zone.z);
                    let tick_dmg = zone.raw * 0.11;
                    let burn_slow = Some(Control { kind: EffectKind::Slow, seconds: 0.7, strength: 0.25 });
                    for victim in self.champions_near(team, true, center, zone.radius) {
                        self.ability_strike(owner, victim, 3, tick_dmg, burn_slow, (0.0, 0.0), events);
                        self.ignis_ignite(owner, victim, 10.0, events);
                    }
                    if self.time >= DRAFT {
                        self.blast_pets(owner, center, zone.radius, tick_dmg, burn_slow, events);
                    } else {
                        let spar = &self.spar[team as usize];
                        if (spar.x - center.0).hypot(spar.z - center.1) < zone.radius {
                            self.damage_spar_bot(team as usize, tick_dmg);
                            self.burn_spar(owner, 3.0);
                        }
                    }
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,
                        "champ":CINDERCLAW,"slot":3,"zone":"caldera","x":center.0,
                        "z":center.1,"radius":zone.radius}));
                }
            }
            ZoneKind::ClockTurret => {
                // Keep cannon yaw continuously aimed at its focused target (Target-Lock > enemy champ > spar/minion).
                if let Some((tx, tz)) = self.clock_turret_target_pos(owner, at) {
                    let (dx, dz) = (tx - at.0, tz - at.1);
                    if dx.hypot(dz) > 0.05 {
                        zone.travelled = dx.atan2(dz);
                        zone.end = (tx, tz);
                    }
                }
                let overclocked = self.players[owner].effects.find(EffectKind::Rallied,
                    Some(seat), 2).is_some();
                let interval = if overclocked {
                    TURRET_OVERCLOCK_INTERVAL
                } else {
                    TURRET_INTERVAL
                };
                if zone.pulse >= interval {
                    zone.pulse -= interval;
                    if let Some((tx, tz)) = self.fire_clock_turret(owner, at, zone.raw, events) {
                        let (dx, dz) = (tx - at.0, tz - at.1);
                        if dx.hypot(dz) > 0.05 {
                            zone.travelled = dx.atan2(dz);
                            zone.end = (tx, tz);
                        }
                    }
                }
            }
            ZoneKind::GravityOrb => {
                const GRAVITY_ORB_LEASH: f32 = 15.0;
                let owner_p = &self.players[owner];
                let out_of_range = owner_p.respawn > 0.0
                    || owner_p.busy
                    || (owner_p.runner.x - zone.x).hypot(owner_p.runner.z - zone.z) > GRAVITY_ORB_LEASH;
                if out_of_range {
                    self.players[owner].kit.gravity_orb_pos = None;
                    zone.left = 0.0;
                } else {
                    self.players[owner].kit.gravity_orb_pos = Some((zone.x, zone.z));
                    let age = (zone.total - zone.left).max(0.0);
                    if zone.hits == 0 {
                        let prev_age = (age - dt).max(0.0);
                        self.step_gravity_orb_sweep(zone, prev_age, age, events);
                    } else if age <= 5.5 && zone.pulse >= 1.0 {
                        zone.pulse -= 1.0;
                        self.hit_circle(owner, 0, at, zone.radius, zone.raw * 0.35, None, events);
                    }
                }
            }
            ZoneKind::OrbitingStars => {
                self.orbiting_stars_step(zone, dt, events);
            }
            ZoneKind::Tailwind => {
                for ally in self.champions_near(team, false, at, zone.radius + 0.35) {
                    let e = &mut self.players[ally].effects;
                    e.apply(Effect::new(EffectKind::Haste, Some(seat), 1, 0.75, 0.42));
                    e.apply(Effect::new(EffectKind::Rallied, Some(seat), 1, 0.75, 0.25));
                }
            }
            ZoneKind::AcidPool => {
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    let tick_dmg = zone.raw * 0.30;
                    for victim in self.champions_near(team, true, at, zone.radius) {
                        let landed = self.ability_strike(owner, victim, 0, tick_dmg, None,
                            (0.0, 0.0), events);
                        if !landed.blocked && !landed.killed {
                            let e = &mut self.players[victim].effects;
                            e.apply(Effect::new(EffectKind::Shred, Some(seat), 0, 1.5, 9.0));
                            e.apply(Effect::new(EffectKind::Burn, Some(seat), 0, 2.5,
                                (zone.raw * 0.18).max(6.0)));
                        }
                    }
                    if self.time >= DRAFT {
                        self.blast_pets(owner, at, zone.radius, tick_dmg, None, events);
                    } else {
                        let spar = &self.spar[team as usize];
                        if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                            self.damage_spar_bot(team as usize, tick_dmg);
                            self.burn_spar(owner, 2.5);
                        }
                    }
                }
            }
            ZoneKind::SmokeCloud => {
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    for victim in self.champions_near(team, true, at, zone.radius) {
                        let e = &mut self.players[victim].effects;
                        e.apply(Effect::new(EffectKind::Slow, Some(seat), 1, 0.8, 0.28));
                        e.apply(Effect::new(EffectKind::Blunted, Some(seat), 1, 0.8, 0.30));
                    }
                    for ally in self.champions_near(team, false, at, zone.radius) {
                        self.players[ally].effects.apply(Effect::new(EffectKind::Haste,
                            Some(seat), 1, 0.8, 0.18));
                    }
                    if self.time < DRAFT {
                        let spar = &self.spar[team as usize];
                        if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                            self.slow_spar(owner, 0.8);
                            self.blunt_spar(owner, 0.8);
                        }
                    }
                }
            }
            ZoneKind::GrandElixir => {
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    let mult = if zone.superheat_ticks > 0 {
                        zone.superheat_ticks -= 1;
                        1.45
                    } else {
                        1.0
                    };
                    let heal = spec.heal_at(3, zone.rank, &self.players[owner].stats()) * mult;
                    for ally in self.champions_near(team, false, at, zone.radius) {
                        self.kit_heal(owner, ally, heal, events);
                    }
                    self.hit_circle(owner, 3, at, zone.radius, zone.raw * mult, spec.control, events);
                }
            }
            ZoneKind::AuroraVeil => {
                self.aurora_veil_step(zone, &spec, events);
            }
            ZoneKind::NorthernLights => {
                for ally in self.champions_near(team, false, at, zone.radius) {
                    self.players[ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                        3, 0.6, 0.22));
                }
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    let heal = spec.heal_at(3, zone.rank, &self.players[owner].stats());
                    for ally in self.champions_near(team, false, at, zone.radius) {
                        self.kit_heal(owner, ally, heal, events);
                    }
                    self.hit_circle(owner, 3, at, zone.radius, zone.raw, spec.control, events);
                }
            }
            ZoneKind::BoilerTrail => {
                if zone.superheat_ticks == 0 && self.owner_active(owner) {
                    zone.x = self.players[owner].runner.x;
                    zone.z = self.players[owner].runner.z;
                }
                let cur = (zone.x, zone.z);
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    let tick_dmg = zone.raw * 0.16;
                    for victim in self.champions_near(team, true, cur, zone.radius) {
                        let landed = self.deal_damage(victim, Hit::new(tick_dmg, DamageType::Magic,
                            Origin::Champion(owner), 3), events);
                        if !landed.blocked && !landed.killed {
                            self.apply_control(victim, Some(owner), 3, Control {
                                kind: EffectKind::Slow, seconds: 1.0, strength: 0.35,
                            }, (0.0, 0.0), events);
                        }
                    }
                    if self.time >= DRAFT {
                        self.blast_pets(owner, cur, zone.radius, tick_dmg, None, events);
                    } else {
                        let spar = &self.spar[team as usize];
                        if (spar.x - cur.0).hypot(spar.z - cur.1) < zone.radius {
                            self.damage_spar_bot(team as usize, tick_dmg);
                            self.slow_spar(owner, 1.0);
                        }
                    }
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":zone.kind.code(),
                        "id":zone.id,"x":cur.0,"z":cur.1,"radius":zone.radius}));
                }
            }
            ZoneKind::MirrorClone | ZoneKind::HiveTitan | ZoneKind::BansheeClone => {
                self.summon_step(zone, dt, events);
            }
            ZoneKind::VeilGhost => {
                self.veil_ghost_step(zone, dt);
            }
            ZoneKind::BansheeHaunt => {
                self.banshee_haunt_step(zone, dt, events);
            }
            ZoneKind::SpringBumper => {
                // Tick per-victim knockback cooldowns in `zone.inside`.
                for (_, cd) in &mut zone.inside {
                    *cd -= dt;
                }
                zone.inside.retain(|(_, cd)| *cd > 0.0);
                let mut bumped = false;
                for victim in self.champions_near(team, true, at, zone.radius + 0.35) {
                    let vseat = self.players[victim].seat;
                    if zone.inside.iter().any(|(s, _)| *s == vseat) {
                        continue;
                    }
                    zone.inside.push((vseat, 1.4));
                    let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (vp.0 - at.0, vp.1 - at.1);
                    let d = ox.hypot(oz).max(0.01);
                    let away = (ox / d * 2.8, oz / d * 2.8);
                    self.ability_strike(
                        owner, victim, 1, zone.raw * 0.65,
                        Some(Control { kind: EffectKind::Knock, seconds: 0.35, strength: 2.8 }),
                        away, events,
                    );
                    bumped = true;
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius + 0.35
                        && !zone.inside.iter().any(|(s, _)| *s == u8::MAX)
                    {
                        zone.inside.push((u8::MAX, 1.4));
                        self.damage_spar_bot(team as usize, zone.raw * 0.65);
                        self.apply_control_spar(
                            owner,
                            Some(Control { kind: EffectKind::Knock, seconds: 0.35, strength: 2.8 }),
                            at, events,
                        );
                        bumped = true;
                    }
                }
                if bumped {
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":"spring_bumper",
                        "seat":seat,"x":at.0,"z":at.1,"radius":zone.radius}));
                }
            }
            ZoneKind::BuriedBone => {
                // Proximity ward-trap: reveals nearby enemy champions every 0.5s.
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    for victim in self.champions_near(team, true, at, zone.radius + 1.5) {
                        self.players[victim].effects.apply(Effect::new(
                            EffectKind::Reveal, Some(seat), 0, 1.0, 0.0,
                        ));
                    }
                }
            }
            ZoneKind::BoneTerritory => {
                // Marrow inside R Territory gains +40% Attack Speed, Braced tenacity, and rapid Q resets!
                if self.owner_active(owner) {
                    let op = (self.players[owner].runner.x, self.players[owner].runner.z);
                    if (op.0 - at.0).hypot(op.1 - at.1) <= zone.radius + 0.5 {
                        self.players[owner].effects.apply(Effect::new(
                            EffectKind::Rallied, Some(seat), 3, 0.45, 0.40,
                        ));
                        self.players[owner].effects.apply(Effect::new(
                            EffectKind::Braced, Some(seat), 3, 0.45, 0.35,
                        ));
                        self.players[owner].cooldown[0] = (self.players[owner].cooldown[0] - dt * 1.8).max(0.0);
                        self.players[owner].kit.dig_cd = 0.0;
                    }
                }
                // Boundary fear/knockback: enemies crossing the outer spectral bone fence are feared back toward center!
                for (_, cd) in &mut zone.inside {
                    *cd -= dt;
                }
                zone.inside.retain(|(_, cd)| *cd > 0.0);
                let mut fenced = false;
                for victim in self.champions_near(team, true, at, zone.radius + 0.95) {
                    let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let dist = (vp.0 - at.0).hypot(vp.1 - at.1);
                    if dist < zone.radius - 0.85 {
                        continue;
                    }
                    let vseat = self.players[victim].seat;
                    if zone.inside.iter().any(|(s, _)| *s == vseat) {
                        continue;
                    }
                    zone.inside.push((vseat, 1.25));
                    let (ix, iz) = (at.0 - vp.0, at.1 - vp.1);
                    let d = ix.hypot(iz).max(0.01);
                    let inward = (ix / d * 2.6, iz / d * 2.6);
                    self.ability_strike(
                        owner, victim, 3, zone.raw * 0.35,
                        Some(Control { kind: EffectKind::Knock, seconds: 0.45, strength: 2.6 }),
                        inward, events,
                    );
                    self.players[victim].effects.apply(Effect::new(
                        EffectKind::Slow, Some(seat), 3, 0.85, 0.40,
                    ));
                    fenced = true;
                }
                if fenced || zone.pulse >= 1.0 {
                    if zone.pulse >= 1.0 { zone.pulse -= 1.0; }
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":"bone_territory",
                        "seat":seat,"x":at.0,"z":at.1,"radius":zone.radius}));
                }
            }
            ZoneKind::SnowPile => {
                // Sno walks over a dropped Snow Pile to absorb +20 Snow Mass & heal!
                if self.active_in_arena(owner) {
                    let op = (self.players[owner].runner.x, self.players[owner].runner.z);
                    if (op.0 - at.0).hypot(op.1 - at.1) <= zone.radius + 0.9 {
                        self.players[owner].kit.snow_mass = (self.players[owner].kit.snow_mass + 20.0).min(100.0);
                        let heal = 30.0 + 0.03 * self.players[owner].stats().health;
                        self.heal(owner, heal);
                        zone.left = 0.0;
                        events.push(json!({"kind":"crownfall_passive","passive":"snow_mass",
                            "seat":seat,"x":at.0,"z":at.1,"mass":self.players[owner].kit.snow_mass.round() as u32}));
                    }
                }
            }
            ZoneKind::SnoSlush => {
                // Slippery melted slush patch: slows enemies inside by 30%!
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    for victim in self.champions_near(team, true, at, zone.radius) {
                        self.players[victim].effects.apply(Effect::new(
                            EffectKind::Slow, Some(seat), TAG_PASSIVE, 0.75, 0.30,
                        ));
                    }
                }
            }
            ZoneKind::InkPuddle => {
                // Velor's persistent Ink Puddle: grants +25% MS & camouflage to Velor (in passives.rs),
                // AND slows enemies (30%) walking through the painted ink!
                if zone.pulse >= 0.45 {
                    zone.pulse -= 0.45;
                    let slow = Control { kind: EffectKind::Slow, seconds: 0.75, strength: 0.30 };
                    for victim in self.champions_near(team, true, at, zone.radius) {
                        self.apply_control(victim, Some(owner), 1, slow, (0.0, 0.0), events);
                    }
                    if self.time < DRAFT {
                        let spar = &self.spar[team as usize];
                        if (spar.x - at.0).hypot(spar.z - at.1) <= zone.radius + 0.4 {
                            self.slow_spar(owner, 0.75);
                        }
                    }
                }
            }
            ZoneKind::MothShadow => {}
            ZoneKind::WildHive => {
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    let tick_dmg = zone.raw * 0.22;
                    for victim in self.champions_near(team, true, at, zone.radius) {
                        self.ability_strike(owner, victim, 2, tick_dmg, Some(Control {
                            kind: EffectKind::Slow, seconds: 0.8, strength: 0.30,
                        }), (0.0, 0.0), events);
                    }
                    if self.time >= DRAFT {
                        self.blast_pets(owner, at, zone.radius, tick_dmg, None, events);
                    } else {
                        let spar = &self.spar[team as usize];
                        if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                            self.damage_spar_bot(team as usize, tick_dmg);
                            self.slow_spar(owner, 0.8);
                        }
                    }
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":zone.kind.code(),
                        "id":zone.id,"x":at.0,"z":at.1,"radius":zone.radius}));
                }
            }
            ZoneKind::WebCanopy => {
                for victim in self.champions_near(team, true, at, zone.radius) {
                    if !self.players[victim].effects.untouchable() {
                        self.players[victim].effects.apply(Effect::new(EffectKind::Slow, Some(seat),
                            3, 0.4, 0.35));
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                        self.slow_spar(owner, 0.4);
                    }
                }
                let active = self.active_in_arena(owner);
                let p = &mut self.players[owner];
                if active && (p.runner.x - at.0).hypot(p.runner.z - at.1) < zone.radius {
                    p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 3, 0.4, 0.28));
                    p.cooldown[2] = (p.cooldown[2] - dt * 1.5).max(0.0);
                }
            }
            ZoneKind::AcidGlob => {
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    let tick_dmg = zone.raw * 0.20;
                    for victim in self.champions_near(team, true, at, zone.radius) {
                        let landed = self.ability_strike(owner, victim, 0, tick_dmg, None, (0.0, 0.0), events);
                        if !landed.blocked && !landed.killed {
                            self.players[victim].effects.apply(Effect::new(EffectKind::Shred, Some(seat), 0, 2.0, 12.0));
                            self.mark(owner, victim, TAG_ACID, 4.0, 0.0, "acid", events);
                        }
                    }
                    if self.time >= DRAFT {
                        self.blast_pets(owner, at, zone.radius, tick_dmg, None, events);
                    } else {
                        let spar = &self.spar[team as usize];
                        if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                            self.damage_spar_bot(team as usize, tick_dmg);
                        }
                    }
                }
            }
            ZoneKind::AmberDeluge => {
                for victim in self.champions_near(team, true, at, zone.radius) {
                    if !self.players[victim].effects.untouchable() {
                        self.players[victim].effects.apply(Effect::new(EffectKind::Slow, Some(seat),
                            3, 0.4, 0.35));
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                        self.slow_spar(owner, 0.4);
                    }
                }
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    let tick_dmg = zone.raw * 0.18;
                    for victim in self.champions_near(team, true, at, zone.radius) {
                        let landed = self.ability_strike(owner, victim, 3, tick_dmg, None, (0.0, 0.0), events);
                        if !landed.blocked && !landed.killed {
                            self.mark(owner, victim, TAG_GLUE, 4.0, 0.0, "glue", events);
                        }
                    }
                    if self.time >= DRAFT {
                        self.blast_pets(owner, at, zone.radius, tick_dmg, None, events);
                    } else {
                        let spar = &self.spar[team as usize];
                        if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                            self.damage_spar_bot(team as usize, tick_dmg);
                        }
                    }
                }
            }
            ZoneKind::EclipseNova => {
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    zone.superheat_ticks = zone.superheat_ticks.saturating_add(1);
                    let ramp = 1.0 + 0.12 * f32::from(zone.superheat_ticks.min(5));
                    let tick_dmg = zone.raw * 0.14 * ramp;
                    self.hit_circle(owner, 3, at, zone.radius, tick_dmg, None, events);
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":zone.kind.code(),
                        "id":zone.id,"x":at.0,"z":at.1,"radius":zone.radius}));
                }
            }
            ZoneKind::MidnightToll => {
                for victim in self.champions_near(team, true, at, zone.radius) {
                    if !self.players[victim].effects.untouchable() {
                        self.players[victim].effects.apply(Effect::new(EffectKind::Slow, Some(seat),
                            3, 0.4, 0.45));
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                        self.slow_spar(owner, 0.4);
                    }
                }
            }
            ZoneKind::WaterPuddle => {
                for victim in self.champions_near(team, true, at, zone.radius) {
                    if !self.players[victim].effects.untouchable() {
                        self.players[victim].effects.apply(Effect::new(EffectKind::Slow, Some(seat),
                            1, 0.4, 0.25));
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius {
                        self.slow_spar(owner, 0.4);
                    }
                }
                let active = self.active_in_arena(owner);
                let p = &mut self.players[owner];
                if active && (p.runner.x - at.0).hypot(p.runner.z - at.1) < zone.radius {
                    p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 1, 0.4, 0.20));
                }
            }
            ZoneKind::DustBath => {
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    self.dust_bath_pulse(zone, events);
                }
            }
            ZoneKind::PrismCatch => {
                if self.players[owner].in_play() {
                    zone.x = self.players[owner].runner.x;
                    zone.z = self.players[owner].runner.z;
                } else {
                    zone.left = 0.0;
                }
            }
            ZoneKind::WormholePortal
            | ZoneKind::SilkBeacon
            | ZoneKind::SilkArena
            | ZoneKind::PuffClone
            | ZoneKind::ShadeShadow
            | ZoneKind::PrismMirror
            | ZoneKind::SpinBlade => {}
            ZoneKind::PlushStorm => {
                if zone.pulse >= PULSE {
                    zone.pulse -= PULSE;
                    self.plush_storm_pulse(zone, &spec, events);
                }
            }
            ZoneKind::PaintPool => {
                // Speeds Prismink & allies (+25% Haste) and slows enemies (-25% Slow).
                for ally in self.champions_near(team, false, at, zone.radius) {
                    self.players[ally].effects.apply(Effect::new(
                        EffectKind::Haste, Some(seat), 0, 0.45, 0.25,
                    ));
                }
                for victim in self.champions_near(team, true, at, zone.radius) {
                    self.players[victim].effects.apply(Effect::new(
                        EffectKind::Slow, Some(seat), 0, 0.45, 0.25,
                    ));
                }
            }
            ZoneKind::PaintCanvas => {
                // While Prismink stands on Masterpiece Canvas: +30% Movement Speed and 2x Q/W cooldown speed!
                if self.players[owner].in_play()
                    && (self.players[owner].runner.x - at.0).hypot(self.players[owner].runner.z - at.1) <= zone.radius
                {
                    let p = &mut self.players[owner];
                    p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 3, 0.45, 0.30));
                    p.cooldown[0] = (p.cooldown[0] - dt).max(0.0);
                    p.cooldown[1] = (p.cooldown[1] - dt).max(0.0);
                }
                // Pulses every 1.0s cycling Cyan (1) -> Magenta (2) -> Gold (3) to trigger constant Color-Mix!
                if zone.pulse >= 1.0 {
                    zone.pulse -= 1.0;
                    let color = (zone.superheat_ticks % 3) + 1;
                    zone.superheat_ticks = color;
                    let struck = self.hit_circle(owner, 3, at, zone.radius, zone.raw * 0.22, None, events);
                    for victim in struck {
                        self.apply_paint(owner, victim, color, events);
                    }
                    if self.time < DRAFT {
                        let spar = &self.spar[team as usize];
                        if (spar.x - at.0).hypot(spar.z - at.1) < zone.radius + 0.55 {
                            self.apply_paint_spar(owner, color, events);
                        }
                    }
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":"paint_canvas",
                        "id":zone.id,"x":at.0,"z":at.1,"radius":zone.radius,"variant":color}));
                }
            }
            ZoneKind::TeslaSpike => {
                // Voltbun Passive (`Arc Relay`): every 6.0s bounces crackling electricity between
                // linked Arc Nodes (up to 11.5u) and damages enemies caught in the beams or beside nodes!
                if zone.pulse >= ARC_NODE_PULSE {
                    zone.pulse -= ARC_NODE_PULSE;
                    self.pulse_arc_node(owner, zone.id, at, 1.0, false, 0, events);
                }
            }
            ZoneKind::BallLightning => {
                // Voltbun R (`Gigavolt Skyfall`): anchored high-voltage bombardment zone slamming down
                // 2 follow-up sky-to-ground lightning bolts + enemy cross-arcs every 0.55s!
                if zone.pulse >= 0.55 {
                    zone.pulse -= 0.55;
                    self.strike_gigavolt_skyfall(owner, at, zone.radius, zone.raw * 0.55, false, events);
                }
            }
            ZoneKind::TempestBeacon => {
                for ally in self.champions_near(team, false, at, zone.radius) {
                    self.players[ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                        1, 0.5, TEMPEST_BEACON_HASTE));
                }
                if self.time < DRAFT {
                    let p = &mut self.players[owner];
                    if (p.runner.x - at.0).hypot(p.runner.z - at.1) < zone.radius {
                        p.effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                            1, 0.5, TEMPEST_BEACON_HASTE));
                    }
                }
                if zone.pulse >= 0.9 {
                    zone.pulse -= 0.9;
                    self.hit_circle(owner, 1, at, zone.radius, zone.raw * 0.40, None, events);
                    events.push(json!({"kind":"crownfall_zone_pulse","zone":zone.kind.code(),
                        "id":zone.id,"x":at.0,"z":at.1,"radius":zone.radius}));
                }
            }
            _ => {}
        }
    }
    /// Focused target position for Valk's Clockwork Cannon (Target-Lock > nearest enemy champ > spar/minion).
    fn clock_turret_target_pos(&self, owner: usize, at: (f32, f32)) -> Option<(f32, f32)> {
        if !self.active_in_arena(owner) { return None; }
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        if let Some((_, p)) = self.players.iter().enumerate()
            .filter(|(i, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                && !self.hidden_from(owner, *i)
                && (p.runner.x - at.0).hypot(p.runner.z - at.1) <= TURRET_RANGE + 1.5)
            .min_by(|a, b| {
                let al = a.1.effects.find(EffectKind::Mark, Some(seat), TAG_TARGET_LOCK).is_some();
                let bl = b.1.effects.find(EffectKind::Mark, Some(seat), TAG_TARGET_LOCK).is_some();
                bl.cmp(&al).then_with(|| (a.1.runner.x - at.0).hypot(a.1.runner.z - at.1)
                    .total_cmp(&(b.1.runner.x - at.0).hypot(b.1.runner.z - at.1)))
            })
        {
            return Some((p.runner.x, p.runner.z));
        }
        if self.time < DRAFT {
            let spar = &self.spar[team as usize];
            if (spar.x - at.0).hypot(spar.z - at.1) <= TURRET_RANGE + 1.5 {
                return Some((spar.x, spar.z));
            }
        } else if let Some((_, m)) = self.minions.iter().enumerate()
            .filter(|(_, m)| m.team != team && m.hp > 0.0
                && m.camp.is_none_or(|(camp, _)| self.camps[usize::from(camp)].target.is_some())
                && (m.x - at.0).hypot(m.z - at.1) <= TURRET_RANGE + 1.5)
            .min_by(|a, b| (a.1.x - at.0).hypot(a.1.z - at.1)
                .total_cmp(&(b.1.x - at.0).hypot(b.1.z - at.1)))
        {
            return Some((m.x, m.z));
        }
        None
    }
    pub(super) fn fire_clock_turret(&mut self, owner: usize, at: (f32, f32), raw: f32,
        events: &mut Vec<Value>) -> Option<(f32, f32)> {
        if !self.active_in_arena(owner) { return None; }
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        let foe = self.players.iter().enumerate()
            .filter(|(i, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                && !self.hidden_from(owner, *i)
                && (p.runner.x - at.0).hypot(p.runner.z - at.1) <= TURRET_RANGE)
            .min_by(|a, b| {
                let al = a.1.effects.find(EffectKind::Mark, Some(seat), TAG_TARGET_LOCK).is_some();
                let bl = b.1.effects.find(EffectKind::Mark, Some(seat), TAG_TARGET_LOCK).is_some();
                bl.cmp(&al).then_with(|| (a.1.runner.x - at.0).hypot(a.1.runner.z - at.1)
                    .total_cmp(&(b.1.runner.x - at.0).hypot(b.1.runner.z - at.1)))
            })
            .map(|(i, _)| i);
        if let Some(victim) = foe {
            let (tx, tz) = (self.players[victim].runner.x, self.players[victim].runner.z);
            let locked = self.players[victim].effects
                .find(EffectKind::Mark, Some(seat), TAG_TARGET_LOCK).is_some();
            let dmg = if locked { raw * 1.25 } else { raw };
            self.ability_strike(owner, victim, 1, dmg, None, (0.0, 0.0), events);
            events.push(json!({"kind":"crownfall_zone_pulse","zone":"clock_turret",
                "seat":seat,"x":at.0,"z":at.1,"target_x":tx,"target_z":tz,"radius":TURRET_RANGE}));
            return Some((tx, tz));
        }
        if self.time >= DRAFT {
            let pet = self.minions.iter().enumerate()
                .filter(|(_, m)| m.team != team && m.hp > 0.0
                    && m.camp.is_none_or(|(camp, _)|
                        self.camps[usize::from(camp)].target.is_some())
                    && (m.x - at.0).hypot(m.z - at.1) <= TURRET_RANGE)
                .min_by(|a, b| (a.1.x - at.0).hypot(a.1.z - at.1)
                    .total_cmp(&(b.1.x - at.0).hypot(b.1.z - at.1)))
                .map(|(i, _)| i);
            if let Some(minion) = pet {
                let (tx, tz) = (self.minions[minion].x, self.minions[minion].z);
                self.damage_pet(minion, raw, Some(owner), events);
                self.scrap_salvage(owner);
                events.push(json!({"kind":"crownfall_zone_pulse","zone":"clock_turret",
                    "seat":seat,"x":at.0,"z":at.1,"target_x":tx,"target_z":tz,"radius":TURRET_RANGE}));
                return Some((tx, tz));
            }
        } else {
            let spar = &self.spar[team as usize];
            if (spar.x - at.0).hypot(spar.z - at.1) <= TURRET_RANGE {
                let (tx, tz) = (spar.x, spar.z);
                self.damage_spar_bot(team as usize, raw);
                self.scrap_salvage(owner);
                events.push(json!({"kind":"crownfall_zone_pulse","zone":"clock_turret",
                    "seat":seat,"x":at.0,"z":at.1,"target_x":tx,"target_z":tz,"radius":TURRET_RANGE}));
                return Some((tx, tz));
            }
        }
        None
    }
    pub(super) fn catalyst_hit_zones_along_bolt(&mut self, shot: &mut Skillshot,
        events: &mut Vec<Value>) {
        let owner = shot.owner;
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        let mut detonated = Vec::new();
        let mut step_acid = false;
        let mut step_smoke = false;
        let mut superheated = Vec::new();
        let mut kept = Vec::with_capacity(self.zones.len());
        for mut zone in std::mem::take(&mut self.zones) {
            if self.players[zone.owner].team == team && zone.left > 0.0
                && (zone.x - shot.x).hypot(zone.z - shot.z) <= zone.radius + 0.6 {
                if zone.kind == ZoneKind::AcidPool {
                    step_acid = true;
                    detonated.push((zone.x, zone.z, true, false));
                    continue;
                }
                if zone.kind == ZoneKind::SmokeCloud {
                    step_smoke = true;
                    detonated.push((zone.x, zone.z, false, true));
                    continue;
                }
                if zone.kind == ZoneKind::GrandElixir && !zone.done_pets.contains(&shot.id) {
                    zone.done_pets.push(shot.id);
                    zone.superheat_ticks = 4;
                    superheated.push(((zone.x, zone.z), zone.radius, zone.rank));
                }
            }
            kept.push(zone);
        }
        self.zones = kept;
        if detonated.is_empty() && superheated.is_empty() {
            return;
        }
        shot.chain_acid |= step_acid;
        shot.chain_smoke |= step_smoke;
        let dual = shot.chain_acid && shot.chain_smoke;
        let newly_dual = dual && !shot.empowered;
        if newly_dual {
            shot.empowered = true;
        }
        if self.players[owner].champ == SOOTWHISKER && self.players[owner].in_play() {
            let cap = self.players[owner].stats().mana;
            let p = &mut self.players[owner];
            p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_PASSIVE,
                VOLATILE_MIX_SECONDS, VOLATILE_MIX_HASTE));
            if newly_dual {
                p.mana = (p.mana + 25.0).min(cap);
                p.cooldown[2] = (p.cooldown[2] - 2.5).max(0.0);
            }
            events.push(json!({"kind":"crownfall_passive","passive":"volatile_mix","seat":seat,
                "x":p.runner.x,"z":p.runner.z}));
        }
        if step_smoke {
            let p = &mut self.players[owner];
            p.cooldown[0] = (p.cooldown[0] - 2.0).max(0.0);
            p.cooldown[1] = (p.cooldown[1] - 2.0).max(0.0);
        }
        let acid_dps = if shot.chain_acid {
            let q_spec = ability_spec(SOOTWHISKER, 0);
            let q_rank = self.players[owner].ranks[0].max(1);
            q_spec.damage_at(0, q_rank, &self.players[owner].stats()) * 0.60
        } else {
            0.0
        };
        let combo_stun = dual.then_some(Control {
            kind: EffectKind::Stun,
            seconds: 1.3,
            strength: 0.0,
        });
        let dmg_mult = if dual {
            1.30
        } else if step_acid {
            1.00
        } else {
            0.80
        };
        for (zx, zz, is_acid, is_smoke) in detonated {
            let zone_stun = if dual {
                combo_stun
            } else if is_acid {
                Some(Control { kind: EffectKind::Stun, seconds: 1.25, strength: 0.0 })
            } else {
                None
            };
            let touched = self.hit_circle(owner, 2, (zx, zz), 3.8, shot.damage * dmg_mult,
                zone_stun, events);
            for victim in touched {
                if !self.players[victim].in_play() { continue; }
                let e = &mut self.players[victim].effects;
                if is_acid || shot.chain_acid {
                    e.apply(Effect::new(EffectKind::Burn, Some(seat), 0, 3.0, acid_dps));
                    e.apply(Effect::new(EffectKind::Shred, Some(seat), 0, 3.0, 15.0));
                }
                if is_smoke || shot.chain_smoke {
                    e.apply(Effect::new(EffectKind::Slow, Some(seat), 1, 2.0, 0.28));
                    e.apply(Effect::new(EffectKind::Blunted, Some(seat), 1, 2.0, 0.30));
                }
            }
            if self.time < DRAFT {
                let team_idx = team as usize;
                let spar = &self.spar[team_idx];
                if (spar.x - zx).hypot(spar.z - zz) < 3.8 {
                    let had_burn = spar.burn > 0.0;
                    if is_acid { self.burn_spar(owner, 3.0); }
                    if is_acid || had_burn {
                        self.stun_spar(owner, if dual { 1.3 } else { 1.25 }, events);
                    }
                    if is_smoke {
                        self.slow_spar(owner, 2.0);
                        self.blunt_spar(owner, 2.0);
                    }
                }
            }
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SOOTWHISKER,"slot":2,
                "zone":"catalyst_boom","x":zx,"z":zz,"radius":3.8}));
        }
        let r_spec = ability_spec(SOOTWHISKER, 3);
        let stats = self.players[owner].stats();
        for (at, radius, rank) in superheated {
            let heal = r_spec.heal_at(3, rank, &stats);
            for ally in self.champions_near(team, false, at, radius) {
                self.kit_heal(owner, ally, heal, events);
            }
            self.hit_circle(owner, 2, at, radius, shot.damage * 0.80, None, events);
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SOOTWHISKER,"slot":2,
                "zone":"catalyst_boom","x":at.0,"z":at.1,"radius":radius}));
        }
    }
    fn detonate_catalyst(&mut self, owner: usize, raw: f32, at: (f32, f32),
        events: &mut Vec<Value>) {
        let mut detonated = Vec::new();
        let mut has_acid = false;
        let mut has_smoke = false;
        let mut superheated_r = false;
        let mut kept = Vec::with_capacity(self.zones.len());
        for mut zone in std::mem::take(&mut self.zones) {
            if zone.owner == owner
                && (zone.x - at.0).hypot(zone.z - at.1) <= CATALYST_CHAIN_RANGE {
                if matches!(zone.kind, ZoneKind::AcidPool | ZoneKind::SmokeCloud) {
                    if zone.kind == ZoneKind::AcidPool { has_acid = true; }
                    if zone.kind == ZoneKind::SmokeCloud { has_smoke = true; }
                    detonated.push((zone.x, zone.z));
                    continue;
                }
                if zone.kind == ZoneKind::GrandElixir {
                    zone.superheat_ticks = 4;
                    superheated_r = true;
                }
            }
            kept.push(zone);
        }
        self.zones = kept;
        if detonated.is_empty() && !superheated_r { return; }
        let seat = self.players[owner].seat;
        let dual = has_acid && has_smoke;
        if self.players[owner].champ == SOOTWHISKER && self.players[owner].in_play() {
            let cap = self.players[owner].stats().mana;
            let p = &mut self.players[owner];
            p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), TAG_PASSIVE,
                VOLATILE_MIX_SECONDS, VOLATILE_MIX_HASTE));
            if dual {
                p.mana = (p.mana + 25.0).min(cap);
                p.cooldown[2] = (p.cooldown[2] - 2.5).max(0.0);
            }
            events.push(json!({"kind":"crownfall_passive","passive":"volatile_mix","seat":seat,
                "x":p.runner.x,"z":p.runner.z}));
        }
        if has_smoke {
            let p = &mut self.players[owner];
            p.cooldown[0] = (p.cooldown[0] - 2.0).max(0.0);
            p.cooldown[1] = (p.cooldown[1] - 2.0).max(0.0);
        }
        let combo_stun = dual.then_some(Control {
            kind: EffectKind::Stun,
            seconds: 1.1,
            strength: 0.0,
        });
        let dmg_mult = if dual {
            1.30
        } else if has_acid {
            1.00
        } else {
            0.80
        };
        let acid_dps = if has_acid {
            let q_spec = ability_spec(SOOTWHISKER, 0);
            let q_rank = self.players[owner].ranks[0].max(1);
            q_spec.damage_at(0, q_rank, &self.players[owner].stats()) * 0.60
        } else {
            0.0
        };
        for (zx, zz) in detonated {
            let touched = self.hit_circle(owner, 2, (zx, zz), 3.8, raw * dmg_mult, combo_stun,
                events);
            for victim in touched {
                if !self.players[victim].in_play() { continue; }
                let e = &mut self.players[victim].effects;
                if has_acid {
                    e.apply(Effect::new(EffectKind::Burn, Some(seat), 0, 3.0, acid_dps));
                    e.apply(Effect::new(EffectKind::Shred, Some(seat), 0, 3.0, 15.0));
                }
                if has_smoke {
                    e.apply(Effect::new(EffectKind::Slow, Some(seat), 1, 2.0, 0.28));
                    e.apply(Effect::new(EffectKind::Blunted, Some(seat), 1, 2.0, 0.30));
                }
            }
            if self.time < DRAFT {
                let team = self.players[owner].team as usize;
                let spar = &self.spar[team];
                if (spar.x - zx).hypot(spar.z - zz) < 3.8 {
                    if has_acid {
                        self.burn_spar(owner, 3.0);
                    }
                    if has_smoke {
                        self.slow_spar(owner, 2.0);
                        self.blunt_spar(owner, 2.0);
                    }
                }
            }
            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SOOTWHISKER,"slot":2,
                "zone":"catalyst_boom","x":zx,"z":zz,"radius":3.8}));
        }
    }
    pub(super) fn step_zones(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.kind != 1 { return; }
        let mut kept = Vec::new();
        let mut catalysts = Vec::new();
        for mut zone in std::mem::take(&mut self.zones) {
            if !zone.landed {
                zone.delay -= dt;
                if zone.delay > 0.0 {
                    kept.push(zone);
                    continue;
                }
                zone.landed = true;
                self.zone_lands(&mut zone, &mut catalysts, events);
            }
            if zone.left <= 0.0 {
                self.zone_ends(&zone, events);
                continue;
            }
            self.zone_pulse(&mut zone, dt, events);
            if zone.kind != ZoneKind::WormholePortal {
                zone.left -= dt;
            }
            if zone.left > 0.0 {
                kept.push(zone);
            } else {
                self.zone_ends(&zone, events);
            }
        }
        // Zones cast while the others were stepping.
        kept.append(&mut self.zones);
        self.zones = kept;
        for (owner, raw, at) in catalysts {
            self.detonate_catalyst(owner, raw, at, events);
        }
        self.step_wormholes(dt, events);
        self.step_wave2(dt, events);
        self.step_wave3(dt, events);
        self.step_wave4(dt, events);
        self.step_wave5(dt, events);
        self.step_wave6(dt, events);
    }
    /// Controllable summons: Glassveil's Mirror Clone (Shaco) & Honeygrit's Grizzle (Annie).
    /// Walks toward commanded `zone.end` or chases enemies nearby, auto-attacks in melee,
    /// and (for Grizzle) burns nearby enemies with a honey-amber aura.
    /// Smoothly moves Prism's controllable E shadow (`VeilGhost`) toward its Alt+Right-Click waypoint.
    fn veil_ghost_step(&self, zone: &mut Zone, dt: f32) {
        let owner = zone.owner;
        if !self.players[owner].in_play() {
            zone.left = 0.0;
            return;
        }
        let owner_pos = (self.players[owner].runner.x, self.players[owner].runner.z);
        if (zone.x - owner_pos.0).hypot(zone.z - owner_pos.1) > 22.0 {
            zone.x = owner_pos.0;
            zone.z = owner_pos.1;
            zone.end = owner_pos;
            return;
        }
        let cur = (zone.x, zone.z);
        let (dx, dz) = (zone.end.0 - cur.0, zone.end.1 - cur.1);
        let dist = dx.hypot(dz);
        if dist > 0.22 {
            let speed = 6.2;
            let step = (speed * dt).min(dist);
            let next = (cur.0 + dx / dist * step, cur.1 + dz / dist * step);
            let moved = if self.time >= DRAFT {
                let blocked = self.layout().in_wall(next.0, next.1, 0.35);
                let cand = if blocked {
                    if !self.layout().in_wall(next.0, cur.1, 0.35) { (next.0, cur.1) }
                    else if !self.layout().in_wall(cur.0, next.1, 0.35) { (cur.0, next.1) }
                    else { cur }
                } else {
                    next
                };
                self.paths.keep_out(cand, cur)
            } else {
                self.layout().clamp_bounds(next)
            };
            zone.x = moved.0;
            zone.z = moved.1;
            zone.travelled = dx.atan2(dz);
        }
    }

    fn summon_step(&mut self, zone: &mut Zone, dt: f32, events: &mut Vec<Value>) {
        let owner = zone.owner;
        if self.players[owner].respawn > 0.0 || self.players[owner].busy
            || (zone.kind == ZoneKind::HiveTitan && zone.hp <= 0.0) {
            zone.left = 0.0;
            return;
        }
        zone.stun = (zone.stun - dt).max(0.0);
        zone.root = (zone.root - dt).max(0.0);
        zone.slow = (zone.slow - dt).max(0.0);
        if zone.stun > 0.0 {
            return;
        }
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        let is_clone = matches!(zone.kind, ZoneKind::MirrorClone | ZoneKind::BansheeClone);
        let owner_pos = (self.players[owner].runner.x, self.players[owner].runner.z);
        // Leash back to owner if far away (like Tibbers / Hallucinate).
        if (zone.x - owner_pos.0).hypot(zone.z - owner_pos.1) > 19.0 {
            zone.x = owner_pos.0;
            zone.z = owner_pos.1;
            zone.end = owner_pos;
        }
        let cur = (zone.x, zone.z);
        let playing = self.time >= DRAFT;
        // Pick target: enemy near commanded point `zone.end` first; once holding at waypoint, only engage foes in close range
        // so Alt+Click jukes and repositioning actually stay where commanded!
        let mut target_champ = self.players.iter().enumerate()
            .filter(|(idx, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                && !self.hidden_from(owner, *idx)
                && (p.runner.x - zone.end.0).hypot(p.runner.z - zone.end.1) < 2.2)
            .min_by(|a, b| (a.1.runner.x - zone.end.0).hypot(a.1.runner.z - zone.end.1)
                .total_cmp(&(b.1.runner.x - zone.end.0).hypot(b.1.runner.z - zone.end.1)))
            .map(|(idx, p)| (idx, (p.runner.x, p.runner.z)));
        let mut target_pet = if target_champ.is_none() && playing {
            self.minions.iter().enumerate()
                .filter(|(_, m)| m.team != team && m.hp > 0.0
                    && (m.x - zone.end.0).hypot(m.z - zone.end.1) < 2.0)
                .min_by(|a, b| (a.1.x - zone.end.0).hypot(a.1.z - zone.end.1)
                    .total_cmp(&(b.1.x - zone.end.0).hypot(b.1.z - zone.end.1)))
                .map(|(idx, m)| (idx, (m.x, m.z)))
        } else { None };
        let mut target_spar = if target_champ.is_none() && !playing {
            let spar = &self.spar[team as usize];
            ((spar.x - zone.end.0).hypot(spar.z - zone.end.1) < 2.2).then_some((spar.x, spar.z))
        } else { None };
        let near_waypoint = (cur.0 - zone.end.0).hypot(cur.1 - zone.end.1) < 1.0;
        let idle_leash = if is_clone { 2.4 } else { 5.8 };
        if near_waypoint && target_champ.is_none() && target_pet.is_none() && target_spar.is_none() {
            target_champ = self.players.iter().enumerate()
                .filter(|(idx, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                    && !self.hidden_from(owner, *idx)
                    && (p.runner.x - cur.0).hypot(p.runner.z - cur.1) < idle_leash)
                .min_by(|a, b| (a.1.runner.x - cur.0).hypot(a.1.runner.z - cur.1)
                    .total_cmp(&(b.1.runner.x - cur.0).hypot(b.1.runner.z - cur.1)))
                .map(|(idx, p)| (idx, (p.runner.x, p.runner.z)));
            if target_champ.is_none() && !playing {
                let spar = &self.spar[team as usize];
                if (spar.x - cur.0).hypot(spar.z - cur.1) < idle_leash {
                    target_spar = Some((spar.x, spar.z));
                }
            }
            if target_champ.is_none() && target_spar.is_none() && playing {
                target_pet = self.minions.iter().enumerate()
                    .filter(|(_, m)| m.team != team && m.hp > 0.0
                        && (m.x - cur.0).hypot(m.z - cur.1) < idle_leash)
                    .min_by(|a, b| (a.1.x - cur.0).hypot(a.1.z - cur.1)
                        .total_cmp(&(b.1.x - cur.0).hypot(b.1.z - cur.1)))
                    .map(|(idx, m)| (idx, (m.x, m.z)));
            }
        }
        let goal = target_champ.map(|(_, p)| p)
            .or(target_spar)
            .or(target_pet.map(|(_, p)| p))
            .unwrap_or(zone.end);
        let stop_gap = if target_champ.is_some() || target_spar.is_some() || target_pet.is_some() {
            1.45
        } else {
            0.25
        };
        let (dx, dz) = (goal.0 - cur.0, goal.1 - cur.1);
        let dist = dx.hypot(dz);
        if dist > stop_gap && zone.root <= 0.0 {
            let base_speed = match zone.kind {
                ZoneKind::BansheeClone => 6.4,
                ZoneKind::MirrorClone => 6.2,
                _ => 5.6,
            };
            let speed = if zone.slow > 0.0 { base_speed * 0.65 } else { base_speed };
            let step = (speed * dt).min(dist - stop_gap + 0.05).max(0.0);
            let next = (cur.0 + dx / dist * step, cur.1 + dz / dist * step);
            let moved = if playing {
                let blocked = self.layout().in_wall(next.0, next.1, 0.40);
                let cand = if blocked {
                    if !self.layout().in_wall(next.0, cur.1, 0.40) { (next.0, cur.1) }
                    else if !self.layout().in_wall(cur.0, next.1, 0.40) { (cur.0, next.1) }
                    else { cur }
                } else {
                    next
                };
                self.paths.keep_out(cand, cur)
            } else {
                self.layout().clamp_bounds(next)
            };
            zone.x = moved.0;
            zone.z = moved.1;
            zone.travelled = dx.atan2(dz);
            if target_champ.is_some() || target_spar.is_some() || target_pet.is_some() {
                zone.end = goal;
            }
        } else if dist > 0.05 {
            zone.travelled = dx.atan2(dz);
        }
        let pos = (zone.x, zone.z);
        // Grizzle blazing honey burn aura every 0.5s.
        if !is_clone && zone.pulse >= PULSE {
            zone.pulse -= PULSE;
            let burn_dmg = zone.raw * 0.14;
            for victim in self.champions_near(team, true, pos, 2.7) {
                self.deal_damage(victim, Hit::new(burn_dmg, DamageType::Magic,
                    Origin::Champion(owner), 3), events);
            }
            if playing {
                self.blast_pets(owner, pos, 2.7, burn_dmg, None, events);
            } else {
                let spar = &self.spar[team as usize];
                if (spar.x - pos.0).hypot(spar.z - pos.1) < 2.7 {
                    self.damage_spar_bot(team as usize, burn_dmg);
                }
            }
        }
        // Summon melee basic attack.
        zone.attack_cd = (zone.attack_cd - dt).max(0.0);
        if zone.attack_cd <= 0.0 {
            let atk_range = 2.4;
            let hit_dmg = match zone.kind {
                ZoneKind::BansheeClone => zone.raw * 0.30,
                ZoneKind::MirrorClone => zone.raw * 0.34,
                _ => zone.raw * 0.28,
            };
            let dmg_kind = if is_clone { DamageType::Magic } else { DamageType::Physical };
            let slow_ctrl = Control {
                kind: EffectKind::Slow,
                seconds: if is_clone { 0.9 } else { 1.0 },
                strength: if is_clone { 0.22 } else { 0.25 },
            };
            let mut swung = false;
            if let Some((victim, vpos)) = target_champ
                .filter(|(_, p)| (p.0 - pos.0).hypot(p.1 - pos.1) <= atk_range) {
                zone.travelled = (vpos.0 - pos.0).atan2(vpos.1 - pos.1);
                let landed = self.deal_damage(victim, Hit::new(hit_dmg, dmg_kind,
                    Origin::Champion(owner), 3), events);
                if !landed.blocked && !landed.killed {
                    self.apply_control(victim, Some(owner), 3, slow_ctrl, (0.0, 0.0), events);
                }
                swung = true;
            } else if let Some(spos) = target_spar
                .filter(|p| (p.0 - pos.0).hypot(p.1 - pos.1) <= atk_range) {
                zone.travelled = (spos.0 - pos.0).atan2(spos.1 - pos.1);
                self.damage_spar_bot(team as usize, hit_dmg);
                self.slow_spar(owner, slow_ctrl.seconds);
                swung = true;
            } else if let Some((minion, mpos)) = target_pet
                .filter(|(_, p)| (p.0 - pos.0).hypot(p.1 - pos.1) <= atk_range) {
                zone.travelled = (mpos.0 - pos.0).atan2(mpos.1 - pos.1);
                self.damage_pet(minion, hit_dmg, Some(owner), events);
                swung = true;
            }
            if swung {
                zone.attack_cd = if is_clone { 0.95 } else { 1.0 };
                events.push(json!({"kind":"crownfall_zone_pulse","zone":zone.kind.code(),
                    "seat":seat,"x":pos.0,"z":pos.1,"radius":zone.radius}));
            }
        }
    }
    /// Grimwail R Wild Haunt: autonomous scrambling ghost that darts around nearby enemies
    /// and fires reduced-power (45%) Death Shriek (Q) skillshots on its own.
    fn banshee_haunt_step(&mut self, zone: &mut Zone, dt: f32, events: &mut Vec<Value>) {
        let owner = zone.owner;
        if self.players[owner].respawn > 0.0 || self.players[owner].busy
            || (zone.kind == ZoneKind::HiveTitan && zone.hp <= 0.0) {
            zone.left = 0.0;
            return;
        }
        zone.stun = (zone.stun - dt).max(0.0);
        zone.root = (zone.root - dt).max(0.0);
        zone.slow = (zone.slow - dt).max(0.0);
        if zone.stun > 0.0 {
            return;
        }
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        let owner_pos = (self.players[owner].runner.x, self.players[owner].runner.z);
        if (zone.x - owner_pos.0).hypot(zone.z - owner_pos.1) > 20.0 {
            zone.x = owner_pos.0;
            zone.z = owner_pos.1;
            zone.end = owner_pos;
        }
        let cur = (zone.x, zone.z);
        let playing = self.time >= DRAFT;
        // Acquire nearest visible enemy champion (or spar bot in draft, else enemy minion).
        let target_champ = self.players.iter().enumerate()
            .filter(|(idx, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                && !self.hidden_from(owner, *idx)
                && (p.runner.x - cur.0).hypot(p.runner.z - cur.1) < 13.5)
            .min_by(|a, b| (a.1.runner.x - cur.0).hypot(a.1.runner.z - cur.1)
                .total_cmp(&(b.1.runner.x - cur.0).hypot(b.1.runner.z - cur.1)))
            .map(|(_, p)| (p.runner.x, p.runner.z));
        let target_spar = if target_champ.is_none() && !playing {
            let spar = &self.spar[team as usize];
            ((spar.x - cur.0).hypot(spar.z - cur.1) < 13.5).then_some((spar.x, spar.z))
        } else { None };
        let target_pet = if target_champ.is_none() && target_spar.is_none() && playing {
            self.minions.iter()
                .filter(|m| m.team != team && m.hp > 0.0
                    && (m.x - cur.0).hypot(m.z - cur.1) < 10.5)
                .min_by(|a, b| (a.x - cur.0).hypot(a.z - cur.1)
                    .total_cmp(&(b.x - cur.0).hypot(b.z - cur.1)))
                .map(|m| (m.x, m.z))
        } else { None };
        let foe = target_champ.or(target_spar).or(target_pet);
        let anchor = foe.unwrap_or(owner_pos);

        // Pick a fresh chaotic flank/orbit scramble point every ~0.85s or upon arriving.
        let wp_dist = (zone.end.0 - cur.0).hypot(zone.end.1 - cur.1);
        if zone.pulse >= 0.85 || wp_dist < 0.75 {
            zone.pulse = 0.0;
            zone.superheat_ticks = zone.superheat_ticks.wrapping_add(1);
            let step_n = zone.superheat_ticks;
            let base_ang = (cur.1 - anchor.1).atan2(cur.0 - anchor.0);
            let side = if step_n % 2 == 0 { 1.0f32 } else { -1.0f32 };
            let jitter = (f32::from(step_n) * 2.17).sin() * 0.45;
            let orbit_ang = base_ang + side * (1.05 + jitter);
            let orbit_r = match step_n % 3 {
                0 => 3.3,
                1 => 4.7,
                _ => 4.0,
            };
            let raw_wp = (anchor.0 + orbit_ang.cos() * orbit_r, anchor.1 + orbit_ang.sin() * orbit_r);
            zone.end = self.layout().clamp_bounds(raw_wp);
        }

        // Glide rapidly toward the scramble waypoint.
        let (dx, dz) = (zone.end.0 - cur.0, zone.end.1 - cur.1);
        let dist = dx.hypot(dz);
        if dist > 0.15 {
            let speed = 6.8;
            let step = (speed * dt).min(dist);
            let next = (cur.0 + dx / dist * step, cur.1 + dz / dist * step);
            let moved = if playing {
                let blocked = self.layout().in_wall(next.0, next.1, 0.40);
                let cand = if blocked {
                    if !self.layout().in_wall(next.0, cur.1, 0.40) { (next.0, cur.1) }
                    else if !self.layout().in_wall(cur.0, next.1, 0.40) { (cur.0, next.1) }
                    else { cur }
                } else {
                    next
                };
                self.paths.keep_out(cand, cur)
            } else {
                self.layout().clamp_bounds(next)
            };
            zone.x = moved.0;
            zone.z = moved.1;
            zone.travelled = dx.atan2(dz);
        }

        // Autonomously fire reduced-power (45%) Q Death Shriek skillshots at the acquired enemy!
        zone.attack_cd = (zone.attack_cd - dt).max(0.0);
        if zone.attack_cd <= 0.0 {
            let pos = (zone.x, zone.z);
            let q_spec = ability_spec(ECHOJAY, 0);
            if let Some(target) = foe.filter(|t| (t.0 - pos.0).hypot(t.1 - pos.1) <= q_spec.range) {
                let syaw = (target.0 - pos.0).atan2(target.1 - pos.1);
                zone.travelled = syaw;
                let stats = self.players[owner].stats();
                let q_rank = self.players[owner].ranks[0].max(1);
                let haunt_dmg = q_spec.damage_at(0, q_rank, &stats) * 0.45;
                self.launch_skillshot_from(
                    owner, 0, pos, syaw, q_spec.range * 0.92, haunt_dmg, None, false,
                );
                zone.attack_cd = 1.55;
                zone.pulse = 0.85; // Scramble right after firing!
                events.push(json!({"kind":"crownfall_echo_replay","seat":seat,
                    "slot":0,"x":pos.0,"z":pos.1}));
                events.push(json!({"kind":"crownfall_zone_pulse","zone":zone.kind.code(),
                    "seat":seat,"x":pos.0,"z":pos.1,"radius":1.5}));
            }
        }
    }
    pub(super) fn step_traps(&mut self, dt: f32, events: &mut Vec<Value>) {
        if self.kind != 1 { return; }
        let mut active = Vec::new();
        for mut trap in std::mem::take(&mut self.seed_traps) {
            trap.arm = (trap.arm - dt).max(0.0);
            trap.remaining -= dt;
            if trap.remaining <= 0.0 { continue; }
            if trap.arm > 0.0 {
                active.push(trap);
                continue;
            }
            let team = self.players[trap.owner].team;
            let spec = ability_spec(trap.champ, 1);
            let pod = trap.champ == 9;
            let pod_scale = trap.scale.max(1.0);
            let trigger = if pod { POD_TRIGGER * pod_scale } else { SNARE_TRIGGER };
            let blast_radius = if pod { spec.blast * pod_scale } else { spec.blast };
            let near = |x: f32, z: f32| (x - trap.x).hypot(z - trap.z) < trigger;
            let champion_near = self.players.iter().enumerate()
                .filter(|(_, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                    && near(p.runner.x, p.runner.z))
                .min_by(|a, b| (a.1.runner.x - trap.x).hypot(a.1.runner.z - trap.z)
                    .total_cmp(&(b.1.runner.x - trap.x).hypot(b.1.runner.z - trap.z)))
                .map(|(index, _)| index);
            let spar_near = self.time < DRAFT
                && near(self.spar[team as usize].x, self.spar[team as usize].z);
            // A camp creature at home does not set a pod off.
            let pet_near = pod && self.time >= DRAFT && self.minions.iter().any(|m|
                m.team != team && m.hp > 0.0 && near(m.x, m.z) && m.camp.is_none_or(|(camp, _)|
                    self.camps[usize::from(camp)].target.is_some()));
            if champion_near.is_none() && !spar_near && !pet_near {
                active.push(trap);
                continue;
            }
            if pod {
                let q_spec = ability_spec(9, 0);
                let q_rank = self.players[trap.owner].ranks[0].max(1);
                let burn_dps = q_spec.power_at(0, q_rank)
                    + SPORE_BURN_SPELL * self.players[trap.owner].stats().spell;
                let seat = self.players[trap.owner].seat;
                let pod_control = if pod_scale > 1.01 {
                    ability_spec(9, 2).control
                } else {
                    spec.control
                };
                for victim in self.hit_circle(trap.owner, 1, (trap.x, trap.z), blast_radius,
                    trap.damage, pod_control, events) {
                    if self.players[victim].in_play() {
                        self.players[victim].effects.apply(Effect::new(EffectKind::Burn,
                            Some(seat), 0, SPORE_BURN_SECONDS, burn_dps));
                    }
                }
                if self.time < DRAFT && (spar_near
                    || (self.spar[team as usize].x - trap.x)
                        .hypot(self.spar[team as usize].z - trap.z) < blast_radius) {
                    self.burn_spar(trap.owner, 2.5);
                    if let Some(Control { kind: EffectKind::Root, seconds, .. }) = pod_control {
                        self.root_spar(trap.owner, seconds);
                    }
                }
            } else if let Some(victim) = champion_near {
                let landed = self.ability_strike(trap.owner, victim, 1, trap.damage, spec.control,
                    (0.0, 0.0), events);
                if !landed.blocked {
                    let seat = self.players[trap.owner].seat;
                    self.players[victim].effects.apply(Effect::new(EffectKind::Reveal, Some(seat),
                        1, SNARE_REVEAL, 0.0));
                }
            } else {
                self.damage_spar_bot(team as usize, trap.damage);
                self.stun_spar(trap.owner, spec.stun_seconds(), events);
                if let Some(Control { kind: EffectKind::Root, seconds, .. }) = spec.control {
                    self.root_spar(trap.owner, seconds);
                }
            }
            events.push(json!({"kind":"pet_arena_blast",
                "seat":self.players[trap.owner].seat,"champ":trap.champ,"slot":1,
                "x":trap.x,"z":trap.z,"radius":blast_radius}));
        }
        // Traps planted while the others were stepping.
        active.append(&mut self.seed_traps);
        self.seed_traps = active;
    }
pub(super) const TRAVEL_LANTERN_ZIP: usize = 250;
pub(super) const TRAVEL_PUFF_E_BACK: usize = 251;

/// Moves a travelling champion along and, at the end, lands it.
    pub(super) fn step_travel(&mut self, index: usize, dt: f32, events: &mut Vec<Value>) -> bool {
        let Some(mut travel) = self.players[index].kit.travel else { return false };
        let p = &self.players[index];
        if p.respawn > 0.0 || p.busy || p.hp <= 0.0 {
            self.players[index].kit.travel = None;
            return false;
        }
        // Glimmerbell Rescue Lantern zip tracks Glimmerbell in flight so teammates land beside her.
        if travel.slot == Self::TRAVEL_LANTERN_ZIP {
            if let Some(owner_seat) = travel.target {
                if let Some(owner) = self.players.iter().position(|p| p.seat == owner_seat && p.in_play()) {
                    let (ox, oz) = (self.players[owner].runner.x, self.players[owner].runner.z);
                    let gap = (ox - travel.from.0).hypot(oz - travel.from.1);
                    if gap <= 24.0 && gap > 0.8 {
                        let to_yaw = (ox - travel.from.0).atan2(oz - travel.from.1);
                        travel.to = self.dash_end(travel.from, to_yaw, (gap - 0.8).max(0.2), true);
                        self.face_action(index, to_yaw);
                    }
                }
            }
        }
        // Nightlynx's Guardian Leap (W) and Phantom Lunge (E) track a moving target champion in flight.
        if self.players[index].champ == NIGHTLYNX && matches!(travel.slot, 1 | 2) {
            if let Some(target_seat) = travel.target.filter(|&s| s != u8::MAX) {
                if let Some(v) = self.players.iter().enumerate().position(|(i, p)| {
                    p.seat == target_seat
                        && p.in_play()
                        && !p.effects.untouchable()
                        && (p.team == self.players[index].team || !self.hidden_from(index, i))
                }) {
                    let (tx, tz) = (self.players[v].runner.x, self.players[v].runner.z);
                    let gap = (tx - travel.from.0).hypot(tz - travel.from.1);
                    let stop_gap = if travel.slot == 1 { 0.8 } else { 0.9 };
                    if gap <= 18.0 && gap > stop_gap {
                        let to_yaw = (tx - travel.from.0).atan2(tz - travel.from.1);
                        let cand = self.dash_end(travel.from, to_yaw, gap - stop_gap, true);
                        travel.to = if (cand.0 - tx).hypot(cand.1 - tz) <= 1.2 {
                            cand
                        } else {
                            self.dash_end(travel.from, to_yaw, gap, true)
                        };
                        self.face_action(index, to_yaw);
                    }
                }
            }
        }
        travel.left -= dt;
        let share = (1.0 - travel.left / travel.total.max(0.01)).clamp(0.0, 1.0);
        let p = &mut self.players[index];
        p.runner.x = travel.from.0 + (travel.to.0 - travel.from.0) * share;
        p.runner.z = travel.from.1 + (travel.to.1 - travel.from.1) * share;
        p.runner.vx = 0.0;
        p.runner.vz = 0.0;
        if travel.left > 0.0 {
            p.kit.travel = Some(travel);
            return true;
        }
        p.kit.travel = None;
        self.travel_lands(index, travel, events);
        true
    }
    fn travel_lands(&mut self, index: usize, travel: Travel, events: &mut Vec<Value>) {
        if travel.slot == Self::TRAVEL_LANTERN_ZIP {
            let p = &self.players[index];
            events.push(json!({"kind":"pet_arena_blast","seat":p.seat,"champ":GLIMMERBELL,
                "slot":2,"zone":"lantern_arrive","x":p.runner.x,"z":p.runner.z,"radius":1.8}));
            return;
        }
        if travel.slot == Self::TRAVEL_PUFF_E_BACK {
            let p = &self.players[index];
            events.push(json!({"kind":"pet_arena_blast","seat":p.seat,"champ":PUFFGUARD,
                "slot":2,"zone":"puff_e_land_back","x":p.runner.x,"z":p.runner.z,"radius":1.2}));
            return;
        }
        let p = &self.players[index];
        if p.respawn > 0.0 || p.busy || p.hp <= 0.0 {
            return;
        }
        let champ = self.players[index].champ;
        let spec = ability_spec(champ, travel.slot);
        let seat = self.players[index].seat;
        let slot = travel.slot as u8;
        match (champ, travel.slot) {
            (7, 2) => {
                let team = self.players[index].team;
                let level = self.players[index].level;
                let stats = self.players[index].stats();
                let marked = self.champions_near(team, true, travel.to, spec.blast).into_iter()
                    .filter(|&victim| self.players[victim].effects.remove_from(
                        EffectKind::Mark, Some(seat), TAG_SUNMARK))
                    .collect::<Vec<_>>();
                if !marked.is_empty() {
                    let splash_dmg = sunmark_bonus(level, &stats);
                    for victim in marked {
                        let vat = (self.players[victim].runner.x, self.players[victim].runner.z);
                        for target in self.champions_near(team, true, vat, 2.6) {
                            self.passive_hit(index, target, splash_dmg, DamageType::Physical, events);
                        }
                        if self.time >= DRAFT {
                            self.blast_pets(index, vat, 2.6, splash_dmg, None, events);
                        }
                        self.pop(index, victim, "sunmark", splash_dmg, events);
                    }
                    self.support_shield(index, index, 25.0 + 0.025 * stats.health, 3.0, 2);
                    // Popping Sunmark on Comet Pounce refunds 45% of E's cooldown and bursts Movement Speed!
                    self.players[index].cooldown[2] *= 0.55;
                    self.players[index].effects.apply(Effect::new(
                        EffectKind::Haste,
                        Some(seat),
                        2,
                        1.5,
                        0.22,
                    ));
                }
                self.hit_circle(index, slot, travel.to, spec.blast, travel.raw, spec.control,
                    events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":champ,
                    "slot":slot,"x":travel.to.0,"z":travel.to.1,"radius":spec.blast}));
            }
            (7, 3) => {
                // Supernova Meteor impact: massive crater damage + 1.15s vertical knock-up stun + brands Sunmark on all foes!
                let team = self.players[index].team;
                let meteor_cc = Some(Control { kind: EffectKind::Knock, seconds: 1.15, strength: 0.0 });
                let victims = self.champions_near(team, true, travel.to, spec.blast);
                for victim in victims {
                    self.ability_strike(index, victim, 3, travel.raw, meteor_cc, (0.0, 0.0), events);
                    if self.players[victim].in_play() {
                        self.mark(index, victim, TAG_SUNMARK, SUNMARK_SECONDS, 0.0, "sunmark", events);
                    }
                }
                if self.time < DRAFT {
                    let bot = &self.spar[team as usize];
                    if (bot.x - travel.to.0).hypot(bot.z - travel.to.1) <= spec.blast + 0.5 {
                        self.damage_spar_bot(team as usize, travel.raw);
                        self.apply_control_spar(index, meteor_cc, travel.to, events);
                    }
                } else {
                    self.blast_pets(index, travel.to, spec.blast, travel.raw, meteor_cc, events);
                }
                events.push(json!({
                    "kind": "pet_arena_blast",
                    "seat": seat,
                    "champ": 7,
                    "slot": 3,
                    "zone": "supernova_meteor",
                    "x": travel.to.0,
                    "z": travel.to.1,
                    "radius": spec.blast
                }));
            }
            (PUFFGUARD, 2) => {
                // Puffguard E arrived at skillshot location: whirlwind gun-spin + AoE stun, then jump back!
                let p = &mut self.players[index];
                p.kit.puff_e_spin_left = 0.42;
                p.kit.puff_e_spin_raw = travel.raw;
                let radius = spec.blast.max(2.3);
                let team = self.players[index].team;
                let mut hits = 0u8;
                for victim in self.champions_near(team, true, travel.to, radius) {
                    if !self.ability_strike(index, victim, 2, travel.raw, spec.control, (0.0, 0.0), events).blocked {
                        hits = hits.saturating_add(1);
                    }
                }
                if hits > 0 {
                    let p = &mut self.players[index];
                    p.kit.inflate = (p.kit.inflate + hits).min(3);
                    p.kit.inflate_left = 4.0;
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - travel.to.0).hypot(spar.z - travel.to.1) <= radius + 0.55 {
                        self.damage_spar_bot(team as usize, travel.raw);
                        self.stun_spar(index, spec.stun_seconds(), events);
                    }
                } else {
                    self.blast_pets(index, travel.to, radius, travel.raw, spec.control, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":PUFFGUARD,
                    "slot":2,"zone":"puff_e_spin","x":travel.to.0,"z":travel.to.1,"radius":radius}));
            }
            (1, 3) => {
                let shadow_pos = self.zones.iter()
                    .find(|z| z.owner == index && z.kind == ZoneKind::ShadeShadow)
                    .map(|z| (z.x, z.z));
                if travel.target == Some(u8::MAX) && self.time < DRAFT {
                    let team = self.players[index].team as usize;
                    let (sx, sz, hp) = (self.spar[team].x, self.spar[team].z, self.spar[team].hp);
                    let missing = (SPAR_HP - hp).max(0.0);
                    let rank = self.players[index].ranks[3].max(1);
                    let raw = travel.raw + missing * spec.power_at(3, rank);
                    self.damage_spar_bot(team, raw);
                    if let Some(wpos) = shadow_pos {
                        self.damage_spar_bot(team, raw * 0.45);
                        events.push(json!({
                            "kind": "pet_arena_blast", "seat": seat, "champ": 1, "slot": 3,
                            "zone": "shadow_final_cut",
                            "from_x": wpos.0, "from_z": wpos.1,
                            "x": sx, "z": sz, "radius": 3.4
                        }));
                    }
                    events.push(json!({"kind":"pet_arena_finisher","seat":seat,
                        "spar":team,"x":sx,"z":sz}));
                    return;
                }
                let Some(victim) = travel.target.and_then(|target| self.players.iter()
                    .position(|p| p.seat == target && p.in_play())) else { return };
                if distance(&self.players[index], &self.players[victim]) > 3.5 { return; }
                let target = &self.players[victim];
                let missing = (target.stats().health - target.hp).max(0.0);
                let rank = self.players[index].ranks[3].max(1);
                let raw = travel.raw + missing * spec.power_at(3, rank);
                let landed = self.ability_strike(index, victim, 3, raw, None, (0.0, 0.0), events);
                if landed.blocked { return; }
                let (victim_seat, x, z) = (self.players[victim].seat,
                    self.players[victim].runner.x, self.players[victim].runner.z);
                let mut killed = landed.killed;
                // Shadow R from W: active Living Shadow converges onto the R target for +45% execute damage!
                if let Some(wpos) = shadow_pos {
                    if !killed && self.players[victim].in_play() {
                        let echo = self.ability_strike(index, victim, 3, raw * 0.45, None, (0.0, 0.0), events);
                        killed = killed || echo.killed;
                    }
                    events.push(json!({
                        "kind": "pet_arena_blast", "seat": seat, "champ": 1, "slot": 3,
                        "zone": "shadow_final_cut",
                        "from_x": wpos.0, "from_z": wpos.1,
                        "x": x, "z": z, "radius": 3.4
                    }));
                }
                self.players[index].kit.final_cut = Some((victim_seat,
                    self.time + FINAL_CUT_WINDOW));
                if killed { self.final_cut_refund(index, victim_seat); }
                events.push(json!({"kind":"pet_arena_finisher","seat":seat,
                    "victim":victim_seat,"x":x,"z":z}));
            }
            (MIRETOAD, 2) => {
                let team = self.players[index].team;
                let mut mucus = false;
                for victim in self.champions_near(team, true, travel.to, spec.blast) {
                    let soggy = self.players[victim].effects.remove_from(
                        EffectKind::Mark, Some(seat), TAG_SOGGY);
                    let control = soggy.then_some(Control {
                        kind: EffectKind::Stun, seconds: 1.0, strength: 0.0,
                    });
                    let landed = self.ability_strike(index, victim, 2, travel.raw, control,
                        (0.0, 0.0), events);
                    if soggy && !landed.blocked {
                        mucus = true;
                        self.pop(index, victim, "soggy", 0.0, events);
                    }
                }
                if mucus {
                    self.trigger_thick_mucus(index, events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - travel.to.0).hypot(spar.z - travel.to.1) < spec.blast {
                        self.damage_spar_bot(team as usize, travel.raw);
                    }
                } else {
                    self.blast_pets(index, travel.to, spec.blast, travel.raw, None, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":MIRETOAD,
                    "slot":2,"zone":"belly_bounce","x":travel.to.0,"z":travel.to.1,
                    "radius":spec.blast}));
            }
            (6, 3) => {
                // Sno R (Glacier Drop): crash down into a cataclysmic blizzard avalanche, freezing enemies
                // for 1.5 s, spawning a 4.5 s winter storm (Whiteout), gaining +30 Mass & -50% damage taken!
                let team = self.players[index].team;
                let freeze = Some(Control { kind: EffectKind::Stun, seconds: 1.5, strength: 0.0 });
                self.hit_circle(index, 3, travel.to, spec.blast, travel.raw, freeze, events);
                self.players[index].kit.snow_mass = (self.players[index].kit.snow_mass + 30.0).min(100.0);
                self.players[index].effects.apply(Effect::new(
                    EffectKind::Braced, Some(seat), 3, 2.5, 0.50,
                ));
                let storm_dmg = travel.raw * 0.22;
                self.add_active_zone(index, ZoneKind::Whiteout, travel.to, spec.blast, 4.5, storm_dmg);
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - travel.to.0).hypot(spar.z - travel.to.1) < spec.blast + 0.55 {
                        self.damage_spar_bot(team as usize, travel.raw);
                        self.stun_spar(index, 1.5, events);
                    }
                } else {
                    self.blast_pets(index, travel.to, spec.blast, travel.raw, freeze, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":6,
                    "slot":3,"zone":"glacier_drop","x":travel.to.0,"z":travel.to.1,"radius":spec.blast}));
            }
            (RUMBLEHORN, 1) => {
                // Marrow W Recast (FETCH!): catch & destroy enemy projectiles along the sprint path,
                // then rip the embedded rib-bone out for 140% burst damage + 50% Slow!
                let team = self.players[index].team;
                let mut caught = 0u32;
                let mut keep = Vec::with_capacity(self.skillshots.len());
                for s in self.skillshots.drain(..) {
                    let is_enemy_shot = self.players.get(s.owner).is_some_and(|o| o.team != team)
                        && s.lock.is_none()
                        && s.slot != 4;
                    if is_enemy_shot {
                        let closest = closest_on_segment(travel.from, travel.to, (s.x, s.z));
                        if (s.x - closest.0).hypot(s.z - closest.1) <= 1.85 {
                            caught += 1;
                            continue;
                        }
                    }
                    keep.push(s);
                }
                self.skillshots = keep;
                if caught > 0 {
                    events.push(json!({"kind":"crownfall_passive","passive":"fetch_catch",
                        "seat":seat,"x":travel.to.0,"z":travel.to.1,"caught":caught}));
                }
                let embedded = self.players[index].kit.fetch_target;
                let spar_embedded = self.players[index].kit.fetch_spar;
                self.players[index].kit.fetch_left = 0.0;
                self.players[index].kit.fetch_target = None;
                self.players[index].kit.fetch_pos = None;
                self.players[index].kit.fetch_spar = false;
                let rip_dmg = travel.raw * 1.40;
                let rip_slow = Some(Control { kind: EffectKind::Slow, seconds: 1.8, strength: 0.50 });
                let mut hit_embedded = false;
                if let Some(victim) = embedded {
                    if self.players.get(victim).is_some_and(|p| p.team != team && p.in_play()) {
                        self.ability_strike(index, victim, 1, rip_dmg, rip_slow, (0.0, 0.0), events);
                        hit_embedded = true;
                    }
                }
                if !hit_embedded {
                    for victim in self.champions_near(team, true, travel.to, spec.blast + 0.45) {
                        self.ability_strike(index, victim, 1, rip_dmg, rip_slow, (0.0, 0.0), events);
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if spar_embedded || (spar.x - travel.to.0).hypot(spar.z - travel.to.1) < spec.blast + 0.6 {
                        self.damage_spar_bot(team as usize, rip_dmg);
                        self.apply_control_spar(index, rip_slow, travel.to, events);
                    }
                } else {
                    self.blast_pets(index, travel.to, spec.blast, rip_dmg, rip_slow, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":RUMBLEHORN,
                    "slot":1,"zone":"fetch_rip","x":travel.to.0,"z":travel.to.1,"radius":spec.blast}));
            }
            (RUMBLEHORN, 2) => {
                // Marrow E (Tug-of-War): clamp skeletal jaws onto the nearest enemy champion for 1.75s,
                // grounding & dragging them while both move at reduced speed!
                let team = self.players[index].team;
                let clamped_victim = self.champions_near(team, true, travel.to, spec.blast + 0.65)
                    .into_iter()
                    .min_by(|&a, &b| {
                        let pa = (self.players[a].runner.x, self.players[a].runner.z);
                        let pb = (self.players[b].runner.x, self.players[b].runner.z);
                        (pa.0 - travel.to.0).hypot(pa.1 - travel.to.1)
                            .total_cmp(&(pb.0 - travel.to.0).hypot(pb.1 - travel.to.1))
                    });
                if let Some(victim) = clamped_victim {
                    let landed = self.ability_strike(index, victim, 2, travel.raw, spec.control,
                        (0.0, 0.0), events);
                    if !landed.blocked {
                        let (vx, vz) = (self.players[victim].runner.x, self.players[victim].runner.z);
                        self.players[index].facing = (vx - travel.to.0).atan2(vz - travel.to.1);
                        self.players[index].kit.drag_victim = Some((victim, 1.75));
                        self.players[index].effects.apply(Effect::new(
                            EffectKind::Slow, Some(seat), 2, 1.75, 0.22,
                        ));
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    let (sx, sz) = (spar.x, spar.z);
                    if (sx - travel.to.0).hypot(sz - travel.to.1) < spec.blast + 0.65 {
                        self.players[index].facing = (sx - travel.to.0).atan2(sz - travel.to.1);
                        self.damage_spar_bot(team as usize, travel.raw);
                        self.apply_control_spar(index, spec.control, travel.to, events);
                        self.players[index].kit.drag_spar = Some((team as usize, 1.75));
                    }
                } else {
                    self.blast_pets(index, travel.to, spec.blast, travel.raw, spec.control, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":RUMBLEHORN,
                    "slot":2,"zone":"tug_clamp","x":travel.to.0,"z":travel.to.1,"radius":spec.blast}));
            }
            (IRONPAW, 3) => {
                self.players[index].kit.anvil_pos = None;
            }
            (GRITFANG, 2) => {
                let team = self.players[index].team;
                let (ox, oz) = (travel.to.0 - travel.from.0, travel.to.1 - travel.from.1);
                let dist = ox.hypot(oz);
                let (dx, dz) = if dist > 0.01 { (ox / dist, oz / dist) }
                    else { direction(self.players[index].facing) };
                let mut hit_champ = false;
                for victim in self.champions_near(team, true, travel.to, spec.blast + 0.45) {
                    let (vx, vz) = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let side = ((vx - travel.from.0) * dz - (vz - travel.from.1) * dx).signum();
                    let side = if side == 0.0 { 1.0 } else { side };
                    let push = spec.control.map_or((0.0, 0.0), |c| {
                        let speed = c.strength / c.seconds.max(0.01);
                        let nx = dz * side * 0.8 + dx * 0.6;
                        let nz = -dx * side * 0.8 + dz * 0.6;
                        let norm = nx.hypot(nz).max(0.01);
                        (nx / norm * speed, nz / norm * speed)
                    });
                    let landed = self.ability_strike(index, victim, 2, travel.raw, spec.control, push, events);
                    if !landed.blocked {
                        hit_champ = true;
                    }
                }
                if hit_champ {
                    self.players[index].effects.apply(Effect::new(EffectKind::Rallied, Some(seat), 2, 2.5, 0.25));
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - travel.to.0).hypot(spar.z - travel.to.1) < spec.blast {
                        self.damage_spar_bot(team as usize, travel.raw);
                        self.apply_control_spar(index, spec.control, travel.from, events);
                    }
                } else {
                    self.blast_pets(index, travel.to, spec.blast, travel.raw, spec.control, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GRITFANG,
                    "slot":2,"zone":"tunnel_rush","x":travel.to.0,"z":travel.to.1,
                    "radius":spec.blast}));
            }
            (GRITFANG, 3) => {
                self.hit_circle(index, 3, travel.to, spec.blast, travel.raw, spec.control, events);
                let p = &mut self.players[index];
                p.kit.fury_stacks = 5;
                p.kit.fury_left = 5.0;
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GRITFANG,
                    "slot":3,"zone":"apex_maul","x":travel.to.0,"z":travel.to.1,
                    "radius":spec.blast}));
            }
            (QUILLSTRIDE, 3) => {
                let team = self.players[index].team;
                let near_wall = self.time >= DRAFT && self.layout().in_wall(travel.to.0, travel.to.1, 2.2);
                let mut hit_any = false;
                for victim in self.champions_near(team, true, travel.to, spec.blast + 0.45) {
                    let vpos = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (vpos.0 - travel.to.0, vpos.1 - travel.to.1);
                    let gap = ox.hypot(oz).max(0.01);
                    let (kx, kz) = (ox / gap, oz / gap);
                    let mut ctrl = spec.control;
                    if near_wall {
                        if let Some(c) = &mut ctrl {
                            c.seconds += 0.35;
                        }
                    }
                    let landed = self.ability_strike(index, victim, 3, travel.raw, ctrl, (0.0, 0.0), events);
                    if !landed.blocked {
                        hit_any = true;
                        if !landed.killed && self.time >= DRAFT {
                            let nudged = self.layout().clamp_bounds((vpos.0 + kx * 1.0, vpos.1 + kz * 1.0));
                            if !self.layout().in_wall(nudged.0, nudged.1, 0.45) {
                                self.players[victim].runner.x = nudged.0;
                                self.players[victim].runner.z = nudged.1;
                            }
                        }
                    }
                }
                if hit_any {
                    let p = &mut self.players[index];
                    p.cooldown[0] *= 0.65;
                    p.cooldown[2] *= 0.65;
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - travel.to.0).hypot(spar.z - travel.to.1) < spec.blast {
                        self.damage_spar_bot(team as usize, travel.raw);
                        self.stun_spar(index, spec.stun_seconds(), events);
                    }
                } else {
                    self.blast_pets(index, travel.to, spec.blast, travel.raw, spec.control, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":QUILLSTRIDE,
                    "slot":3,"zone":"sky_shatter_drop","x":travel.to.0,"z":travel.to.1,
                    "radius":spec.blast}));
            }
            (TUSKRAM, 2) => {
                let team = self.players[index].team;
                let momentum_bonus = if self.players[index].kit.steam >= 70.0 { 1.20 } else { 1.0 };
                for victim in self.champions_near(team, true, travel.to, spec.blast + 0.45) {
                    let vpos = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (vpos.0 - travel.to.0, vpos.1 - travel.to.1);
                    let gap = ox.hypot(oz);
                    let (kx, kz) = if gap > 0.35 { (ox / gap, oz / gap) } else { direction(self.players[index].facing) };
                    let push = spec.control.map_or((0.0, 0.0), |c| {
                        let speed = c.strength / c.seconds.max(0.01);
                        (kx * speed, kz * speed)
                    });
                    self.ability_strike(index, victim, 2, travel.raw * momentum_bonus, spec.control, push, events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    let (ox, oz) = (spar.x - travel.to.0, spar.z - travel.to.1);
                    let gap = ox.hypot(oz);
                    if gap < spec.blast + 0.45 {
                        let (kx, kz) = if gap > 0.35 { (ox / gap, oz / gap) } else { direction(self.players[index].facing) };
                        self.damage_spar_bot(team as usize, travel.raw * momentum_bonus);
                        if let Some(c) = spec.control {
                            let speed = c.strength / c.seconds.max(0.01);
                            self.knock_spar(index, kx * speed, kz * speed, c.seconds);
                        }
                    }
                } else {
                    self.blast_pets(index, travel.to, spec.blast, travel.raw, spec.control, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":TUSKRAM,
                    "slot":2,"zone":"belly_flop","x":travel.to.0,"z":travel.to.1,
                    "radius":spec.blast}));
            }
            (TUSKRAM, 3) => {
                let team = self.players[index].team;
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && (gap_to_segment(travel.from, travel.to, (p.runner.x, p.runner.z)) < 1.5
                            || (p.runner.x - travel.to.0).hypot(p.runner.z - travel.to.1) < spec.blast))
                    .map(|(other, _)| other).collect::<Vec<_>>();
                for victim in victims {
                    self.ability_strike(index, victim, 3, travel.raw, spec.control, (0.0, 0.0), events);
                }
                if self.time < DRAFT {
                    self.damage_spar_segment(index, travel.from, travel.to, 1.5, spec.blast, travel.raw, spec.stun_seconds(), events);
                } else {
                    self.blast_pets(index, travel.to, spec.blast, travel.raw, spec.control, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":TUSKRAM,
                    "slot":3,"zone":"glacial_bulldoze","x":travel.to.0,"z":travel.to.1,
                    "radius":spec.blast}));
            }
            (VESPERWING, 2) => {
                let fspec = vesperwing_feral_spec(2);
                let in_beacon = self.zones.iter().any(|z| z.owner == index
                    && z.kind == ZoneKind::TempestBeacon && z.left > 0.0
                    && (z.x - travel.to.0).hypot(z.z - travel.to.1) <= z.radius + 0.6);
                let dmg = if in_beacon {
                    self.players[index].cooldown[3] = 0.0;
                    travel.raw * (1.0 + THUNDER_DIVE_OVERCHARGE)
                } else {
                    travel.raw
                };
                self.hit_circle(index, 2, travel.to, fspec.blast, dmg, fspec.control, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":VESPERWING,
                    "slot":2,"zone":"storm_talons","x":travel.to.0,"z":travel.to.1,
                    "radius":if in_beacon { fspec.blast * 1.25 } else { fspec.blast }}));
            }
            (NIGHTLYNX, 2) => {
                let team = self.players[index].team;
                let level = self.players[index].level;
                let stats = self.players[index].stats();
                let bonus = veil_bonus(level, &stats);
                let landing = (self.players[index].runner.x, self.players[index].runner.z);
                if travel.target == Some(u8::MAX) && self.time < DRAFT {
                    self.players[index].kit.veil_spar = 0.0;
                    self.players[index].kit.veil_spar_proc = false;
                    let missing = (SPAR_HP - self.spar[team as usize].hp).max(0.0);
                    let total = travel.raw + PHANTOM_LUNGE_MISSING * missing + bonus;
                    self.damage_spar_bot(team as usize, total);
                    self.trigger_veil_resonance(index, landing, events);
                } else if let Some(target_seat) = travel.target {
                    let Some(victim) = self.players.iter()
                        .position(|p| p.seat == target_seat && p.in_play() && !p.effects.untouchable())
                    else {
                        return;
                    };
                    if distance(&self.players[index], &self.players[victim]) > 3.6 {
                        return;
                    }
                    let target_max = self.players[victim].stats().health;
                    let missing = (target_max - self.players[victim].hp).max(0.0);
                    let raw = travel.raw + PHANTOM_LUNGE_MISSING * missing;
                    self.players[victim].effects.remove_from(EffectKind::Mark, Some(seat), TAG_VEIL);
                    let landed = self.ability_strike(index, victim, 2, raw, None, (0.0, 0.0), events);
                    self.pop(index, victim, "veil", bonus, events);
                    let mut killed = landed.killed;
                    if !landed.blocked && !landed.killed {
                        killed |= self.passive_hit(index, victim, bonus, DamageType::Physical, events).killed;
                    }
                    if killed {
                        self.players[index].cooldown[2] = self.players[index].cooldown[2].min(1.0);
                    }
                    self.trigger_veil_resonance(index, landing, events);
                } else if let Some((pet_id, _)) = self.players[index].kit.veil_pet.take() {
                    if let Some(minion) = self.minions.iter()
                        .position(|m| m.id == pet_id && m.hp > 0.0 && m.team != team)
                    {
                        let m = &self.minions[minion];
                        let missing_bonus = (PHANTOM_LUNGE_MISSING * (m.max_hp - m.hp).max(0.0))
                            .min(PHANTOM_LUNGE_PET_CAP);
                        let (mid, mx, mz) = (m.id, m.x, m.z);
                        events.push(json!({"kind":"crownfall_mark_pop","mark":"veil","seat":seat,
                            "pet":mid,"amount":bonus,"x":mx,"z":mz}));
                        if self.damage_pet(minion, travel.raw + missing_bonus + bonus, Some(index),
                            events)
                        {
                            self.players[index].cooldown[2] = self.players[index].cooldown[2].min(1.0);
                        }
                        self.trigger_veil_resonance(index, landing, events);
                    }
                }
            }
            (QUIRKYBILL, 2) => {
                let team = self.players[index].team;
                self.players[index].effects.apply(Effect::new(EffectKind::Haste, Some(seat), 2, 2.0, 0.25));
                for victim in self.champions_near(team, true, travel.to, spec.blast + 0.45) {
                    let vpos = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (vpos.0 - travel.to.0, vpos.1 - travel.to.1);
                    let gap = ox.hypot(oz);
                    let (kx, kz) = if gap > 0.01 { (ox / gap, oz / gap) } else { direction(self.players[index].facing) };
                    let push = spec.control.map_or((0.0, 0.0), |c| {
                        let speed = c.strength / c.seconds.max(0.01);
                        (kx * speed, kz * speed)
                    });
                    self.ability_strike(index, victim, 2, travel.raw, spec.control, push, events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - travel.to.0).hypot(spar.z - travel.to.1) < spec.blast {
                        self.damage_spar_bot(team as usize, travel.raw);
                        self.apply_control_spar(index, spec.control, travel.to, events);
                    }
                } else {
                    self.blast_pets(index, travel.to, spec.blast, travel.raw, spec.control, events);
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":QUIRKYBILL,
                    "slot":2,"zone":"burrow_tunnel","x":travel.to.0,"z":travel.to.1,
                    "radius":spec.blast}));
            }
            (CRAGBEAVER, 2) => {
                let team = self.players[index].team;
                let (ox, oz) = (travel.to.0 - travel.from.0, travel.to.1 - travel.from.1);
                let dist = ox.hypot(oz);
                let (dx, dz) = if dist > 0.01 { (ox / dist, oz / dist) }
                    else { direction(self.players[index].facing) };
                if travel.target == Some(u8::MAX) && self.time < DRAFT {
                    if let Some(c) = spec.control {
                        let speed = c.strength / c.seconds.max(0.01);
                        self.damage_spar_bot(team as usize, travel.raw);
                        self.knock_spar(index, dx * speed, dz * speed, c.seconds);
                    }
                } else {
                    let targeted = travel.target.and_then(|t| self.players.iter()
                        .position(|p| p.seat == t && p.in_play() && !p.effects.untouchable()
                            && distance(&self.players[index], p) <= 2.6));
                    let victim = targeted.or_else(|| self.champions_near(team, true, travel.to,
                        spec.blast).into_iter().min_by(|&a, &b|
                        distance(&self.players[a], &self.players[index])
                            .total_cmp(&distance(&self.players[b], &self.players[index]))));
                    if let (Some(victim), Some(c)) = (victim, spec.control) {
                        let speed = c.strength / c.seconds.max(0.01);
                        self.ability_strike(index, victim, 2, travel.raw, Some(c),
                            (dx * speed, dz * speed), events);
                    } else if self.time < DRAFT {
                        let spar = &self.spar[team as usize];
                        if (spar.x - travel.to.0).hypot(spar.z - travel.to.1) < spec.blast {
                            if let Some(c) = spec.control {
                                let speed = c.strength / c.seconds.max(0.01);
                                self.damage_spar_bot(team as usize, travel.raw);
                                self.knock_spar(index, dx * speed, dz * speed, c.seconds);
                            }
                        }
                    }
                }
                if self.time >= DRAFT {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team != team && m.hp > 0.0
                            && (m.x - travel.to.0).hypot(m.z - travel.to.1) < spec.blast
                            && !self.damage_pet(minion, travel.raw, Some(index), events) {
                            self.control_pet(minion, spec.control);
                        }
                    }
                }
            }
            (VESPERWING, 0) => {
                let fspec = vesperwing_feral_spec(0);
                let team = self.players[index].team;
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && gap_to_segment(travel.from, travel.to, (p.runner.x, p.runner.z)) < fspec.blast)
                    .map(|(other, _)| other).collect::<Vec<_>>();
                for victim in victims {
                    self.ability_strike(index, victim, 0, travel.raw, fspec.control, (0.0, 0.0), events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if gap_to_segment(travel.from, travel.to, (spar.x, spar.z)) < fspec.blast {
                        self.damage_spar_bot(team as usize, travel.raw);
                        self.apply_control_spar(index, fspec.control, travel.to, events);
                    }
                } else {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team != team && m.hp > 0.0
                            && gap_to_segment(travel.from, travel.to, (m.x, m.z)) < fspec.blast
                            && !self.damage_pet(minion, travel.raw, Some(index), events) {
                            self.control_pet(minion, fspec.control);
                        }
                    }
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":VESPERWING,
                    "slot":0,"zone":"sky_dive","x":travel.to.0,"z":travel.to.1,"radius":2.0}));
            }
            (KETTLESHELL, 2) => {
                let team = self.players[index].team;
                let (ox, oz) = (travel.to.0 - travel.from.0, travel.to.1 - travel.from.1);
                let dist = ox.hypot(oz);
                let (dx, dz) = if dist > 0.01 { (ox / dist, oz / dist) }
                    else { direction(self.players[index].facing) };
                let push_v = spec.control.map_or((0.0, 0.0), |c| {
                    if c.seconds > 0.0 { (dx * c.strength / c.seconds, dz * c.strength / c.seconds) }
                    else { (0.0, 0.0) }
                });
                let mut hit_any = false;
                for target in self.champions_near(team, true, travel.to, spec.blast) {
                    hit_any = true;
                    self.ability_strike(index, target, 2, travel.raw, spec.control, push_v, events);
                }
                if !hit_any {
                    for target in self.champions_near(team, true,
                        ((travel.from.0 + travel.to.0) * 0.5, (travel.from.1 + travel.to.1) * 0.5),
                        spec.blast * 0.85) {
                        self.ability_strike(index, target, 2, travel.raw, spec.control, push_v, events);
                    }
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - travel.to.0).hypot(spar.z - travel.to.1) <= spec.blast + 1.0 {
                        self.damage_spar_bot(team as usize, travel.raw);
                        self.apply_control_spar(index, spec.control, travel.from, events);
                    }
                }
                self.blast_pets(index, travel.to, spec.blast, travel.raw, spec.control, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":KETTLESHELL,
                    "slot":2,"zone":"crimp_slam","x":travel.to.0,"z":travel.to.1,"radius":spec.blast}));
            }
            (SNAPJAWS, 2) => {
                let rank = self.players[index].ranks[2].max(1);
                let stats = self.players[index].stats();
                let secs = spec.seconds_at(2, rank);
                let p = &mut self.players[index];
                p.cooldown[0] *= 0.50;
                p.effects.apply(Effect::new(EffectKind::Rallied, Some(seat), 2, secs, spec.power_at(2, rank)));
                let shield = spec.shield_at(2, rank, &stats, stats.health);
                self.kit_shield(index, index, shield, spec.shield_seconds, 2, events);
            }
            (QUILLSTRIDE, 2) => {
                let team = self.players[index].team;
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && (gap_to_segment(travel.from, travel.to, (p.runner.x, p.runner.z)) < 1.3
                            || (p.runner.x - travel.to.0).hypot(p.runner.z - travel.to.1) < 2.2))
                    .map(|(other, _)| other).collect::<Vec<_>>();
                for victim in victims {
                    let stomped = self.players[victim].effects.remove_from(EffectKind::Mark, Some(seat), TAG_STOMP);
                    let (raw, ctrl) = if stomped {
                        (travel.raw * 1.25, spec.control)
                    } else {
                        (travel.raw, Some(Control { kind: EffectKind::Slow, seconds: 1.0, strength: 0.25 }))
                    };
                    let landed = self.ability_strike(index, victim, 2, raw, ctrl, (0.0, 0.0), events);
                    if stomped && !landed.blocked {
                        self.pop(index, victim, "stomp", raw - travel.raw, events);
                    }
                }
                if self.time < DRAFT {
                    if self.damage_spar_segment(index, travel.from, travel.to, 1.3, 2.2, travel.raw, 0.0, events) {
                        self.apply_control_spar(index, spec.control, travel.from, events);
                    }
                } else {
                    self.blast_pets(index, travel.to, 2.2, travel.raw, None, events);
                }
            }
            (ECHOJAY, 1) => {
                let rank = self.players[index].ranks[1].max(1);
                let secs = spec.seconds_at(1, rank);
                let p = &mut self.players[index];
                p.kit.mirror_pos = Some(travel.to);
                p.effects.apply(Effect::new(EffectKind::Haste, Some(seat), 1, secs, spec.power_at(1, rank)));
                self.zones.retain(|z| !(z.owner == index && z.kind == ZoneKind::SoundMirror));
                self.add_active_zone(index, ZoneKind::SoundMirror, travel.to, 3.2, 5.0, 0.0);
            }
            (ECHOJAY, 2) => {
                let team = self.players[index].team;
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && (gap_to_segment(travel.from, travel.to, (p.runner.x, p.runner.z)) < 1.3
                            || (p.runner.x - travel.to.0).hypot(p.runner.z - travel.to.1) < spec.blast))
                    .map(|(other, _)| other).collect::<Vec<_>>();
                for victim in victims {
                    let echoed = self.players[victim].effects.remove_from(EffectKind::Mark, Some(seat), TAG_ECHO);
                    let raw = if echoed { travel.raw * 1.35 } else { travel.raw };
                    let landed = self.ability_strike(index, victim, 2, raw, spec.control, (0.0, 0.0), events);
                    if echoed && !landed.blocked {
                        self.pop(index, victim, "echo", raw - travel.raw, events);
                    } else if !landed.blocked && !landed.killed {
                        self.mark(index, victim, TAG_ECHO, 4.0, 0.0, "echo", events);
                        self.apply_control(victim, Some(index), 2, Control {
                            kind: EffectKind::Slow, seconds: 1.2, strength: 0.25,
                        }, (0.0, 0.0), events);
                    }
                }
                if self.time < DRAFT {
                    if self.damage_spar_segment(index, travel.from, travel.to, 1.3, spec.blast, travel.raw, 0.0, events) {
                        self.apply_control_spar(index, spec.control, travel.from, events);
                    }
                } else {
                    self.blast_pets(index, travel.to, spec.blast, travel.raw, None, events);
                }
            }
            (ECHOJAY, 3) => {
                let team = self.players[index].team;
                let landing = travel.to;
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":ECHOJAY,"slot":3,
                    "zone":"spirit_rush","x":landing.0,"z":landing.1,"radius":2.4}));
                let bolt_range = 6.5;
                let mut fired = 0usize;
                let mut champs: Vec<(usize, f32, (f32, f32), u8)> = self.players.iter().enumerate()
                    .filter(|(i, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                        && !self.hidden_from(index, *i))
                    .map(|(i, p)| (i, (p.runner.x - landing.0).hypot(p.runner.z - landing.1),
                        (p.runner.x, p.runner.z), p.seat))
                    .filter(|(_, d, _, _)| *d <= bolt_range)
                    .collect();
                champs.sort_by(|a, b| a.1.total_cmp(&b.1));
                for (_, _, pos, vseat) in champs.into_iter().take(3) {
                    self.launch_homing_bolt(index, 3, landing, pos, ShotLock::Champion(vseat), travel.raw);
                    fired += 1;
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    let spos = (spar.x, spar.z);
                    if (spos.0 - landing.0).hypot(spos.1 - landing.1) <= bolt_range {
                        while fired < 3 {
                            self.launch_homing_bolt(index, 3, landing, spos,
                                ShotLock::Spar(team as usize), travel.raw);
                            fired += 1;
                        }
                    }
                } else if fired < 3 {
                    let mut pets: Vec<(u32, f32, (f32, f32))> = self.minions.iter()
                        .filter(|m| m.team != team && m.hp > 0.0)
                        .map(|m| (m.id, (m.x - landing.0).hypot(m.z - landing.1), (m.x, m.z)))
                        .filter(|(_, d, _)| *d <= bolt_range)
                        .collect();
                    pets.sort_by(|a, b| a.1.total_cmp(&b.1));
                    for (pid, _, pos) in pets.into_iter().take(3 - fired) {
                        self.launch_homing_bolt(index, 3, landing, pos, ShotLock::Minion(pid), travel.raw);
                    }
                }
            }
            (FLICKERFANG, 2) => {
                self.hit_circle(index, 2, travel.to, spec.blast, travel.raw, None, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":FLICKERFANG,
                    "slot":2,"zone":"ambush_pounce","x":travel.to.0,"z":travel.to.1,"radius":spec.blast}));
            }
            (FLICKERFANG, 3) => {
                let Shape::Zone { radius, seconds } = spec.shape else { return };
                let team = self.players[index].team;
                let rank = self.players[index].ranks[3].max(1);
                let drop_at = travel.to;
                let blast = spec.blast.max(3.2);
                let power = spec.power_at(3, rank);
                for victim in self.champions_near(team, true, drop_at, blast + 0.45) {
                    let missing = (self.players[victim].stats().health - self.players[victim].hp).max(0.0);
                    let raw = travel.raw + power * missing;
                    self.ability_strike(index, victim, 3, raw, spec.control, (0.0, 0.0), events);
                }
                if self.time < DRAFT {
                    let spar = &self.spar[team as usize];
                    if (spar.x - drop_at.0).hypot(spar.z - drop_at.1) < blast {
                        let missing = (SPAR_HP - spar.hp).max(0.0);
                        let raw = travel.raw + power * missing;
                        self.damage_spar_bot(team as usize, raw);
                        self.stun_spar(index, spec.stun_seconds(), events);
                    }
                } else {
                    self.blast_pets(index, drop_at, blast, travel.raw, spec.control, events);
                }
                self.add_active_zone(index, ZoneKind::WebCanopy, drop_at, radius, seconds, 0.0);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":FLICKERFANG,
                    "slot":3,"zone":"canopy_drop","x":drop_at.0,"z":drop_at.1,"radius":blast}));
            }
            (PEBBLEPOP, 2) => {
                let team = self.players[index].team;
                let rank = self.players[index].ranks[2].max(1);
                let secs = spec.seconds_at(2, rank);
                self.players[index].effects.apply(Effect::new(EffectKind::Rallied, Some(seat), 2, secs, spec.power_at(2, rank)));
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && gap_to_segment(travel.from, travel.to, (p.runner.x, p.runner.z)) < 1.35)
                    .map(|(other, _)| other).collect::<Vec<_>>();
                let mut hit_pos: Option<(f32, f32)> = victims
                    .first()
                    .map(|&v| (self.players[v].runner.x, self.players[v].runner.z));
                for victim in victims {
                    self.ability_strike(index, victim, 2, travel.raw, None, (0.0, 0.0), events);
                }
                if self.time < DRAFT {
                    if self.damage_spar_segment(index, travel.from, travel.to, 1.35, 0.0, travel.raw, 0.0, events) {
                        let bot = &self.spar[team as usize];
                        hit_pos.get_or_insert((bot.x, bot.z));
                    }
                } else {
                    let had_pet = self.minions.iter().any(|m| {
                        m.team != team && m.hp > 0.0
                            && (m.x - travel.to.0).hypot(m.z - travel.to.1) < 1.8
                    });
                    self.blast_pets(index, travel.to, 1.8, travel.raw, None, events);
                    if had_pet {
                        hit_pos.get_or_insert(travel.to);
                    }
                }
                if let Some((hx, hz)) = hit_pos {
                    events.push(json!({
                        "kind": "pet_arena_blast",
                        "seat": seat,
                        "champ": PEBBLEPOP,
                        "slot": 2,
                        "zone": "belly_slide",
                        "x": hx,
                        "z": hz,
                        "radius": 1.8
                    }));
                }
            }
            (AXLBLOOM, 2) => {
                let team = self.players[index].team;
                let rank = self.players[index].ranks[2].max(1);
                let stats = self.players[index].stats();
                let heal = spec.heal_at(2, rank, &stats);
                let (ox, oz) = (travel.to.0 - travel.from.0, travel.to.1 - travel.from.1);
                let dist = ox.hypot(oz);
                let (dx, dz) = if dist > 0.01 { (ox / dist, oz / dist) }
                    else { direction(self.players[index].facing) };
                for ally in self.champions_near(team, false, travel.to, spec.blast + 0.5) {
                    let healed = self.kit_heal(index, ally, heal, events);
                    let target = &self.players[ally];
                    events.push(json!({"kind":"pet_arena_support","seat":seat,"target":target.seat,
                        "effect":"mend","healed":healed,"shielded":0.0,"x":target.runner.x,"z":target.runner.z}));
                }
                let spell_dmg = spec.damage_at(2, rank, &stats);
                for victim in self.champions_near(team, true, travel.to, spec.blast) {
                    let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (vp.0 - travel.to.0, vp.1 - travel.to.1);
                    let gap = ox.hypot(oz);
                    let (kx, kz) = if gap > 0.01 { (ox / gap, oz / gap) } else { (dx, dz) };
                    let knock = Control {
                        kind: EffectKind::Knock, seconds: 0.25, strength: 1.6,
                    };
                    if spell_dmg > 0.0 {
                        self.ability_strike(index, victim, 2, spell_dmg, Some(knock), (kx * 6.4, kz * 6.4), events);
                    } else {
                        self.apply_control(victim, Some(index), 2, knock, (kx * 6.4, kz * 6.4), events);
                    }
                }
                if spell_dmg > 0.0 {
                    if self.time >= DRAFT {
                        self.blast_pets(index, travel.to, spec.blast, spell_dmg, None, events);
                    } else {
                        let spar = &self.spar[team as usize];
                        if (spar.x - travel.to.0).hypot(spar.z - travel.to.1) <= spec.blast + 0.5 {
                            self.damage_spar_bot(team as usize, spell_dmg);
                            let (ox, oz) = (self.spar[team as usize].x - travel.to.0, self.spar[team as usize].z - travel.to.1);
                            let gap = ox.hypot(oz);
                            let (kx, kz) = if gap > 0.01 { (ox / gap, oz / gap) } else { (dx, dz) };
                            self.knock_spar(index, kx * 6.4, kz * 6.4, 0.25);
                        }
                    }
                }
            }
            (3, 2) => {
                let team = self.players[index].team;
                let (ox, oz) = (travel.to.0 - travel.from.0, travel.to.1 - travel.from.1);
                let dist = ox.hypot(oz);
                let (dx, dz) = if dist > 0.01 { (ox / dist, oz / dist) }
                    else { direction(self.players[index].facing) };
                let targeted = travel.target.and_then(|t| self.players.iter()
                    .position(|p| p.seat == t && p.in_play() && !p.effects.untouchable()
                        && distance(&self.players[index], p) <= 2.6));
                let victim = targeted.or_else(|| self.champions_near(team, true, travel.to, 1.8)
                    .into_iter().min_by(|&a, &b|
                        distance(&self.players[a], &self.players[index])
                            .total_cmp(&distance(&self.players[b], &self.players[index]))));
                let mut refunded_q = false;
                if let (Some(victim), Some(mut control)) = (victim, spec.control) {
                    let thorned = self.players[victim].effects.remove_from(EffectKind::Mark,
                        Some(seat), TAG_THORN);
                    if thorned {
                        control.strength = 1.2;
                    }
                    let speed = control.strength / control.seconds;
                    let landed = self.ability_strike(index, victim, 2, travel.raw, Some(control),
                        (dx * speed, dz * speed), events);
                    if thorned && !landed.blocked {
                        self.pop(index, victim, "thorn", 0.0, events);
                        self.players[index].cooldown[0] *= 0.70;
                        refunded_q = true;
                        if !landed.killed {
                            self.players[victim].effects.apply(Effect::new(EffectKind::Shred,
                                Some(seat), 2, 4.0, 15.0));
                            self.apply_control(victim, Some(index), 2, Control {
                                kind: EffectKind::Stun, seconds: 0.75, strength: 0.0,
                            }, (0.0, 0.0), events);
                        }
                    }
                } else if victim.is_none() && self.time < DRAFT {
                    if self.damage_spar_segment(index, travel.from, travel.to, 1.45, 2.0, travel.raw, 0.0, events) {
                        let thorned = self.spar[team as usize].thorn > 0.0;
                        let mut ctrl = spec.control;
                        if thorned {
                            self.spar[team as usize].thorn = 0.0;
                            if let Some(c) = &mut ctrl {
                                c.strength = 1.2;
                            }
                            self.players[index].cooldown[0] *= 0.70;
                            refunded_q = true;
                            self.stun_spar(index, 0.75, events);
                            let (sx, sz) = (self.spar[team as usize].x, self.spar[team as usize].z);
                            events.push(json!({
                                "kind": "pet_arena_blast", "seat": seat, "champ": 3, "slot": 2,
                                "zone": "bramble_reflect", "x": sx, "z": sz, "radius": 2.2
                            }));
                        }
                        self.apply_control_spar(index, ctrl, travel.from, events);
                    }
                }
                // Tremor Vault Fault Detonation: landing on an active Volatile Fault Line detonates
                // it early for a wider AoE knock-up, Armor/Resist shred, and Q cooldown refund!
                if let Some(fi) = self.zones.iter().position(|z|
                    z.owner == index
                        && z.kind == ZoneKind::BrambleFault
                        && z.superheat_ticks == 1
                        && z.done.is_empty()
                        && (z.x - travel.to.0).hypot(z.z - travel.to.1) <= z.radius + 1.2)
                {
                    let fault = self.zones.remove(fi);
                    self.erupt_bramble_fault(index, (fault.x, fault.z), fault.radius, fault.raw, true, events);
                    if !refunded_q {
                        self.players[index].cooldown[0] *= 0.70;
                    }
                }
            }
            (CINDERCLAW, 2) => {
                // Ignis E (Molten Surge): magma dash knocking foes aside, leaving a 3s Molten Trail
                // (40% slow + burn DoT), and granting Ignis +30% Movement Speed for 2.5s!
                let team = self.players[index].team;
                let from = travel.from;
                let landing = travel.to;
                let dx = landing.0 - from.0;
                let dz = landing.1 - from.1;
                let len = dx.hypot(dz).max(0.01);
                let (rx, rz) = (-dz / len, dx / len);
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && (gap_to_segment(from, landing, (p.runner.x, p.runner.z)) < 1.65
                            || (p.runner.x - landing.0).hypot(p.runner.z - landing.1) < spec.blast))
                    .map(|(other, _)| other).collect::<Vec<_>>();
                for victim in victims {
                    let vpos = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let side = if (vpos.0 - from.0) * rx + (vpos.1 - from.1) * rz >= 0.0 { 1.0 } else { -1.0 };
                    let push = (rx * side * 2.0 / 0.32, rz * side * 2.0 / 0.32);
                    self.ability_strike(index, victim, 2, travel.raw, spec.control, push, events);
                    self.ignis_ignite(index, victim, 20.0, events);
                }
                // Grant Ignis +30% bonus Movement Speed for 2.5s
                self.players[index].effects.apply(Effect::new(EffectKind::Haste, Some(seat), 2, 2.5, 0.30));
                // Drop 3s Molten Trail patch along the surge midpoint!
                let trail_pt = (from.0 + dx * 0.50, from.1 + dz * 0.50);
                self.add_active_zone(index, ZoneKind::MagmaPool, trail_pt, 2.25, 3.0, travel.raw * 0.50);
                if self.time >= DRAFT {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team != team && m.hp > 0.0
                            && (gap_to_segment(from, landing, (m.x, m.z)) < 1.65
                                || (m.x - landing.0).hypot(m.z - landing.1) < spec.blast) {
                            self.damage_pet(minion, travel.raw, Some(index), events);
                        }
                    }
                } else {
                    self.damage_spar_segment(
                        index, from, landing, 1.65, spec.blast, travel.raw, 0.0, events,
                    );
                    let spar = &self.spar[team as usize];
                    if gap_to_segment(from, landing, (spar.x, spar.z)) < 1.65
                        || (spar.x - landing.0).hypot(spar.z - landing.1) < spec.blast {
                        self.burn_spar(index, 3.5);
                        self.ignis_add_heat(index, 20.0, events);
                    }
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":CINDERCLAW,
                    "slot":2,"zone":"molten_surge","x":landing.0,"z":landing.1,"radius":spec.blast}));
            }
            (CINDERCLAW, 3) => {
                // Ignis R (Cataclysmic Inferno): volcanic glaive ground slam knocking up all foes,
                // scorching a 6s Inferno Field, and granting Maximum Heat (Overheat) + 25 Armor!
                let team = self.players[index].team;
                let landing = travel.to;
                for victim in self.champions_near(team, true, landing, spec.blast) {
                    self.ability_strike(index, victim, 3, travel.raw, spec.control, (0.0, 0.0), events);
                    self.ignis_ignite(index, victim, 25.0, events);
                }
                if self.time >= DRAFT {
                    self.blast_pets(index, landing, spec.blast, travel.raw, spec.control, events);
                } else {
                    let spar = &self.spar[team as usize];
                    if (spar.x - landing.0).hypot(spar.z - landing.1) < spec.blast {
                        self.damage_spar_bot(team as usize, travel.raw);
                        self.burn_spar(index, 4.0);
                    }
                }
                // Spawn 6s volcanic Inferno Field at slam point
                self.add_active_zone(index, ZoneKind::Caldera, landing, spec.blast, 6.0, travel.raw);
                // Grant Maximum Heat (instant 6s Overheat!) + 25 bonus Armor for 6s
                self.ignis_add_heat(index, 100.0, events);
                self.players[index].effects.apply(Effect::new(EffectKind::Fortify, Some(seat), 3, 6.0, 25.0));
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":CINDERCLAW,
                    "slot":3,"zone":"cataclysmic_inferno","x":landing.0,"z":landing.1,"radius":spec.blast}));
            }
            (KESTREL, 2) => {
                // Barnaby E (Flip & Tilt): dash on spring boots, knocking back enemies,
                // punting colliding Kinetic Spheres forward to STUN, and resetting E once on terrain/Bumper hit!
                let team = self.players[index].team;
                let (ddx, ddz) = (travel.to.0 - travel.from.0, travel.to.1 - travel.from.1);
                let actual_dist = ddx.hypot(ddz);
                let (fx, fz) = if actual_dist > 0.05 {
                    (ddx / actual_dist, ddz / actual_dist)
                } else {
                    direction(self.players[index].facing)
                };
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && (gap_to_segment(travel.from, travel.to, (p.runner.x, p.runner.z)) < 1.35
                            || (p.runner.x - travel.to.0).hypot(p.runner.z - travel.to.1) < spec.blast))
                    .map(|(other, _)| other).collect::<Vec<_>>();
                for victim in victims {
                    let vp = (self.players[victim].runner.x, self.players[victim].runner.z);
                    let (ox, oz) = (vp.0 - travel.to.0, vp.1 - travel.to.1);
                    let d = ox.hypot(oz).max(0.01);
                    let push = ((ox / d + fx) * 1.4, (oz / d + fz) * 1.4);
                    self.ability_strike(index, victim, 2, travel.raw, spec.control, push, events);
                }
                if self.time >= DRAFT {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team != team && m.hp > 0.0
                            && (gap_to_segment(travel.from, travel.to, (m.x, m.z)) < 1.35
                                || (m.x - travel.to.0).hypot(m.z - travel.to.1) < spec.blast) {
                            self.damage_pet(minion, travel.raw, Some(index), events);
                        }
                    }
                } else if self.damage_spar_segment(index, travel.from, travel.to, 1.35, spec.blast, travel.raw, 0.0, events) {
                    self.apply_control_spar(index, spec.control, travel.from, events);
                }
                // Flipper Punt: collide with any active Barnaby Kinetic Sphere -> punt forward & arm STUN!
                for shot in &mut self.skillshots {
                    if shot.owner == index && matches!(shot.slot, 0 | 3)
                        && gap_to_segment(travel.from, travel.to, (shot.x, shot.z)) <= 2.25
                    {
                        let spd = (shot.vx.hypot(shot.vz) * 1.35).clamp(24.0, 36.0);
                        shot.vx = fx * spd;
                        shot.vz = fz * spd;
                        shot.damage *= 1.15;
                        shot.remaining = shot.remaining.max(13.0);
                        shot.empowered = true;
                        shot.ricocheted = true;
                        shot.hit_champs.clear();
                        shot.hit_pets.clear();
                        shot.hit_spar = false;
                        events.push(json!({"kind":"crownfall_ricochet","seat":seat,"champ":KESTREL,
                            "slot":shot.slot,"id":shot.id,"x":shot.x,"z":shot.z,
                            "yaw":shot.vx.atan2(shot.vz),"punt":true}));
                    }
                }
                // Terrain / Bumper collision resets Flip & Tilt cooldown once!
                let layout = self.layout();
                let probe = (travel.to.0 + fx * 0.9, travel.to.1 + fz * 0.9);
                let clamped = layout.clamp_bounds(probe);
                let hit_wall = actual_dist < spec.dash - 0.55
                    || layout.in_wall(travel.to.0 + fx * 0.6, travel.to.1 + fz * 0.6, 0.35)
                    || (clamped.0 - probe.0).hypot(clamped.1 - probe.1) > 0.05
                    || self.walls.iter().any(|w| w.left > 0.0
                        && gap_to_segment((w.x0, w.z0), (w.x1, w.z1), travel.to) <= w.half_thick + 0.95);
                let hit_bumper = self.zones.iter().any(|z| z.owner == index
                    && z.kind == ZoneKind::SpringBumper && z.left > 0.0
                    && (z.x - travel.to.0).hypot(z.z - travel.to.1) <= z.radius + 1.15);
                if (hit_wall || hit_bumper) && !self.players[index].kit.flip_reset_used {
                    self.players[index].cooldown[2] = 0.0;
                    self.players[index].kit.flip_reset_used = true;
                    self.players[index].kit.flip_reset_cd = 6.0;
                    events.push(json!({"kind":"crownfall_passive","passive":"flip_reset",
                        "seat":seat,"x":travel.to.0,"z":travel.to.1}));
                }
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":KESTREL,
                    "slot":2,"zone":"flip_tilt","x":travel.to.0,"z":travel.to.1,"radius":spec.blast}));
            }
            (BOREALIS, 2) => {
                let team = self.players[index].team;
                let rank = self.players[index].ranks[2].max(1);
                let stats = self.players[index].stats();
                let landing = travel.to;
                let crossed_aurora = self.zones.iter().any(|z| self.players[z.owner].team == team
                    && z.left > 0.0
                    && matches!(z.kind, ZoneKind::AuroraVeil | ZoneKind::NorthernLights)
                    && gap_to_segment(travel.from, landing, (z.x, z.z)) <= z.radius);
                if crossed_aurora {
                    self.players[index].cooldown[2] *= 0.65;
                }
                let heal = spec.heal_at(2, rank, &stats);
                let w_spec = ability_spec(BOREALIS, 1);
                let w_rank = self.players[index].ranks[1].max(1);
                let w_shield = w_spec.shield_at(1, w_rank, &stats, stats.health);
                let allies = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team == team && p.in_play()
                        && gap_to_segment(travel.from, landing, (p.runner.x, p.runner.z)) < 2.6)
                    .map(|(ally, _)| ally).collect::<Vec<_>>();
                for ally in allies {
                    let healed = self.kit_heal(index, ally, heal, events);
                    if healed > 0.0 {
                        let target = &self.players[ally];
                        events.push(json!({"kind":"pet_arena_support","seat":seat,
                            "target":target.seat,"effect":"mend","healed":healed,
                            "shielded":0.0,"x":target.runner.x,"z":target.runner.z}));
                    }
                    if crossed_aurora {
                        self.players[ally].effects.remove_from(EffectKind::Shield, Some(seat), 1);
                        self.kit_shield(index, ally, w_shield, w_spec.shield_seconds, 1, events);
                    }
                }
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && gap_to_segment(travel.from, landing, (p.runner.x, p.runner.z)) < 1.6)
                    .map(|(other, _)| other).collect::<Vec<_>>();
                let mut consumed_starlit = false;
                for victim in victims {
                    let open = !self.players[victim].effects.untouchable();
                    let starlit = open && self.players[victim].effects.remove_from(
                        EffectKind::Mark, Some(seat), TAG_STARLIT);
                    let control = starlit.then_some(Control {
                        kind: EffectKind::Root, seconds: 1.25, strength: 0.0,
                    });
                    let landed = self.ability_strike(index, victim, 2, travel.raw, control,
                        (0.0, 0.0), events);
                    if starlit && !landed.blocked {
                        consumed_starlit = true;
                        self.pop(index, victim, "starlit", 0.0, events);
                    }
                }
                if consumed_starlit {
                    let starburst = 35.0 + 0.30 * stats.spell;
                    let healed = self.kit_heal(index, index, starburst, events);
                    if healed > 0.5 {
                        events.push(json!({"kind":"pet_arena_support","seat":seat,
                            "target":seat,"effect":"mend","healed":healed,
                            "shielded":0.0,"x":landing.0,"z":landing.1}));
                    }
                    let nearest_ally = self.players.iter().enumerate()
                        .filter(|(i, a)| *i != index && a.team == team && a.in_play()
                            && distance(a, &self.players[index]) <= WINTERS_GRACE_RANGE)
                        .min_by(|a, b| distance(a.1, &self.players[index])
                            .total_cmp(&distance(b.1, &self.players[index])))
                        .map(|(i, _)| i);
                    if let Some(ally) = nearest_ally {
                        let healed = self.kit_heal(index, ally, starburst, events);
                        if healed > 0.0 {
                            let target = &self.players[ally];
                            events.push(json!({"kind":"pet_arena_support","seat":seat,
                                "target":target.seat,"effect":"mend","healed":healed,
                                "shielded":0.0,"x":target.runner.x,"z":target.runner.z}));
                        }
                    }
                    self.players[index].cooldown[0] =
                        (self.players[index].cooldown[0] - 2.0).max(0.0);
                }
                if self.time >= DRAFT {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team != team && m.hp > 0.0
                            && gap_to_segment(travel.from, landing, (m.x, m.z)) < 1.6 {
                            self.damage_pet(minion, travel.raw, Some(index), events);
                        }
                    }
                } else {
                    self.damage_spar_segment(index, travel.from, landing, 1.6, 0.0, travel.raw, 0.0, events);
                }
            }
            (NIGHTLYNX, 1) => {
                let rank = self.players[index].ranks[1].max(1);
                let stats = self.players[index].stats();
                let shield = spec.shield_at(1, rank, &stats, stats.health);
                self.kit_shield(index, index, shield, spec.shield_seconds, 1, events);
                self.players[index].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                    1, GUARDIAN_HASTE_SECONDS, GUARDIAN_HASTE));
                if let Some(ally_seat) = travel.target {
                    if let Some(ally) = self.players.iter().position(|p| p.seat == ally_seat && p.in_play()) {
                        if distance(&self.players[index], &self.players[ally]) <= 6.0 {
                            let ally_shield = spec.shield_at(1, rank, &stats,
                                self.players[ally].stats().health);
                            self.kit_shield(index, ally, ally_shield, spec.shield_seconds, 1, events);
                            self.players[ally].effects.apply(Effect::new(EffectKind::Haste, Some(seat),
                                1, GUARDIAN_HASTE_SECONDS, GUARDIAN_HASTE));
                        }
                    }
                }
            }
            (DUSKQUILL, 2) => {
                let rank = self.players[index].ranks[2].max(1);
                let secs = spec.seconds_at(2, rank);
                let p = &mut self.players[index];
                p.kit.empower = secs;
                p.kit.quick = secs;
            }
            (NIGHTLYNX, 3) => {
                let team = self.players[index].team;
                let landing = travel.to;
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":NIGHTLYNX,
                    "slot":3,"zone":"eclipse_sever","x":landing.0,"z":landing.1,
                    "radius":spec.blast}));
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play()
                        && gap_to_segment(travel.from, landing, (p.runner.x, p.runner.z))
                            < ECLIPSE_SEVER_HALF_WIDTH)
                    .map(|(other, _)| other).collect::<Vec<_>>();
                let mut hit_champion = false;
                let mut resonated = false;
                for victim in victims {
                    let was_marked = self.players[victim].effects
                        .find(EffectKind::Mark, Some(seat), TAG_VEIL).is_some();
                    let raw = if was_marked {
                        travel.raw * (1.0 + ECLIPSE_SEVER_BONUS)
                    } else {
                        travel.raw
                    };
                    let landed = self.ability_strike(index, victim, 3, raw, None, (0.0, 0.0),
                        events);
                    if !landed.blocked {
                        hit_champion = true;
                        if was_marked {
                            resonated = true;
                        }
                    }
                }
                if resonated {
                    self.trigger_veil_resonance(index, landing, events);
                }
                if hit_champion {
                    self.players[index].cooldown[2] = 0.0;
                }
                if self.time >= DRAFT {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team != team && m.hp > 0.0
                            && gap_to_segment(travel.from, landing, (m.x, m.z))
                                < ECLIPSE_SEVER_HALF_WIDTH {
                            let pet_id = m.id;
                            let was_marked_pet = self.players[index].kit.veil_pet
                                .is_some_and(|(id, left)| id == pet_id && left > 0.0);
                            if was_marked_pet {
                                self.players[index].cooldown[2] = 0.0;
                            }
                            if !self.damage_pet(minion, travel.raw, Some(index), events) {
                                self.players[index].kit.veil_pet =
                                    Some((pet_id, VEIL_MARK_SECONDS));
                            }
                        }
                    }
                } else {
                    let spar_pos = (self.spar[team as usize].x, self.spar[team as usize].z);
                    if gap_to_segment(travel.from, landing, spar_pos) < ECLIPSE_SEVER_HALF_WIDTH {
                        let was_marked = self.players[index].kit.veil_spar > 0.0;
                        let raw = if was_marked {
                            travel.raw * (1.0 + ECLIPSE_SEVER_BONUS)
                        } else {
                            travel.raw
                        };
                        self.damage_spar_bot(team as usize, raw);
                        self.players[index].kit.veil_spar = VEIL_MARK_SECONDS;
                        self.players[index].kit.veil_spar_proc = true;
                        self.players[index].cooldown[2] = 0.0;
                        if was_marked && !resonated {
                            self.trigger_veil_resonance(index, landing, events);
                        }
                    }
                }
            }
            (5, 2) => {
                let rank = self.players[index].ranks[2].max(1);
                let p = &mut self.players[index];
                p.kit.quick = spec.seconds_at(2, rank);
                p.kit.charges = (p.kit.charges + 2).min(STATIC_MAX);
                p.kit.charges_left = STATIC_SECONDS;
            }
            (SLEETJAW, 2) => {
                // Velor E (Quill Lunge): dashes through enemies along line, applying Blot (5s) and
                // painting an Ink Puddle. Hitting a Blotted foe refunds 60% E CD and paints a trail puddle!
                let (seat, team) = (self.players[index].seat, self.players[index].team);
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                        && gap_to_segment(travel.from, travel.to, (p.runner.x, p.runner.z))
                            < TEAR_HALF_WIDTH)
                    .map(|(other, _)| other).collect::<Vec<_>>();
                let mut hit_blotted = false;
                for &victim in &victims {
                    let already = self.players[victim].effects
                        .find(EffectKind::Mark, Some(seat), TAG_RAKE).is_some();
                    if already {
                        hit_blotted = true;
                    }
                    let landed = self.ability_strike(index, victim, 2, travel.raw, None, (0.0, 0.0), events);
                    if !landed.blocked {
                        self.mark(index, victim, TAG_RAKE, 5.0, 0.0, "blot", events);
                    }
                }
                if self.time >= DRAFT {
                    for minion in 0..self.minions.len() {
                        let m = &self.minions[minion];
                        if m.team != team && m.hp > 0.0
                            && gap_to_segment(travel.from, travel.to, (m.x, m.z)) < TEAR_HALF_WIDTH {
                            self.damage_pet(minion, travel.raw, Some(index), events);
                        }
                    }
                } else {
                    let spar = &self.spar[team as usize];
                    let hit_spar = gap_to_segment(travel.from, travel.to, (spar.x, spar.z)) < TEAR_HALF_WIDTH;
                    self.damage_spar_segment(index, travel.from, travel.to, TEAR_HALF_WIDTH, 0.0, travel.raw, 0.0, events);
                    if hit_spar {
                        if self.players[index].kit.ink_blot_spar > 0.0 {
                            hit_blotted = true;
                        }
                        self.players[index].kit.ink_blot_spar = 5.0;
                    }
                }
                self.spawn_ink_puddle(index, travel.to, 2.2);
                if hit_blotted {
                    self.players[index].cooldown[2] *= 0.40;
                    let mid = ((travel.from.0 + travel.to.0) * 0.5, (travel.from.1 + travel.to.1) * 0.5);
                    self.spawn_ink_puddle(index, mid, 2.0);
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SLEETJAW,
                        "slot":2,"zone":"quill_reset","x":travel.to.0,"z":travel.to.1,"radius":2.4}));
                }
            }
            (SOOTBARREL, 2) => {
                // Gordie E (Power Skate): bladed hockey stride; hitting any foe or catching a Puck
                // refunds 50% cooldown and arms 20% Armor Shred on his next attack!
                let (seat, team) = (self.players[index].seat, self.players[index].team);
                let mut hit_any = self.players[index].kit.gordie_onetimer > 0;
                let victims = self.players.iter().enumerate()
                    .filter(|(_, p)| p.team != team && p.in_play() && !p.effects.untouchable()
                        && gap_to_segment(travel.from, travel.to, (p.runner.x, p.runner.z)) < 1.85)
                    .map(|(i, _)| i).collect::<Vec<_>>();
                for &v in &victims {
                    hit_any = true;
                    self.ability_strike(index, v, 2, travel.raw, None, (0.0, 0.0), events);
                }
                if self.time >= DRAFT {
                    for mi in 0..self.minions.len() {
                        let m = &self.minions[mi];
                        if m.team != team && m.hp > 0.0
                            && gap_to_segment(travel.from, travel.to, (m.x, m.z)) < 1.85 {
                            hit_any = true;
                            self.damage_pet(mi, travel.raw, Some(index), events);
                        }
                    }
                } else {
                    let sp = &self.spar[team as usize];
                    if gap_to_segment(travel.from, travel.to, (sp.x, sp.z)) < 1.85 {
                        hit_any = true;
                        self.damage_spar_bot(team as usize, travel.raw);
                    }
                }
                if hit_any {
                    let p = &mut self.players[index];
                    p.cooldown[2] *= 0.50;
                    p.kit.gordie_shred_next = 4.0;
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SOOTBARREL,
                        "slot":2,"zone":"power_skate","x":travel.to.0,"z":travel.to.1,"radius":2.4}));
                }
            }
            _ => {}
        }
    }
    /// Spawns a persistent 10s Ink Puddle for Velor (capped at 8 active puddles).
    pub(super) fn spawn_ink_puddle(&mut self, owner: usize, at: (f32, f32), radius: f32) {
        let owned: Vec<u32> = self.zones.iter()
            .filter(|z| z.owner == owner && z.kind == ZoneKind::InkPuddle)
            .map(|z| z.id)
            .collect();
        if owned.len() >= 8 {
            let oldest = owned[0];
            self.zones.retain(|z| z.id != oldest);
        }
        let clamped = self.layout().clamp_bounds(at);
        self.add_zone(owner, ZoneKind::InkPuddle, clamped, radius, 0.0, 10.0, 0.0);
    }
    /// Whether Velor is currently standing on one of his own Ink Puddles.
    pub(super) fn velor_on_ink(&self, index: usize) -> bool {
        let p = &self.players[index];
        let at = (p.runner.x, p.runner.z);
        self.zones.iter().any(|z| z.owner == index && z.kind == ZoneKind::InkPuddle
            && (z.x - at.0).hypot(z.z - at.1) <= z.radius + 0.45)
    }
    /// Ends Velor E (Shadow Submerged) early or on expiry, unleashing an AoE Ink Cleave + Blot + Ink Puddle!
    pub(super) fn emerge_velor_submerged(&mut self, index: usize, events: &mut Vec<Value>) {
        if self.players[index].kit.ink_submerged <= 0.0 { return; }
        let (seat, team, at, rank, stats) = {
            let p = &mut self.players[index];
            p.kit.ink_submerged = 0.0;
            p.effects.remove(EffectKind::Untouchable);
            p.effects.remove_from(EffectKind::Haste, Some(p.seat), 1);
            (p.seat, p.team, (p.runner.x, p.runner.z), p.kit.ink_submerge_rank.max(1), p.stats())
        };
        let spec = ability_spec(SLEETJAW, 1);
        let raw = spec.damage_at(1, rank, &stats);
        let radius = spec.blast.max(3.2);
        for victim in self.champions_near(team, true, at, radius) {
            let landed = self.ability_strike(index, victim, 1, raw, None, (0.0, 0.0), events);
            if !landed.blocked {
                self.mark(index, victim, TAG_RAKE, 5.0, 0.0, "blot", events);
            }
        }
        if self.time >= DRAFT {
            self.blast_pets(index, at, radius, raw, None, events);
        } else {
            let spar = &self.spar[team as usize];
            if (spar.x - at.0).hypot(spar.z - at.1) <= radius + 0.6 {
                self.damage_spar_bot(team as usize, raw);
                self.players[index].kit.ink_blot_spar = 5.0;
            }
        }
        self.spawn_ink_puddle(index, at, 2.4);
        self.reveal_actor(index);
        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":SLEETJAW,
            "slot":1,"zone":"ink_cleave","x":at.0,"z":at.1,"radius":radius}));
    }
    /// Sootwhisker R (Grand Equalizer): averages the HP% of every living champion
    /// (and Practice Yard sparring bot) inside the cauldron, then shifts extra HP%
    /// toward allies and away from enemies at Rank 2 (+6% / -6%) and Rank 3 (+12% / -12%).
    pub(super) fn trigger_alchemist_equalizer(
        &mut self,
        owner: usize,
        at: (f32, f32),
        radius: f32,
        rank: u8,
        events: &mut Vec<Value>,
    ) {
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        let mut inside: Vec<usize> = self.players.iter().enumerate()
            .filter(|&(i, p)| p.in_play()
                && !p.effects.untouchable()
                && self.same_duel_realm(i, Some(owner))
                && (p.runner.x - at.0).hypot(p.runner.z - at.1) <= radius)
            .map(|(i, _)| i)
            .collect();
        let include_spar = self.time < DRAFT && {
            let spar = &self.spar[team as usize];
            (spar.x - at.0).hypot(spar.z - at.1) <= radius
        };
        let count = inside.len() + usize::from(include_spar);
        if count < 2 {
            // Still emit visual feedback even if cast solo.
            events.push(json!({"kind":"crownfall_equalize","seat":seat,"team":team,
                "x":at.0,"z":at.1,"radius":radius,"avg":1.0,"bias":0.0}));
            return;
        }
        let mut sum_pct = 0.0_f32;
        for &idx in &inside {
            let max_hp = self.players[idx].stats().health.max(1.0);
            sum_pct += (self.players[idx].hp / max_hp).clamp(0.0, 1.0);
        }
        if include_spar {
            sum_pct += (self.spar[team as usize].hp / SPAR_HP).clamp(0.0, 1.0);
        }
        let avg = (sum_pct / count as f32).clamp(0.05, 1.0);
        let bias = match rank {
            1 => 0.0,
            2 => 0.04,
            _ => 0.07,
        };
        let mut affected = Vec::new();
        for idx in inside.drain(..) {
            let is_ally = self.players[idx].team == team;
            let target_pct = if is_ally {
                (avg + bias).clamp(0.05, 1.0)
            } else {
                (avg - bias).clamp(0.05, 1.0)
            };
            let max_hp = self.players[idx].stats().health.max(1.0);
            let old_hp = self.players[idx].hp;
            let raw_target_hp = (max_hp * target_pct).clamp(1.0, max_hp);
            // Cap equalization shift to ±22% max HP per target so low-HP Toxipaw cannot erase full-HP tanks
            let max_shift = max_hp * 0.22;
            let delta = (raw_target_hp - old_hp).clamp(-max_shift, max_shift);
            let new_hp = (old_hp + delta).clamp(1.0, max_hp);
            let applied_delta = if delta < -0.5 {
                if is_ally {
                    self.players[idx].hp = new_hp;
                    delta
                } else {
                    let loss = (-delta).min((old_hp - 1.0).max(0.0));
                    if loss > 0.0 {
                        let mut hit = Hit::new(loss, DamageType::True, Origin::Champion(owner), 3);
                        hit.proc = true;
                        hit.redirected = true;
                        let landed = self.deal_damage(idx, hit, events);
                        -(landed.health + landed.shield)
                    } else {
                        0.0
                    }
                }
            } else if delta > 0.5 {
                Self::heal_one(&mut self.players[idx], delta)
            } else {
                0.0
            };
            affected.push(json!({
                "seat": self.players[idx].seat,
                "x": self.players[idx].runner.x,
                "z": self.players[idx].runner.z,
                "delta": (applied_delta * 10.0).round() / 10.0,
            }));
        }
        if include_spar {
            let target_pct = (avg - bias).clamp(0.05, 1.0);
            let new_hp = (SPAR_HP * target_pct).clamp(1.0, SPAR_HP);
            let delta = new_hp - self.spar[team as usize].hp;
            self.spar[team as usize].hp = new_hp;
            affected.push(json!({
                "x": self.spar[team as usize].x,
                "z": self.spar[team as usize].z,
                "delta": (delta * 10.0).round() / 10.0,
            }));
        }
        events.push(json!({"kind":"crownfall_equalize","seat":seat,"team":team,
            "x":at.0,"z":at.1,"radius":radius,"avg":avg,"bias":bias,"affected":affected}));
    }

    /// Bunkercrab R (Prism Shell): blasts every mid-air projectile captured in the dome
    /// straight back toward Bunkercrab's current aim yaw (or fires a 3-shard prismatic volley
    /// if 0 enemy projectiles were caught).
    pub(super) fn release_prism_catch(
        &mut self,
        owner: usize,
        rank: u8,
        raw: f32,
        events: &mut Vec<Value>,
    ) {
        let p = &self.players[owner];
        let (seat, from, aim_yaw) = (p.seat, (p.runner.x, p.runner.z), p.facing);
        let amp = 1.15 + 0.10 * f32::from(rank.max(1));
        let mut caught_indices = Vec::new();
        for (i, shot) in self.skillshots.iter().enumerate() {
            if shot.caught_by.is_some_and(|(crab, _, _)| crab == owner) {
                caught_indices.push(i);
            }
        }
        let count = caught_indices.len();
        for (k, &idx) in caught_indices.iter().enumerate() {
            let spread = if count > 1 {
                (k as f32 - (count as f32 - 1.0) * 0.5) * 0.085
            } else {
                0.0
            };
            let yaw = aim_yaw + spread;
            let (dx, dz) = direction(yaw);
            let shot = &mut self.skillshots[idx];
            let speed = (shot.vx.hypot(shot.vz).max(20.0) * 1.25).min(36.0);
            shot.owner = owner;
            shot.caught_by = None;
            shot.lock = None;
            shot.deflected = true;
            shot.empowered = true;
            shot.x = from.0 + dx * 0.9;
            shot.z = from.1 + dz * 0.9;
            shot.vx = dx * speed;
            shot.vz = dz * speed;
            shot.damage = (shot.damage * amp).max(raw * 0.45);
            shot.remaining = 14.0;
            shot.hit_champs.clear();
            shot.hit_pets.clear();
            shot.hit_spar = false;
        }
        if count == 0 {
            // Baseline 3-shard prismatic shell volley so R always delivers punch in melee/practice.
            let shard_dmg = raw * 0.42;
            for offset in [-0.18_f32, 0.0, 0.18] {
                self.launch_skillshot_from(
                    owner, 3, from, aim_yaw + offset, 10.5, shard_dmg,
                    Some(Control { kind: EffectKind::Slow, seconds: 1.4, strength: 0.30 }),
                    false,
                );
                if let Some(s) = self.skillshots.last_mut() {
                    s.deflected = true;
                    s.empowered = true;
                }
            }
        }
        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":BUNKERCRAB,"slot":3,
            "zone":"prism_release","x":from.0,"z":from.1,"radius":4.0,"caught":count}));
    }

    /// Quirkybill R (Wormhole Gate): syncs paired portal coordinates and warps any champion
    /// (or Practice Yard spar bot) stepping into Portal A straight out of Portal B.
    pub(super) fn step_wormholes(&mut self, dt: f32, events: &mut Vec<Value>) {
        for p in &mut self.players {
            p.kit.portal_cd = (p.kit.portal_cd - dt).max(0.0);
        }
        for s in &mut self.spar {
            s.portal_cd = (s.portal_cd - dt).max(0.0);
        }
        // Group wormhole portal indices by owner (max 2 per Quirkybill).
        let mut pairs: Vec<(usize, usize, usize)> = Vec::new();
        for i in 0..self.zones.len() {
            if self.zones[i].kind != ZoneKind::WormholePortal { continue; }
            let owner = self.zones[i].owner;
            if let Some(j) = ((i + 1)..self.zones.len())
                .find(|&k| self.zones[k].kind == ZoneKind::WormholePortal && self.zones[k].owner == owner)
            {
                pairs.push((owner, i, j));
            } else {
                // Single unpaired portal: end == self so renderer knows it's waiting for pair.
                let pos = (self.zones[i].x, self.zones[i].z);
                self.zones[i].end = pos;
            }
        }
        for (_owner, i, j) in pairs {
            let a = (self.zones[i].x, self.zones[i].z);
            let b = (self.zones[j].x, self.zones[j].z);
            let yaw_a = self.zones[i].travelled;
            let yaw_b = self.zones[j].travelled;
            let rad = self.zones[i].radius;
            self.zones[i].end = b;
            self.zones[j].end = a;
            if (a.0 - b.0).hypot(a.1 - b.1) < 2.0 { continue; }
            let layout = self.layout();
            // Warp any living champion stepping into Portal A or Portal B (including Practice Yard before lock-in).
            for pi in 0..self.players.len() {
                let active = (self.players[pi].selected || self.time < DRAFT)
                    && self.players[pi].respawn <= 0.0
                    && !self.players[pi].busy;
                if !active
                    || self.players[pi].kit.portal_cd > 0.0
                    || self.players[pi].kit.swallowed_by.is_some()
                {
                    continue;
                }
                let pos = (self.players[pi].runner.x, self.players[pi].runner.z);
                let exit = if (pos.0 - a.0).hypot(pos.1 - a.1) <= rad {
                    Some((a, b, yaw_b))
                } else if (pos.0 - b.0).hypot(pos.1 - b.1) <= rad {
                    Some((b, a, yaw_a))
                } else {
                    None
                };
                if let Some((from_p, to_p, exit_yaw)) = exit {
                    let (dx, dz) = direction(exit_yaw);
                    let mut dest = (to_p.0 + dx * (rad + 0.35), to_p.1 + dz * (rad + 0.35));
                    if layout.in_wall(dest.0, dest.1, 0.35) || !layout.in_bounds(dest) {
                        dest = (to_p.0 + dx * 0.70, to_p.1 + dz * 0.70);
                    }
                    if layout.in_wall(dest.0, dest.1, 0.35) || !layout.in_bounds(dest) {
                        dest = to_p;
                    }
                    dest = layout.clamp_bounds(dest);
                    let seat = self.players[pi].seat;
                    self.players[pi].runner.x = dest.0;
                    self.players[pi].runner.z = dest.1;
                    self.players[pi].facing = exit_yaw;
                    self.players[pi].kit.portal_cd = 1.6;
                    self.players[pi].kit.travel = None;
                    // If the player clicked onto the entry portal to step into it, clear that move target
                    // so they emerge forward cleanly instead of turning around to walk back.
                    if let Some(crate::bout::ArenaOrder::Move { x, z }) = self.players[pi].orders.current {
                        if (x - from_p.0).hypot(z - from_p.1) <= rad + 0.9 {
                            self.players[pi].orders.current = None;
                        }
                    }
                    events.push(json!({"kind":"crownfall_portal_warp","seat":seat,
                        "from_x":from_p.0,"from_z":from_p.1,"to_x":dest.0,"to_z":dest.1}));
                }
            }
            // Also warp Practice Yard sparring bot if placed/knocked into a portal!
            if self.time < DRAFT {
                for team in 0..2 {
                    if self.spar[team].portal_cd > 0.0 { continue; }
                    let pos = (self.spar[team].x, self.spar[team].z);
                    let exit = if (pos.0 - a.0).hypot(pos.1 - a.1) <= rad {
                        Some((a, b, yaw_b))
                    } else if (pos.0 - b.0).hypot(pos.1 - b.1) <= rad {
                        Some((b, a, yaw_a))
                    } else {
                        None
                    };
                    if let Some((from_p, to_p, exit_yaw)) = exit {
                        let (dx, dz) = direction(exit_yaw);
                        let mut dest = (to_p.0 + dx * (rad + 0.35), to_p.1 + dz * (rad + 0.35));
                        if layout.in_wall(dest.0, dest.1, 0.35) || !layout.in_bounds(dest) {
                            dest = to_p;
                        }
                        self.spar[team].x = dest.0;
                        self.spar[team].z = dest.1;
                        self.spar[team].portal_cd = 2.0;
                        events.push(json!({"kind":"crownfall_portal_warp","spar":team,
                            "from_x":from_p.0,"from_z":from_p.1,"to_x":dest.0,"to_z":dest.1}));
                    }
                }
            }
        }
    }

    /// Tuskram R (Glacial Katamari): explodes the rolling snowball, dealing scaled damage,
    /// stunning all carried & nearby enemies, and scattering them outward.
    pub(super) fn detonate_snowball(&mut self, owner: usize, events: &mut Vec<Value>) {
        let Some(sb) = self.players[owner].kit.snowball.take() else { return };
        let seat = self.players[owner].seat;
        let team = self.players[owner].team;
        let (dx, dz) = direction(sb.yaw);
        let at = (
            self.players[owner].runner.x + dx * (sb.size * 0.75 + 0.6),
            self.players[owner].runner.z + dz * (sb.size * 0.75 + 0.6),
        );
        let boom_radius = sb.size + 1.9;
        let mult = 1.0 + 0.18 * (sb.size - 1.2).max(0.0);
        let dmg = sb.raw * mult;
        let champ = self.players[owner].champ;
        let is_sno = champ == 6;
        let slot = if is_sno { 2 } else { 3 };
        let stun_secs = if is_sno { 0.95 } else { 1.45 };
        let stun_ctrl = Some(Control { kind: EffectKind::Stun, seconds: stun_secs, strength: 0.0 });
        self.hit_circle(owner, slot, at, boom_radius, dmg, stun_ctrl, events);
        // Also ensure every carried enemy champion gets stunned & scattered cleanly.
        for victim in sb.carried_champs {
            if victim < self.players.len() && self.players[victim].in_play() {
                let (vx, vz) = (self.players[victim].runner.x, self.players[victim].runner.z);
                let (ox, oz) = (vx - at.0, vz - at.1);
                let d = ox.hypot(oz).max(0.01);
                self.apply_control(victim, Some(owner), slot, Control {
                    kind: EffectKind::Knock, seconds: 0.35, strength: 2.2,
                }, (ox / d * 2.2, oz / d * 2.2), events);
            }
        }
        if is_sno {
            self.add_active_zone(owner, ZoneKind::Whiteout, at, 3.4, 3.8, sb.raw * 0.35);
            self.players[owner].kit.snow_mass = (self.players[owner].kit.snow_mass + 15.0).min(100.0);
        }
        if sb.carried_spar && self.time < DRAFT {
            self.damage_spar_bot(team as usize, dmg * 0.5);
            self.stun_spar(owner, stun_secs, events);
        }
        events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":champ,"slot":slot,
            "zone": if is_sno { "whiteout_avalanche" } else { "katamari_boom" },
            "x":at.0,"z":at.1,"radius":boom_radius,"size":sb.size}));
    }

    /// Axlbloom R (Immortal Vial): scoring a takedown shatters the Death-Debt Vial, erasing
    /// all pooled lethal debt and healing the blessed champion.
    pub(super) fn forgive_death_debt(&mut self, index: usize, events: &mut Vec<Value>) {
        if index >= self.players.len() || !self.players[index].in_play() { return; }
        if self.players[index].kit.death_debt_left <= 0.0 { return; }
        let stored = self.players[index].kit.death_debt_stored;
        let rank = self.players[index].kit.death_debt_rank.max(1);
        self.players[index].kit.death_debt_left = 0.0;
        self.players[index].kit.death_debt_stored = 0.0;
        let heal = 110.0 + 40.0 * f32::from(rank) + stored * 0.50;
        Self::heal_one(&mut self.players[index], heal);
        let p = &self.players[index];
        events.push(json!({"kind":"crownfall_vial_saved","seat":p.seat,
            "x":p.runner.x,"z":p.runner.z,"heal":heal,"erased":stored}));
    }

    /// Per-tick simulation for Wave 2 wild mechanics: Tuskram Katamari Snowball, Gossamer
    /// Fate Tethers, Axlbloom Immortal Vial countdown, and Chinchime Scale Chime physics.
    pub(super) fn step_wave2(&mut self, dt: f32, events: &mut Vec<Value>) {
        // 1. Tuskram Katamari Snowball rolling, scooping, and collision detonation.
        let rollers: Vec<usize> = self.players.iter().enumerate()
            .filter(|(_, p)| p.kit.snowball.is_some())
            .map(|(i, _)| i)
            .collect();
        let layout = self.layout();
        let playing = self.time >= DRAFT;
        for owner in rollers {
            if self.players[owner].respawn > 0.0 || self.players[owner].busy {
                self.players[owner].kit.snowball = None;
                continue;
            }
            let team = self.players[owner].team;
            let mut explode = false;
            {
                let p = &mut self.players[owner];
                let is_sno = p.champ == 6;
                let yaw_steer = p.facing;
                if is_sno {
                    p.kit.snow_mass = (p.kit.snow_mass + 18.0 * dt).min(100.0);
                    p.effects.remove(EffectKind::Slow);
                }
                let Some(sb) = p.kit.snowball.as_mut() else { continue };
                // Gently steer snowball toward Tuskram's facing while rolling.
                let diff = (yaw_steer - sb.yaw + std::f32::consts::PI)
                    .rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                sb.yaw += diff.clamp(-2.8 * dt, 2.8 * dt);
                sb.speed = (sb.speed + 2.4 * dt).min(13.5);
                sb.size = (sb.size + 0.42 * dt).min(3.2);
                sb.left -= dt;
                let (dx, dz) = direction(sb.yaw);
                let next_x = p.runner.x + dx * sb.speed * dt;
                let next_z = p.runner.z + dz * sb.speed * dt;
                let ball_x = next_x + dx * (sb.size * 0.75 + 0.55);
                let ball_z = next_z + dz * (sb.size * 0.75 + 0.55);
                if (playing && (layout.in_wall(ball_x, ball_z, 0.35) || !layout.in_bounds((ball_x, ball_z))))
                    || !layout.in_bounds((next_x, next_z))
                {
                    explode = true;
                } else {
                    let clamped = layout.clamp_bounds((next_x, next_z));
                    p.runner.x = clamped.0;
                    p.runner.z = clamped.1;
                    p.facing = sb.yaw;
                }
                if sb.left <= 0.0 { explode = true; }
            }
            if !explode {
                let (sb_yaw, sb_size, bx, bz) = {
                    let p = &self.players[owner];
                    let sb = p.kit.snowball.as_ref().unwrap();
                    let (dx, dz) = direction(sb.yaw);
                    (sb.yaw, sb.size, p.runner.x + dx * (sb.size * 0.75 + 0.55), p.runner.z + dz * (sb.size * 0.75 + 0.55))
                };
                // Scoop up enemy minions into the snowball!
                for m in &mut self.minions {
                    if m.team != team && m.hp > 0.0 && (m.x - bx).hypot(m.z - bz) <= sb_size + 0.7 {
                        let sb = self.players[owner].kit.snowball.as_mut().unwrap();
                        if !sb.carried_pets.contains(&m.id) {
                            sb.carried_pets.push(m.id);
                            sb.size = (sb.size + 0.16).min(3.2);
                        }
                        m.x = bx;
                        m.z = bz;
                    }
                }
                // Scoop up enemy champions (carrying them in front; slamming a 2nd champion explodes!).
                let mut hit_champs = Vec::new();
                for vi in 0..self.players.len() {
                    if vi == owner || self.players[vi].team == team || !self.players[vi].in_play()
                        || self.players[vi].effects.untouchable()
                    {
                        continue;
                    }
                    let dist = (self.players[vi].runner.x - bx).hypot(self.players[vi].runner.z - bz);
                    if dist <= sb_size + 0.7 {
                        hit_champs.push(vi);
                    }
                }
                for vi in hit_champs {
                    let already = self.players[owner].kit.snowball.as_ref().unwrap().carried_champs.contains(&vi);
                    if !already {
                        let cap = if self.players[owner].champ == 6 { 1 } else { 2 };
                        let sb = self.players[owner].kit.snowball.as_mut().unwrap();
                        sb.carried_champs.push(vi);
                        sb.size = (sb.size + 0.35).min(3.2);
                        if sb.carried_champs.len() >= cap {
                            explode = true;
                        }
                    }
                }
                // Keep all carried champions tucked right in the snowball pocket.
                let carried: Vec<usize> = self.players[owner].kit.snowball.as_ref().unwrap().carried_champs.clone();
                let (dx, dz) = direction(sb_yaw);
                for (k, vi) in carried.into_iter().enumerate() {
                    if vi < self.players.len() && self.players[vi].in_play() {
                        let off = (k as f32 - 0.5) * 0.55;
                        let pos = layout.clamp_bounds((bx - dz * off, bz + dx * off));
                        self.players[vi].runner.x = pos.0;
                        self.players[vi].runner.z = pos.1;
                        self.players[vi].kit.travel = None;
                    }
                }
                // Practice Yard sparring bot scooping (rolls briefly then explodes on slam!).
                if !playing {
                    let ppos = (self.players[owner].runner.x, self.players[owner].runner.z);
                    let spar = &mut self.spar[team as usize];
                    let carried_spar = self.players[owner].kit.snowball.as_ref().unwrap().carried_spar;
                    let hit_spar = (spar.x - bx).hypot(spar.z - bz) <= sb_size + 0.9
                        || (spar.x - ppos.0).hypot(spar.z - ppos.1) <= sb_size + 0.9;
                    if carried_spar || hit_spar {
                        let sb = self.players[owner].kit.snowball.as_mut().unwrap();
                        if !sb.carried_spar {
                            sb.carried_spar = true;
                            sb.left = sb.left.min(0.35);
                        }
                        spar.x = bx;
                        spar.z = bz;
                    }
                }
            }
            if explode {
                self.detonate_snowball(owner, events);
            }
        }

        // 2. Gossamer R (Twin Fate Tether): snap unattached Silk Beacons & enforce tether max length.
        let mut kept_tethers = Vec::new();
        for mut tether in std::mem::take(&mut self.fate_tethers) {
            tether.left -= dt;
            if tether.left <= 0.0 { continue; }
            // If beacon has no enemy attached yet, snap to first enemy stepping within 4.6!
            if tether.a_champ.is_none() && !tether.a_spar {
                if let Some(bpos) = tether.beacon_pos {
                    if let Some((vi, _)) = self.players.iter().enumerate()
                        .filter(|(_, p)| p.team != tether.team && p.in_play() && !p.effects.untouchable())
                        .map(|(i, p)| (i, (p.runner.x - bpos.0).hypot(p.runner.z - bpos.1)))
                        .filter(|&(_, d)| d <= 4.6)
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                    {
                        tether.a_champ = Some(vi);
                    } else if self.time < DRAFT {
                        let spar = &self.spar[tether.team as usize];
                        if (spar.x - bpos.0).hypot(spar.z - bpos.1) <= 4.6 {
                            tether.a_spar = true;
                        }
                    }
                }
            }
            // Drop tether if either bound champion died.
            if let Some(a) = tether.a_champ {
                if !self.players[a].in_play() { continue; }
            }
            if let Some(b) = tether.b_champ {
                if !self.players[b].in_play() { continue; }
            }
            // Enforce taut cord max_len (yank stretched targets back within max_len!).
            match (tether.a_champ, tether.b_champ, tether.beacon_pos) {
                (Some(a), Some(b), _) => {
                    let pa = (self.players[a].runner.x, self.players[a].runner.z);
                    let pb = (self.players[b].runner.x, self.players[b].runner.z);
                    let (dx, dz) = (pb.0 - pa.0, pb.1 - pa.1);
                    let dist = dx.hypot(dz);
                    if dist > tether.max_len && dist > 0.01 {
                        let excess = (dist - tether.max_len) * 0.5;
                        let (nx, nz) = (dx / dist, dz / dist);
                        let na = layout.clamp_bounds((pa.0 + nx * excess, pa.1 + nz * excess));
                        let nb = layout.clamp_bounds((pb.0 - nx * excess, pb.1 - nz * excess));
                        self.players[a].runner.x = na.0;
                        self.players[a].runner.z = na.1;
                        self.players[b].runner.x = nb.0;
                        self.players[b].runner.z = nb.1;
                        self.players[a].kit.travel = None;
                        self.players[b].kit.travel = None;
                    }
                }
                (Some(a), None, Some(bpos)) => {
                    let pa = (self.players[a].runner.x, self.players[a].runner.z);
                    let (dx, dz) = (pa.0 - bpos.0, pa.1 - bpos.1);
                    let dist = dx.hypot(dz);
                    if dist > tether.max_len && dist > 0.01 {
                        let (nx, nz) = (dx / dist, dz / dist);
                        let na = layout.clamp_bounds((bpos.0 + nx * tether.max_len, bpos.1 + nz * tether.max_len));
                        self.players[a].runner.x = na.0;
                        self.players[a].runner.z = na.1;
                        self.players[a].kit.travel = None;
                    }
                }
                _ => {}
            }
            kept_tethers.push(tether);
        }
        self.fate_tethers = kept_tethers;

        // 3. Axlbloom R (Immortal Vial) countdown + deferred debt drop on expiry.
        for i in 0..self.players.len() {
            if self.players[i].kit.death_debt_left > 0.0 {
                self.players[i].kit.death_debt_left -= dt;
                if self.players[i].kit.death_debt_left <= 0.0 {
                    let stored = self.players[i].kit.death_debt_stored;
                    let rank = self.players[i].kit.death_debt_rank.max(1);
                    self.players[i].kit.death_debt_left = 0.0;
                    self.players[i].kit.death_debt_stored = 0.0;
                    if stored > 0.0 && self.players[i].in_play() {
                        let share = (0.95 - 0.10 * f32::from(rank)).clamp(0.65, 0.85);
                        let drop_dmg = stored * share;
                        let seat = self.players[i].seat;
                        let (x, z) = (self.players[i].runner.x, self.players[i].runner.z);
                        events.push(json!({"kind":"crownfall_vial_pop","seat":seat,
                            "x":x,"z":z,"damage":drop_dmg}));
                        let mut hit = Hit::new(drop_dmg, DamageType::True, Origin::Fountain, CAST_ITEM);
                        hit.redirected = true;
                        hit.proc = true;
                        self.deal_damage(i, hit, events);
                    }
                }
            }
            if self.players[i].kit.mortal_vial_left > 0.0 {
                self.players[i].kit.mortal_vial_left -= dt;
                if self.players[i].kit.mortal_vial_left <= 0.0 {
                    let stored = self.players[i].kit.mortal_vial_stored;
                    let caster = self.players[i].kit.mortal_vial_caster.take();
                    self.players[i].kit.mortal_vial_left = 0.0;
                    self.players[i].kit.mortal_vial_stored = 0.0;
                    if let Some((caster_idx, share)) = caster {
                        let pop_dmg = stored * share;
                        if pop_dmg > 0.5 && self.players[i].in_play() {
                            let seat = self.players[i].seat;
                            let (x, z) = (self.players[i].runner.x, self.players[i].runner.z);
                            events.push(json!({"kind":"crownfall_vial_pop","seat":seat,
                                "x":x,"z":z,"damage":pop_dmg}));
                            let mut hit = Hit::new(pop_dmg, DamageType::Magic, Origin::Champion(caster_idx), 3);
                            hit.proc = true;
                            self.deal_damage(i, hit, events);
                        }
                    }
                }
            }
        }

        // 4. Chinchime R (Scale Chime): decay scale timers & Colossus walking contact shove!
        for i in 0..self.players.len() {
            if self.players[i].kit.scale_left > 0.0 {
                self.players[i].kit.scale_left -= dt;
                self.players[i].kit.colossus_shove_cd = (self.players[i].kit.colossus_shove_cd - dt).max(0.0);
                if self.players[i].kit.scale_left <= 0.0 {
                    self.players[i].kit.scale_left = 0.0;
                    self.players[i].kit.scale_mult = 0.0;
                } else if self.players[i].kit.scale_mult > 1.2
                    && self.players[i].kit.colossus_shove_cd <= 0.0
                    && self.players[i].in_play()
                {
                    let c_team = self.players[i].team;
                    let c_pos = (self.players[i].runner.x, self.players[i].runner.z);
                    let victims: Vec<usize> = self.players.iter().enumerate()
                        .filter(|(vi, p)| *vi != i && p.team != c_team && p.in_play()
                            && !p.effects.untouchable()
                            && (p.runner.x - c_pos.0).hypot(p.runner.z - c_pos.1) <= 1.75)
                        .map(|(vi, _)| vi)
                        .collect();
                    if !victims.is_empty() {
                        self.players[i].kit.colossus_shove_cd = 0.55;
                        for vi in victims {
                            let (ox, oz) = (self.players[vi].runner.x - c_pos.0, self.players[vi].runner.z - c_pos.1);
                            let d = ox.hypot(oz).max(0.01);
                            self.apply_control(vi, Some(i), 3, Control {
                                kind: EffectKind::Knock, seconds: 0.25, strength: 1.6,
                            }, (ox / d * 1.6, oz / d * 1.6), events);
                        }
                    }
                }
            }
        }
        for s in &mut self.spar {
            s.scale_left = (s.scale_left - dt).max(0.0);
        }
    }

    /// Wave 3 per-tick simulation: Frostmole Q ammo + stacking chill, Global Whiteout Blackout,
    /// Flickerfang 1v1 Silk Thunderdome containment, Loommoth Puppet Strings friendly-fire,
    /// and Glassveil Mundo-style Mirror Cyclone spin.
    pub(super) fn step_wave3(&mut self, dt: f32, events: &mut Vec<Value>) {
        // 1. Frostmole Q 3-charge ammo recharge (~3 casts per 10s) & stacking chill decay.
        for p in &mut self.players {
            if p.champ == 6 && p.kit.frost_q_used > 0 {
                p.kit.frost_q_timer += dt;
                if p.kit.frost_q_timer >= 3.3 {
                    p.kit.frost_q_timer -= 3.3;
                    p.kit.frost_q_used = p.kit.frost_q_used.saturating_sub(1);
                }
            } else {
                p.kit.frost_q_timer = 0.0;
            }
            if p.kit.chill_left > 0.0 {
                p.kit.chill_left -= dt;
                if p.kit.chill_left <= 0.0 {
                    p.kit.chill_left = 0.0;
                    p.kit.chill_stacks = 0;
                }
            }
        }

        // 2. Frostmole R (Global Whiteout Blackout) countdown (per-cast so mirror matches don't overwrite).
        self.blackouts.retain_mut(|(_, _, left, _)| {
            *left -= dt;
            *left > 0.0
        });

        // 3. Flickerfang R (1v1 Silk Thunderdome): keep both duelists trapped inside each active silk cage!
        let mut remaining_realms = Vec::with_capacity(self.duel_realms.len());
        let active_realms = std::mem::take(&mut self.duel_realms);
        for mut realm in active_realms {
            realm.left -= dt;
            let owner_alive = self.players[realm.owner].respawn <= 0.0 && !self.players[realm.owner].busy;
            let victim_alive = realm.victim.map_or(true, |v| self.players[v].in_play());
            if !owner_alive || !victim_alive || realm.left <= 0.0 {
                // Reward survivor if someone won the 1v1 duel!
                if owner_alive && !victim_alive {
                    let seat = self.players[realm.owner].seat;
                    self.players[realm.owner].effects.apply(Effect::new(EffectKind::Haste, Some(seat), 3, 2.5, 0.30));
                    self.kit_shield(realm.owner, realm.owner, 160.0, 3.0, 3, events);
                }
                self.zones.retain(|z| !(z.owner == realm.owner && z.kind == ZoneKind::SilkArena));
            } else {
                let clamp_in = |p: &mut Fighter, center: (f32, f32), radius: f32| {
                    let (dx, dz) = (p.runner.x - center.0, p.runner.z - center.1);
                    let d = dx.hypot(dz);
                    if d > radius - 0.3 && d > 0.01 {
                        let scale = (radius - 0.3) / d;
                        p.runner.x = center.0 + dx * scale;
                        p.runner.z = center.1 + dz * scale;
                        p.kit.travel = None;
                    }
                };
                clamp_in(&mut self.players[realm.owner], realm.center, realm.radius);
                if let Some(v) = realm.victim {
                    clamp_in(&mut self.players[v], realm.center, realm.radius);
                }
                remaining_realms.push(realm);
            }
        }
        self.duel_realms = remaining_realms;

        // 4. Loommoth R (Puppet Strings): puppeteered enemy walks toward aim/allies & auto-attacks teammates!
        let layout = self.layout();
        for vi in 0..self.players.len() {
            let Some((caster, mut left, mut atk_cd)) = self.players[vi].kit.puppet_by else { continue };
            if !self.players[vi].in_play() {
                self.players[vi].kit.puppet_by = None;
                continue;
            }
            left -= dt;
            if left <= 0.0 {
                self.players[vi].kit.puppet_by = None;
                continue;
            }
            atk_cd -= dt;
            let victim_team = self.players[vi].team;
            let vpos = (self.players[vi].runner.x, self.players[vi].runner.z);
            // Find nearest teammate of the puppeteered enemy to march toward & betray!
            let ally_target = self.players.iter().enumerate()
                .filter(|&(ai, p)| ai != vi && p.team == victim_team && p.in_play() && !p.effects.untouchable())
                .map(|(ai, p)| (ai, (p.runner.x - vpos.0).hypot(p.runner.z - vpos.1)))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let (move_dir, traitor_target) = if let Some((ai, dist)) = ally_target {
                let ap = (self.players[ai].runner.x, self.players[ai].runner.z);
                let (dx, dz) = (ap.0 - vpos.0, ap.1 - vpos.1);
                let d = dist.max(0.01);
                ((dx / d, dz / d), Some((ai, dist)))
            } else {
                // No teammate nearby: march toward Loommoth's live facing direction!
                (direction(self.players[caster].facing), None)
            };
            let next = layout.clamp_bounds((vpos.0 + move_dir.0 * 4.5 * dt, vpos.1 + move_dir.1 * 4.5 * dt));
            if self.time < DRAFT || !layout.in_wall(next.0, next.1, 0.35) {
                self.players[vi].runner.x = next.0;
                self.players[vi].runner.z = next.1;
            }
            if atk_cd <= 0.0 {
                atk_cd = 0.65;
                if let Some((ai, dist)) = traitor_target {
                    let reach = self.players[vi].stats().range.max(2.6) + 0.6;
                    if dist <= reach {
                        let dmg = self.players[vi].stats().attack * 0.70;
                        self.deal_damage(ai, Hit::new(dmg, DamageType::Physical, Origin::Champion(caster), CAST_BASIC), events);
                        let ap = (self.players[ai].runner.x, self.players[ai].runner.z);
                        events.push(json!({"kind":"crownfall_puppet_hit","seat":self.players[vi].seat,
                            "target":self.players[ai].seat,"x":ap.0,"z":ap.1,"damage":dmg}));
                    }
                }
            }
            self.players[vi].kit.puppet_by = Some((caster, left, atk_cd));
        }

        // 5. Glassveil E (Mirror Cyclone — Mundo W-style spinning blade ring around Glassveil!).
        for i in 0..self.players.len() {
            if self.players[i].kit.shadow_w_cd > 0.0 {
                self.players[i].kit.shadow_w_cd = (self.players[i].kit.shadow_w_cd - dt).max(0.0);
            }
            if self.players[i].kit.shadow_e_recast > 0.0 {
                let alive_shadow = self.players[i].respawn <= 0.0
                    && !self.players[i].busy
                    && self.zones.iter().any(|z| z.owner == i && z.kind == ZoneKind::ShadeShadow);
                if alive_shadow {
                    self.players[i].kit.shadow_e_recast = (self.players[i].kit.shadow_e_recast - dt).max(0.0);
                } else {
                    self.players[i].kit.shadow_e_recast = 0.0;
                }
            }
            if self.players[i].kit.fling_arc_left > 0.0 {
                self.players[i].kit.fling_arc_left = (self.players[i].kit.fling_arc_left - dt).max(0.0);
            }
            if self.players[i].champ == STARWEAVER && self.players[i].kit.abyssal_grab_left > 0.0 {
                if self.players[i].respawn > 0.0 || self.players[i].busy || self.players[i].hp <= 0.0 {
                    let kit = &mut self.players[i].kit;
                    kit.abyssal_grab_left = 0.0;
                    kit.abyssal_grab_victims.clear();
                    kit.abyssal_grab_spar = false;
                } else {
                    self.players[i].kit.abyssal_grab_left -= dt;
                    let ending = self.players[i].kit.abyssal_grab_left <= 0.0;
                    if ending {
                        self.players[i].kit.abyssal_grab_left = 0.0;
                    }
                    let orb_pos = self.zones.iter()
                        .find(|z| z.owner == i && z.kind == ZoneKind::GravityOrb)
                        .map(|z| {
                            let age = (z.total - z.left).max(0.0);
                            Self::gravity_orb_eval(z.end, (z.x, z.z), age, z.superheat_ticks > 0, z.travelled).0
                        })
                        .or(self.players[i].kit.gravity_orb_pos)
                        .unwrap_or(self.players[i].kit.abyssal_grab_pos);
                    let prev_pos = self.players[i].kit.abyssal_grab_pos;
                    let step_d = (orb_pos.0 - prev_pos.0).hypot(orb_pos.1 - prev_pos.1);
                    self.players[i].kit.abyssal_grab_pos = orb_pos;
                    self.players[i].kit.abyssal_grab_dist += step_d;

                    let playing = self.time >= DRAFT;
                    let seat = self.players[i].seat;
                    let team = self.players[i].team;
                    let rank = self.players[i].kit.abyssal_grab_rank.max(1);
                    let spell = self.players[i].stats().spell;
                    let dmg_per_unit = 15.0 + 4.5 * f32::from(rank) + 0.14 * spell;
                    let pending_dist = self.players[i].kit.abyssal_grab_dist - self.players[i].kit.abyssal_grab_ticked_dist;
                    let deal_dist = if pending_dist >= 1.1 || (ending && pending_dist >= 0.20) {
                        self.players[i].kit.abyssal_grab_ticked_dist = self.players[i].kit.abyssal_grab_dist;
                        pending_dist
                    } else {
                        0.0
                    };

                    // Keep living, targetable grabbed victims tethered tightly to the swinging Jelly Orb!
                    let mut victims = std::mem::take(&mut self.players[i].kit.abyssal_grab_victims);
                    victims.retain(|&vi| self.players[vi].in_play() && !self.players[vi].effects.untouchable());
                    let vcount = victims.len();
                    for (idx, &vi) in victims.iter().enumerate() {
                        let offset = if vcount <= 1 {
                            (0.0, 0.0)
                        } else {
                            let a = self.time * 3.8 + idx as f32 * std::f32::consts::TAU / vcount as f32;
                            (a.cos() * 0.85, a.sin() * 0.85)
                        };
                        let cur = (self.players[vi].runner.x, self.players[vi].runner.z);
                        let target = self.layout().clamp_bounds((orb_pos.0 + offset.0, orb_pos.1 + offset.1));
                        let safe = if playing && self.layout().in_wall(target.0, target.1, 0.45) {
                            cur
                        } else if playing {
                            self.paths.keep_out(target, cur)
                        } else {
                            target
                        };
                        self.players[vi].runner.x = safe.0;
                        self.players[vi].runner.z = safe.1;
                        if !ending {
                            self.players[vi].effects.apply(Effect::new(
                                EffectKind::Stun, Some(seat), 3, 0.18, 0.0,
                            ));
                        }
                        if deal_dist > 0.0 {
                            self.ability_strike(i, vi, 3, deal_dist * dmg_per_unit, None, (0.0, 0.0), events);
                        }
                    }
                    if self.players[i].kit.abyssal_grab_spar && self.time < DRAFT {
                        let sp = &mut self.spar[team as usize];
                        sp.x = orb_pos.0;
                        sp.z = orb_pos.1;
                        sp.knock_vx = 0.0;
                        sp.knock_vz = 0.0;
                        sp.knock_left = 0.0;
                        if !ending {
                            sp.stun = sp.stun.max(0.18);
                        }
                        if deal_dist > 0.0 {
                            self.damage_spar_bot(team as usize, deal_dist * dmg_per_unit);
                        }
                    }
                    if ending {
                        self.players[i].kit.abyssal_grab_victims.clear();
                        self.players[i].kit.abyssal_grab_spar = false;
                    } else {
                        self.players[i].kit.abyssal_grab_victims = victims;
                    }
                }
            }
            if self.players[i].champ == KETTLESHELL && self.players[i].kit.boiler_fuse_left > 0.0 {
                if self.players[i].respawn > 0.0 || self.players[i].busy || self.players[i].hp <= 0.0 {
                    self.players[i].kit.boiler_fuse_left = 0.0;
                    self.players[i].kit.boiler_fuse_raw = 0.0;
                } else {
                    self.players[i].kit.boiler_fuse_left -= dt;
                    if self.players[i].kit.boiler_fuse_left <= 0.0 {
                        self.players[i].kit.boiler_fuse_left = 0.0;
                        let raw = self.players[i].kit.boiler_fuse_raw;
                        self.players[i].kit.boiler_fuse_raw = 0.0;
                        let spec = ability_spec(KETTLESHELL, 3);
                        let seat = self.players[i].seat;
                        let team = self.players[i].team;
                        let at = (self.players[i].runner.x, self.players[i].runner.z);
                        self.hit_circle(i, 3, at, spec.blast, raw, spec.control, events);
                        if self.time < DRAFT {
                            let spar = &self.spar[team as usize];
                            if (spar.x - at.0).hypot(spar.z - at.1) <= spec.blast + 0.8 {
                                self.stun_spar(i, STUN_HEAVY, events);
                            }
                        }
                        self.zones.retain(|z| !(z.owner == i && z.kind == ZoneKind::BoilerTrail));
                        self.add_active_zone(i, ZoneKind::BoilerTrail, at, spec.blast * 0.82, 3.0, raw * 0.35);
                        if let Some(z) = self.zones.last_mut() {
                            z.superheat_ticks = 1;
                        }
                        events.push(json!({
                            "kind": "pet_arena_blast", "seat": seat, "champ": KETTLESHELL,
                            "slot": 3, "zone": "boiler_detonate",
                            "x": at.0, "z": at.1, "radius": spec.blast
                        }));
                    }
                }
            }
            if self.players[i].champ == PUFFGUARD {
                // Puffguard Q: 3.0s rapid-fire machine gun -> overheat & shutoff!
                if self.players[i].kit.puff_overheat_left > 0.0 {
                    self.players[i].kit.puff_overheat_left = (self.players[i].kit.puff_overheat_left - dt).max(0.0);
                }
                if self.players[i].kit.puff_mg_left > 0.0 {
                    if self.players[i].respawn > 0.0 || self.players[i].busy || self.players[i].hp <= 0.0 {
                        self.players[i].kit.puff_mg_left = 0.0;
                        self.players[i].kit.puff_overheat_left = 0.0;
                    } else {
                        self.players[i].kit.puff_mg_left -= dt;
                        self.players[i].kit.puff_mg_tick += dt;
                        let seat = self.players[i].seat;
                        let yaw = self.players[i].facing;
                        let pos = (self.players[i].runner.x, self.players[i].runner.z);
                        if self.players[i].kit.puff_mg_tick >= 0.25 {
                            self.players[i].kit.puff_mg_tick -= 0.25;
                            let spec = ability_spec(PUFFGUARD, 0);
                            let cone = (44.0_f32.to_radians() * 0.5).cos();
                            let raw = self.players[i].kit.puff_mg_raw;
                            let victims = self.cone_victims(i, yaw, spec.range, cone);
                            let mut hits = 0u8;
                            for target in victims {
                                if !self.ability_strike(i, target, 0, raw, spec.control, (0.0, 0.0), events).blocked {
                                    hits = hits.saturating_add(1);
                                }
                            }
                            if hits > 0 {
                                let p = &mut self.players[i];
                                p.kit.inflate = (p.kit.inflate + hits).min(3);
                                p.kit.inflate_left = 4.0;
                            }
                            self.damage_spar(i, raw, 0.0, spec.range, yaw, cone, events);
                            self.damage_minions(i, raw, spec.control, spec.range, yaw, cone, events);
                            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":PUFFGUARD,
                                "slot":0,"zone":"puff_mg_burst","x":pos.0,"z":pos.1,"yaw":yaw,"radius":spec.range}));
                            let clones: Vec<(f32, f32)> = self.zones.iter()
                                .filter(|z| z.owner == i && z.kind == ZoneKind::PuffClone)
                                .map(|z| (z.x, z.z))
                                .collect();
                            let (dx, dz) = direction(yaw);
                            for cpos in clones {
                                self.hit_circle(i, 0, (cpos.0 + dx * 2.4, cpos.1 + dz * 2.4), 2.1, raw * 0.30, spec.control, events);
                                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":PUFFGUARD,
                                    "slot":0,"zone":"puff_mg_burst","x":cpos.0,"z":cpos.1,"yaw":yaw,"radius":spec.range * 0.85}));
                            }
                        }
                        if self.players[i].kit.puff_mg_left <= 0.0 {
                            self.players[i].kit.puff_mg_left = 0.0;
                            self.players[i].kit.puff_overheat_left = 0.78;
                            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":PUFFGUARD,
                                "slot":0,"zone":"puff_mg_overheat","x":pos.0,"z":pos.1,"yaw":yaw,"radius":2.0}));
                        }
                    }
                }
                // Puffguard E: whirlwind spin at landing -> jump back to cast origin!
                if self.players[i].kit.puff_e_spin_left > 0.0 {
                    if self.players[i].respawn > 0.0 || self.players[i].busy || self.players[i].hp <= 0.0 {
                        self.players[i].kit.puff_e_spin_left = 0.0;
                    } else {
                        self.players[i].kit.puff_e_spin_left -= dt;
                        if self.players[i].kit.puff_e_spin_left <= 0.0 {
                            self.players[i].kit.puff_e_spin_left = 0.0;
                            let cur = (self.players[i].runner.x, self.players[i].runner.z);
                            let orig = self.players[i].kit.puff_e_origin;
                            let seat = self.players[i].seat;
                            let dist = (orig.0 - cur.0).hypot(orig.1 - cur.1);
                            let seconds = (dist / 18.5).clamp(0.22, 0.34);
                            self.players[i].kit.travel = Some(Travel {
                                slot: Self::TRAVEL_PUFF_E_BACK,
                                from: cur,
                                to: orig,
                                left: seconds,
                                total: seconds,
                                raw: 0.0,
                                target: None,
                            });
                            events.push(json!({"kind":"pet_arena_dash","seat":seat,"champ":PUFFGUARD,
                                "slot":2,"x":cur.0,"z":cur.1,"target_x":orig.0,"target_z":orig.1}));
                            events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":PUFFGUARD,
                                "slot":2,"zone":"puff_e_jump_back","x":cur.0,"z":cur.1,"radius":1.5}));
                        }
                    }
                }
            }
            if self.players[i].kit.mirror_spin_left <= 0.0 { continue; }
            if self.players[i].respawn > 0.0 || self.players[i].busy {
                self.players[i].kit.mirror_spin_left = 0.0;
                continue;
            }
            self.players[i].kit.mirror_spin_left -= dt;
            self.players[i].kit.mirror_spin_pulse += dt;
            let raw = self.players[i].kit.mirror_spin_raw;
            let pos = (self.players[i].runner.x, self.players[i].runner.z);
            let seat = self.players[i].seat;
            let echoes: Vec<(f32, f32)> = self.zones.iter()
                .filter(|z| z.owner == i && matches!(z.kind, ZoneKind::VeilGhost | ZoneKind::MirrorClone))
                .map(|z| (z.x, z.z))
                .collect();
            if self.players[i].kit.mirror_spin_pulse >= 0.40 {
                self.players[i].kit.mirror_spin_pulse -= 0.40;
                self.hit_circle(i, 1, pos, 3.1, raw * 0.28, None, events);
                for epos in &echoes {
                    self.hit_circle(i, 1, *epos, 3.1, raw * 0.18, None, events);
                }
            }
            if self.players[i].kit.mirror_spin_left <= 0.0 {
                self.players[i].kit.mirror_spin_left = 0.0;
                let slow = Some(Control { kind: EffectKind::Slow, seconds: 1.2, strength: 0.30 });
                self.hit_circle(i, 1, pos, 3.4, raw * 0.65, slow, events);
                events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GLASSVEIL,"slot":1,
                    "zone":"mirror_cyclone_pop","x":pos.0,"z":pos.1,"radius":3.4}));
                for epos in &echoes {
                    self.hit_circle(i, 1, *epos, 3.4, raw * 0.45, slow, events);
                    events.push(json!({"kind":"pet_arena_blast","seat":seat,"champ":GLASSVEIL,"slot":1,
                        "zone":"mirror_cyclone_pop","x":epos.0,"z":epos.1,"radius":3.4}));
                }
            }
        }
    }

    /// Wave 4 per-tick simulation: Runewisp Orbital Singularity capturing champions & enemy
    /// projectiles into circular orbit, and Spitjet Prism Mirror timer.
    pub(super) fn step_wave4(&mut self, dt: f32, _events: &mut Vec<Value>) {
        // 1. Runewisp R (Orbital Singularity / ArcStorm): whip nearby enemy champions & enemy projectiles into circular orbit!
        let cores: Vec<(usize, u8, (f32, f32), f32)> = self.zones.iter()
            .filter(|z| z.kind == ZoneKind::ArcStorm && z.landed)
            .map(|z| (z.owner, self.players[z.owner].team, (z.x, z.z), z.radius))
            .collect();
        let layout = self.layout();
        for (_owner, team, center, radius) in cores {
            let omega = 2.8 * dt;
            let (cos_w, sin_w) = (omega.cos(), omega.sin());
            // Orbit enemy champions!
            for vi in 0..self.players.len() {
                if self.players[vi].team == team || !self.players[vi].in_play()
                    || self.players[vi].effects.untouchable()
                {
                    continue;
                }
                let (ox, oz) = (self.players[vi].runner.x - center.0, self.players[vi].runner.z - center.1);
                let dist = ox.hypot(oz);
                if dist <= radius + 0.4 && dist > 0.2 {
                    let pull_r = (dist - 1.4 * dt).max(1.3);
                    let rx = (ox * cos_w - oz * sin_w) / dist * pull_r;
                    let rz = (ox * sin_w + oz * cos_w) / dist * pull_r;
                    let next = layout.clamp_bounds((center.0 + rx, center.1 + rz));
                    if self.time < DRAFT || !layout.in_wall(next.0, next.1, 0.35) {
                        self.players[vi].runner.x = next.0;
                        self.players[vi].runner.z = next.1;
                    }
                }
            }
            // Orbit practice sparring bot too so Orbital Singularity reads unmistakably in Practice Yard!
            if self.time < DRAFT {
                let spar = &mut self.spar[team as usize];
                let (mut ox, mut oz) = (spar.x - center.0, spar.z - center.1);
                let mut dist = ox.hypot(oz);
                if dist <= radius + 0.5 {
                    if dist <= 0.25 {
                        ox = 1.3;
                        oz = 0.0;
                        dist = 1.3;
                    }
                    let pull_r = (dist - 1.4 * dt).max(1.3);
                    let rx = (ox * cos_w - oz * sin_w) / dist * pull_r;
                    let rz = (ox * sin_w + oz * cos_w) / dist * pull_r;
                    let next = layout.clamp_bounds((center.0 + rx, center.1 + rz));
                    spar.x = next.0;
                    spar.z = next.1;
                }
            }
            // Capture enemy linear skillshots into circular orbit around the core!
            for shot in &mut self.skillshots {
                if shot.bobber.is_some() || shot.caught_by.is_some() { continue; }
                if self.players[shot.owner].team == team { continue; }
                let (ox, oz) = (shot.x - center.0, shot.z - center.1);
                let dist = ox.hypot(oz);
                if dist <= radius + 0.5 && dist > 0.25 {
                    let spd = shot.vx.hypot(shot.vz).max(12.0);
                    let (tx, tz) = (-oz / dist, ox / dist);
                    shot.vx = shot.vx * 0.65 + tx * spd * 0.35;
                    shot.vz = shot.vz * 0.65 + tz * spd * 0.35;
                    let ns = shot.vx.hypot(shot.vz).max(0.01);
                    shot.vx = shot.vx / ns * spd;
                    shot.vz = shot.vz / ns * spd;
                    shot.lock = None;
                }
            }
        }

        // 3. Spitjet R (Prism Ricochet) timer decay.
        for p in &mut self.players {
            if p.kit.prism_mirror_left > 0.0 {
                p.kit.prism_mirror_left = (p.kit.prism_mirror_left - dt).max(0.0);
            }
        }
    }

    /// Wave 5 per-tick simulation: Quillstride Katarina SpinBlade pickups + Snapclaw Cooldown Vampire!
    pub(super) fn step_wave5(&mut self, dt: f32, events: &mut Vec<Value>) {
        // 1. Quillstride Katarina SpinBlade pickup: walking or dashing over a dropped blade triggers
        //    a 360-degree whirlwind AoE slash and refunds 80% of Feather Pin (E) cooldown!
        let mut picked: Vec<(u32, usize, (f32, f32), f32)> = Vec::new();
        for z in &self.zones {
            if z.kind != ZoneKind::SpinBlade { continue; }
            let age = (z.total - z.left).max(0.0);
            if age < 0.20 { continue; }
            let owner = z.owner;
            if self.players[owner].respawn > 0.0 || self.players[owner].busy { continue; }
            let ppos = (self.players[owner].runner.x, self.players[owner].runner.z);
            if (ppos.0 - z.x).hypot(ppos.1 - z.z) <= 2.0 {
                picked.push((z.id, owner, (z.x, z.z), z.raw));
            }
        }
        for (zid, owner, at, raw) in picked {
            self.zones.retain(|z| z.id != zid);
            self.hit_circle(owner, 0, at, 3.4, raw * 0.90, None, events);
            self.players[owner].cooldown[0] *= 0.20;
            self.players[owner].cooldown[2] *= 0.20;
            events.push(json!({"kind":"crownfall_blade_spin","seat":self.players[owner].seat,
                "x":at.0,"z":at.1,"radius":3.4}));
        }

        // 2. Snapclaw Passive (Cooldown Vampire): siphoned enemies have active Q/W/E cooldowns tick BACKWARD!
        for p in &mut self.players {
            if p.kit.siphon_icd > 0.0 {
                p.kit.siphon_icd = (p.kit.siphon_icd - dt).max(0.0);
            }
            if p.kit.siphon_left > 0.0 {
                p.kit.siphon_left = (p.kit.siphon_left - dt).max(0.0);
                for slot in 0..3 {
                    if p.cooldown[slot] > 0.0 {
                        // Net +0.14 s/s backward drift (canceling normal -1.0 dt step + pushing back 0.14).
                        p.cooldown[slot] += 1.14 * dt;
                    }
                }
            }
        }
    }

    /// Hookbill R (Soul Voodoo Effigy): transfer 55% of AoE damage & CC dealt to a Voodoo Doll
    /// straight to its linked real champion (or Draft spar bot), skipping champions already hit directly.
    pub(super) fn splash_voodoo_dolls(
        &mut self,
        from: usize,
        slot: u8,
        at: (f32, f32),
        radius: f32,
        raw: f32,
        control: Option<Control>,
        already_hit: &[usize],
        events: &mut Vec<Value>,
    ) {
        if raw <= 0.0 { return; }
        let team = self.players[from].team;
        let dolls: Vec<((f32, f32), Option<usize>, bool)> = self.zones.iter()
            .filter(|z| z.kind == ZoneKind::VoodooDoll && z.landed && self.players[z.owner].team == team
                && (z.x - at.0).hypot(z.z - at.1) <= radius + z.radius + 0.4)
            .map(|z| ((z.x, z.z), z.linked_champ, z.linked_spar))
            .collect();
        for (dpos, linked, spar_link) in dolls {
            let xfer = raw * 0.55;
            if let Some(victim) = linked {
                if !already_hit.contains(&victim) && self.can_be_hit(victim) {
                    let mut hit = Hit::new(xfer, DamageType::Magic, Origin::Champion(from), slot);
                    hit.redirected = true;
                    hit.proc = true;
                    self.deal_damage(victim, hit, events);
                    if let Some(c) = control {
                        self.apply_control(victim, Some(from), slot, c, (0.0, 0.0), events);
                    }
                    let vx = self.players[victim].runner.x;
                    let vz = self.players[victim].runner.z;
                    events.push(json!({"kind":"crownfall_voodoo_transfer","seat":self.players[from].seat,
                        "from_x":dpos.0,"from_z":dpos.1,"x":vx,"z":vz,"damage":xfer}));
                }
            } else if spar_link && self.time < DRAFT {
                self.damage_spar_bot(team as usize, xfer);
                let sp = &self.spar[team as usize];
                events.push(json!({"kind":"crownfall_voodoo_transfer","seat":self.players[from].seat,
                    "from_x":dpos.0,"from_z":dpos.1,"x":sp.x,"z":sp.z,"damage":xfer}));
            }
        }
    }

    /// Wave 6 per-tick simulation: Hookbill Voodoo Doll skillshot transfer, Tinkertusk Arc-Magnet
    /// skillshot curving, and Kestrel Thermal Launch Pads!
    pub(super) fn step_wave6(&mut self, dt: f32, events: &mut Vec<Value>) {
        // 0. Decay LaunchPad anti-loop cooldowns.
        for p in &mut self.players {
            if p.kit.pad_cd > 0.0 {
                p.kit.pad_cd = (p.kit.pad_cd - dt).max(0.0);
            }
        }

        // 1. Hookbill R (Voodoo Effigy): linear skillshots from Hookbill's team passing over the doll
        //    transfer 55% of their damage + CC straight to the linked enemy champion (excluding locked AAs
        //    and preventing double-hits on piercing shots that also hit the real champion).
        let mut doll_hits: Vec<(u32, u32, usize, u8, (f32, f32), Option<usize>, bool, f32, Option<Control>)> = Vec::new();
        for z in &self.zones {
            if z.kind != ZoneKind::VoodooDoll || !z.landed { continue; }
            let dteam = self.players[z.owner].team;
            for shot in &self.skillshots {
                if shot.bobber.is_some() || shot.caught_by.is_some() || shot.lock.is_some() { continue; }
                if self.players[shot.owner].team != dteam { continue; }
                if z.done_pets.contains(&shot.id) { continue; }
                if z.linked_champ.is_some_and(|v| shot.hit_champs.contains(&v)) { continue; }
                if (shot.x - z.x).hypot(shot.z - z.z) <= z.radius + shot.radius + 0.35 {
                    doll_hits.push((z.id, shot.id, shot.owner, shot.slot, (z.x, z.z),
                        z.linked_champ, z.linked_spar, shot.damage, shot.control));
                }
            }
        }
        for (zid, sid, from, slot, dpos, linked, spar_link, raw, control) in doll_hits {
            if let Some(z) = self.zones.iter_mut().find(|z| z.id == zid) {
                z.done_pets.push(sid);
            }
            if let Some(victim) = linked {
                if let Some(shot) = self.skillshots.iter_mut().find(|s| s.id == sid) {
                    if !shot.hit_champs.contains(&victim) {
                        shot.hit_champs.push(victim);
                    }
                }
            }
            let xfer = raw * 0.55;
            if let Some(victim) = linked {
                if self.can_be_hit(victim) {
                    let mut hit = Hit::new(xfer, DamageType::Magic, Origin::Champion(from), slot);
                    hit.redirected = true;
                    hit.proc = true;
                    self.deal_damage(victim, hit, events);
                    if let Some(c) = control {
                        self.apply_control(victim, Some(from), slot, c, (0.0, 0.0), events);
                    }
                    let vx = self.players[victim].runner.x;
                    let vz = self.players[victim].runner.z;
                    events.push(json!({"kind":"crownfall_voodoo_transfer","seat":self.players[from].seat,
                        "from_x":dpos.0,"from_z":dpos.1,"x":vx,"z":vz,"damage":xfer}));
                }
            } else if spar_link && self.time < DRAFT {
                self.damage_spar_bot(self.players[from].team as usize, xfer);
                let sp = &self.spar[self.players[from].team as usize];
                events.push(json!({"kind":"crownfall_voodoo_transfer","seat":self.players[from].seat,
                    "from_x":dpos.0,"from_z":dpos.1,"x":sp.x,"z":sp.z,"damage":xfer}));
            }
        }

        // 2. Tinkertusk R (Arc-Magnet Spotlight): bend every nearby linear skillshot toward beam center!
        let magnets: Vec<(u32, usize, (f32, f32), f32)> = self.zones.iter()
            .filter(|z| z.kind == ZoneKind::MagnetBeam && z.landed)
            .map(|z| (z.id, z.owner, (z.x, z.z), z.radius))
            .collect();
        let mut bent_events: Vec<(u32, u32, usize, (f32, f32))> = Vec::new();
        for (zid, owner, center, radius) in magnets {
            for shot in &mut self.skillshots {
                if shot.bobber.is_some() || shot.caught_by.is_some() { continue; }
                let (ox, oz) = (center.0 - shot.x, center.1 - shot.z);
                let dist = ox.hypot(oz);
                if dist <= radius + 1.2 && dist > 0.35 {
                    let spd = shot.vx.hypot(shot.vz).max(12.0);
                    let (tx, tz) = (ox / dist, oz / dist);
                    let blend = (6.5 * dt).clamp(0.15, 0.65);
                    let nvx = shot.vx * (1.0 - blend) + tx * spd * blend;
                    let nvz = shot.vz * (1.0 - blend) + tz * spd * blend;
                    let nlen = nvx.hypot(nvz).max(0.01);
                    shot.vx = nvx / nlen * spd;
                    shot.vz = nvz / nlen * spd;
                    shot.lock = None;
                    bent_events.push((zid, shot.id, owner, (shot.x, shot.z)));
                }
            }
        }
        for (zid, sid, owner, at) in bent_events {
            if let Some(z) = self.zones.iter_mut().find(|z| z.id == zid) {
                if !z.done_pets.contains(&sid) {
                    z.done_pets.push(sid);
                    events.push(json!({"kind":"crownfall_magnet_bend","seat":self.players[owner].seat,
                        "x":at.0,"z":at.1}));
                }
            }
        }

        // 3. Kestrel R (Thermal Launch Pads): any champion stepping onto a LaunchPad vaults 7.5u forward!
        let pads: Vec<(usize, (f32, f32), f32)> = self.zones.iter()
            .filter(|z| z.kind == ZoneKind::LaunchPad && z.landed)
            .map(|z| (z.owner, (z.x, z.z), z.radius))
            .collect();
        for (owner, center, radius) in pads {
            for pi in 0..self.players.len() {
                if !self.players[pi].in_play()
                    || self.players[pi].effects.cannot_move()
                    || self.players[pi].effects.untouchable()
                    || self.players[pi].kit.swallowed_by.is_some()
                    || self.players[pi].kit.crane_hoisted_by.is_some()
                    || self.players[pi].kit.pad_cd > 0.0
                    || self.players[pi].kit.travel.is_some()
                    || !self.same_duel_realm(pi, Some(owner))
                {
                    continue;
                }
                let from = (self.players[pi].runner.x, self.players[pi].runner.z);
                if (from.0 - center.0).hypot(from.1 - center.1) <= radius + 0.15 {
                    let yaw = self.players[pi].facing;
                    let landing = self.dash_end(from, yaw, 7.5, true);
                    self.players[pi].runner.x = landing.0;
                    self.players[pi].runner.z = landing.1;
                    self.players[pi].kit.pad_cd = 2.5;
                    let owner_seat = self.players[owner].seat;
                    self.players[pi].effects.apply(Effect::new(EffectKind::Haste, Some(owner_seat), 3, 1.5, 0.30));
                    events.push(json!({"kind":"crownfall_launchpad","seat":self.players[pi].seat,
                        "from_x":from.0,"from_z":from.1,"x":landing.0,"z":landing.1}));
                }
            }
        }
        // 4. Hookbill E (Sea Buoy): any allied champion stepping onto the dropped buoy
        //    gets shielded and automatically rides the sea-line straight back to Hookbill!
        let buoys: Vec<(u32, usize, u8, (f32, f32), f32)> = self.zones.iter()
            .filter(|z| z.kind == ZoneKind::HookBuoy && z.landed && z.left > 0.0)
            .map(|z| (z.id, z.owner, z.rank.max(1), (z.x, z.z), z.radius))
            .collect();
        for (zid, owner, rank, center, radius) in buoys {
            if !self.players[owner].in_play() {
                continue;
            }
            let team = self.players[owner].team;
            let owner_pos = (self.players[owner].runner.x, self.players[owner].runner.z);
            let rider = (0..self.players.len()).find(|&pi| {
                pi != owner
                    && self.players[pi].team == team
                    && self.players[pi].in_play()
                    && !self.players[pi].effects.cannot_move()
                    && self.players[pi].kit.travel.is_none()
                    && self.same_duel_realm(pi, Some(owner))
                    && {
                        let pos = (self.players[pi].runner.x, self.players[pi].runner.z);
                        (pos.0 - center.0).hypot(pos.1 - center.1) <= radius + 0.15
                            && (pos.0 - owner_pos.0).hypot(pos.1 - owner_pos.1) > 1.5
                    }
            });
            if let Some(ally) = rider {
                self.reel_ally_to_hookbill(owner, ally, rank, events);
                if let Some(z) = self.zones.iter_mut().find(|z| z.id == zid) {
                    z.left = 0.0;
                }
            }
        }
        // 5. Scrapclaw Passive (Scrap Salvage): walking over ground Scrap collects it permanently.
        for owner in 0..self.players.len() {
            if self.players[owner].champ == BUNKERCRAB && self.owner_active(owner) {
                self.collect_scrap_piles(owner, SCRAP_PICKUP_RADIUS, events);
            }
        }
        // 6. Scrapclaw R (Crane Drop): 0.35s overhead drop -> 2.5s slow mouse-guided hoist -> 0.5s stun slam!
        self.step_crane_claws(dt, events);
    }

    /// Whether a champion is alive and active on the field — including Practice Yard before lock-in.
    pub(super) fn owner_active(&self, index: usize) -> bool {
        self.players.get(index).is_some_and(|p| {
            (p.selected || self.time < DRAFT) && p.respawn <= 0.0 && !p.busy
        })
    }

    /// Drops a collectible ground Scrap pile for Scrapclaw (capped at `SCRAP_PILE_MAX`).
    pub(super) fn spawn_scrap_pile(&mut self, owner: usize, at: (f32, f32)) {
        if owner >= self.players.len() || self.players[owner].champ != BUNKERCRAB {
            return;
        }
        let pos = self.layout().clamp_bounds(at);
        let existing: Vec<usize> = self.zones.iter().enumerate()
            .filter(|(_, z)| z.owner == owner && z.kind == ZoneKind::ScrapPile && z.left > 0.0)
            .map(|(i, _)| i)
            .collect();
        if existing.len() >= SCRAP_PILE_MAX {
            if let Some(&oldest) = existing.first() {
                self.zones[oldest].left = 0.0;
            }
        }
        self.add_active_zone(owner, ZoneKind::ScrapPile, pos, 1.15, SCRAP_PILE_SECONDS, 0.0);
    }

    /// Collects all Scrap piles owned by `owner` within `radius`, healing Scrapclaw and
    /// permanently granting bonus Max HP, Armor, Magic Resist, and Attack.
    pub(super) fn collect_scrap_piles(&mut self, owner: usize, radius: f32, events: &mut Vec<Value>) -> usize {
        if !self.owner_active(owner) {
            return 0;
        }
        let me = (self.players[owner].runner.x, self.players[owner].runner.z);
        let mut picked = 0usize;
        for z in &mut self.zones {
            if z.owner == owner && z.kind == ZoneKind::ScrapPile && z.left > 0.0
                && (z.x - me.0).hypot(z.z - me.1) <= radius
            {
                z.left = 0.0;
                picked += 1;
            }
        }
        if picked > 0 {
            let mut total_heal = 0.0f32;
            for _ in 0..picked {
                self.players[owner].kit.scrap_stacks = self.players[owner].kit.scrap_stacks.saturating_add(1);
                self.players[owner].kit.scrap_held = self.players[owner].kit.scrap_held.saturating_add(1).min(20);
                let max_hp = self.players[owner].stats().health;
                let heal = 16.0 + 0.018 * max_hp;
                self.players[owner].hp = (self.players[owner].hp + SCRAP_HP_PER_STACK + heal).min(max_hp);
                total_heal += heal;
            }
            let p = &self.players[owner];
            events.push(json!({
                "kind": "crownfall_passive",
                "passive": "scrap_salvage",
                "seat": p.seat,
                "x": p.runner.x,
                "z": p.runner.z,
                "stacks": p.kit.scrap_stacks,
                "picked": picked,
                "healed": (total_heal * 10.0).round() / 10.0,
            }));
        }
        picked
    }

    /// Steps all active Scrapclaw R (Crane Drop) arcade claw grabs.
    fn step_crane_claws(&mut self, dt: f32, events: &mut Vec<Value>) {
        let active_owners: Vec<usize> = self.players.iter().enumerate()
            .filter(|(_, p)| p.kit.crane_claw.is_some())
            .map(|(i, _)| i)
            .collect();
        let layout = self.layout();
        let playing = self.time >= DRAFT;
        for owner in active_owners {
            let Some(mut claw) = self.players[owner].kit.crane_claw else { continue };
            let seat = self.players[owner].seat;
            let team = self.players[owner].team;

            // Cancel cleanly if Scrapclaw died (still works in Practice Yard before lock-in!).
            if !self.owner_active(owner) {
                if let Some(vi) = claw.victim {
                    self.players[vi].kit.crane_hoisted_by = None;
                }
                self.zones.retain(|z| z.id != claw.zone_id);
                self.players[owner].kit.crane_claw = None;
                continue;
            }

            // Phase 1: 0.35 s overhead arcade claw descent.
            if claw.drop_left > 0.0 {
                claw.drop_left -= dt;
                if let Some(z) = self.zones.iter_mut().find(|z| z.id == claw.zone_id) {
                    z.x = claw.x;
                    z.z = claw.z;
                    z.delay = claw.drop_left.max(0.0);
                    z.superheat_ticks = 0; // 0 = descending
                }
                if claw.drop_left <= 0.0 {
                    // Snap claw shut! Grab closest enemy champion within 2.85 u (or Spar Bot within 3.0 u in Draft).
                    let caught_champ = self.champions_near(team, true, (claw.x, claw.z), 2.85)
                        .into_iter()
                        .filter(|&vi| self.players[vi].kit.swallowed_by.is_none()
                            && self.players[vi].kit.crane_hoisted_by.is_none()
                            && self.same_duel_realm(vi, Some(owner)))
                        .min_by(|&a, &b| {
                            let da = (self.players[a].runner.x - claw.x).hypot(self.players[a].runner.z - claw.z);
                            let db = (self.players[b].runner.x - claw.x).hypot(self.players[b].runner.z - claw.z);
                            da.total_cmp(&db)
                        });
                    let caught_spar = if caught_champ.is_none() && !playing {
                        let sp = &self.spar[team as usize];
                        if (sp.x - claw.x).hypot(sp.z - claw.z) <= 3.0 {
                            Some(team as usize)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if let Some(vi) = caught_champ {
                        let grab_dmg = claw.raw * 0.30;
                        let landed = self.ability_strike(owner, vi, 3, grab_dmg, None, (0.0, 0.0), events);
                        if landed.blocked || landed.killed {
                            self.zones.retain(|z| z.id != claw.zone_id);
                            self.players[owner].kit.crane_claw = None;
                            self.spawn_scrap_pile(owner, (claw.x, claw.z));
                            continue;
                        }
                        claw.victim = Some(vi);
                        claw.carry_left = CRANE_CARRY_SECONDS;
                        claw.x = self.players[vi].runner.x;
                        claw.z = self.players[vi].runner.z;
                        // Default target starts slightly toward Scrapclaw until mouse steers!
                        let me = (self.players[owner].runner.x, self.players[owner].runner.z);
                        claw.target = (
                            claw.x + (me.0 - claw.x) * 0.35,
                            claw.z + (me.1 - claw.z) * 0.35,
                        );
                        self.players[vi].kit.crane_hoisted_by = Some(seat);
                        self.players[vi].kit.travel = None;
                        self.players[vi].effects.apply(Effect::new(
                            EffectKind::Stun, Some(seat), 3, CRANE_CARRY_SECONDS + 0.05, 0.0,
                        ));
                        if let Some(z) = self.zones.iter_mut().find(|z| z.id == claw.zone_id) {
                            z.x = claw.x;
                            z.z = claw.z;
                            z.end = claw.target;
                            z.left = CRANE_CARRY_SECONDS + 0.15;
                            z.total = CRANE_CARRY_SECONDS;
                            z.superheat_ticks = 1; // 1 = hoisted & carrying
                            z.linked_champ = Some(vi);
                        }
                        events.push(json!({
                            "kind": "pet_arena_blast", "seat": seat, "champ": BUNKERCRAB, "slot": 3,
                            "zone": "crane_grab", "x": claw.x, "z": claw.z, "radius": 2.2,
                            "target": self.players[vi].seat,
                        }));
                        self.players[owner].kit.crane_claw = Some(claw);
                    } else if let Some(st) = caught_spar {
                        self.damage_spar_bot(st, claw.raw * 0.30);
                        claw.spar_team = Some(st);
                        claw.carry_left = CRANE_CARRY_SECONDS;
                        claw.x = self.spar[st].x;
                        claw.z = self.spar[st].z;
                        let me = (self.players[owner].runner.x, self.players[owner].runner.z);
                        claw.target = (
                            claw.x + (me.0 - claw.x) * 0.35,
                            claw.z + (me.1 - claw.z) * 0.35,
                        );
                        if let Some(z) = self.zones.iter_mut().find(|z| z.id == claw.zone_id) {
                            z.x = claw.x;
                            z.z = claw.z;
                            z.end = claw.target;
                            z.left = CRANE_CARRY_SECONDS + 0.15;
                            z.total = CRANE_CARRY_SECONDS;
                            z.superheat_ticks = 1;
                            z.linked_spar = true;
                        }
                        events.push(json!({
                            "kind": "pet_arena_blast", "seat": seat, "champ": BUNKERCRAB, "slot": 3,
                            "zone": "crane_grab", "x": claw.x, "z": claw.z, "radius": 2.2,
                        }));
                        self.players[owner].kit.crane_claw = Some(claw);
                    } else {
                        // Missed champion: clang down for 45% AoE, drop 1 Scrap, refund 35% R cooldown!
                        if playing {
                            self.blast_pets(owner, (claw.x, claw.z), 2.2, claw.raw * 0.45, None, events);
                        }
                        self.spawn_scrap_pile(owner, (claw.x, claw.z));
                        self.players[owner].cooldown[3] *= 0.65;
                        self.zones.retain(|z| z.id != claw.zone_id);
                        self.players[owner].kit.crane_claw = None;
                        events.push(json!({
                            "kind": "pet_arena_blast", "seat": seat, "champ": BUNKERCRAB, "slot": 3,
                            "zone": "crane_miss", "x": claw.x, "z": claw.z, "radius": 2.2,
                        }));
                    }
                } else {
                    self.players[owner].kit.crane_claw = Some(claw);
                }
                continue;
            }

            // Phase 2: 2.5 s slow arcade-crane carry tracking Scrapclaw's live mouse cursor!
            claw.carry_left -= dt;
            let me = (self.players[owner].runner.x, self.players[owner].runner.z);
            let mut desired = layout.clamp_bounds(claw.target);
            // Clamp cursor target inside generous leash around Scrapclaw.
            let ldx = desired.0 - me.0;
            let ldz = desired.1 - me.1;
            let ldist = ldx.hypot(ldz);
            if ldist > CRANE_LEASH {
                desired = (me.0 + ldx / ldist * CRANE_LEASH, me.1 + ldz / ldist * CRANE_LEASH);
            }
            let mdx = desired.0 - claw.x;
            let mdz = desired.1 - claw.z;
            let mdist = mdx.hypot(mdz);
            if mdist > 0.04 {
                let step = (CRANE_DRAG_SPEED * dt).min(mdist);
                let nx = claw.x + mdx / mdist * step;
                let nz = claw.z + mdz / mdist * step;
                let clamped = layout.clamp_bounds((nx, nz));
                claw.x = clamped.0;
                claw.z = clamped.1;
            }

            // Keep carried enemy champion (or spar bot) suspended inside the overhead claw!
            let mut alive = true;
            if let Some(vi) = claw.victim {
                if !self.players[vi].in_play() {
                    self.players[vi].kit.crane_hoisted_by = None;
                    alive = false;
                } else {
                    self.players[vi].runner.x = claw.x;
                    self.players[vi].runner.z = claw.z;
                    self.players[vi].runner.vx = 0.0;
                    self.players[vi].runner.vz = 0.0;
                    self.players[vi].kit.travel = None;
                    if claw.carry_left > 0.0 {
                        self.players[vi].effects.apply(Effect::new(
                            EffectKind::Stun, Some(seat), 3, (claw.carry_left + 0.1).min(0.4), 0.0,
                        ));
                    }
                }
            } else if let Some(st) = claw.spar_team {
                self.spar[st].x = claw.x;
                self.spar[st].z = claw.z;
                self.spar[st].knock_left = 0.0;
            }

            if !alive {
                self.zones.retain(|z| z.id != claw.zone_id);
                self.players[owner].kit.crane_claw = None;
                continue;
            }

            if let Some(z) = self.zones.iter_mut().find(|z| z.id == claw.zone_id) {
                z.x = claw.x;
                z.z = claw.z;
                z.end = desired;
                z.left = claw.carry_left.max(0.05);
                z.superheat_ticks = 1;
            }

            // Phase 3: Drop & Slam after 2.5 s -> heavy damage + 0.5 s stun + 2 bonus Scrap piles!
            if claw.carry_left <= 0.0 {
                let slam_pos = layout.walk_target((claw.x, claw.z));
                let slam_dmg = claw.raw * 0.70;
                let splash_dmg = claw.raw * 0.45;
                if let Some(vi) = claw.victim {
                    self.players[vi].kit.crane_hoisted_by = None;
                    self.players[vi].runner.x = slam_pos.0;
                    self.players[vi].runner.z = slam_pos.1;
                    self.ability_strike(
                        owner, vi, 3, slam_dmg,
                        Some(Control { kind: EffectKind::Stun, seconds: CRANE_STUN_SECONDS, strength: 0.0 }),
                        (0.0, 0.0), events,
                    );
                    for other in self.champions_near(team, true, slam_pos, 2.45) {
                        if other != vi {
                            self.ability_strike(
                                owner, other, 3, splash_dmg,
                                Some(Control { kind: EffectKind::Stun, seconds: CRANE_STUN_SECONDS, strength: 0.0 }),
                                (0.0, 0.0), events,
                            );
                        }
                    }
                } else if let Some(st) = claw.spar_team {
                    self.spar[st].x = slam_pos.0;
                    self.spar[st].z = slam_pos.1;
                    self.damage_spar_bot(st, slam_dmg);
                    self.stun_spar(owner, CRANE_STUN_SECONDS, events);
                }
                if playing {
                    self.blast_pets(owner, slam_pos, 2.45, splash_dmg, None, events);
                }
                self.spawn_scrap_pile(owner, (slam_pos.0 - 1.1, slam_pos.1 + 0.7));
                self.spawn_scrap_pile(owner, (slam_pos.0 + 1.1, slam_pos.1 - 0.7));
                self.zones.retain(|z| z.id != claw.zone_id);
                self.players[owner].kit.crane_claw = None;
                events.push(json!({
                    "kind": "pet_arena_blast", "seat": seat, "champ": BUNKERCRAB, "slot": 3,
                    "zone": "crane_slam", "x": slam_pos.0, "z": slam_pos.1, "radius": 2.45,
                }));
            } else {
                self.players[owner].kit.crane_claw = Some(claw);
            }
        }
    }

    /// Erupts one of Bram's Volatile Fault Lines (either naturally at expiry, or early with wider
    /// radius & heavier knock-up/shred when Bram lands E Tremor Vault on top of it!).
    pub(super) fn erupt_bramble_fault(&mut self, owner: usize, at: (f32, f32), base_radius: f32,
        base_raw: f32, early_vault: bool, events: &mut Vec<Value>) -> bool {
        let team = self.players[owner].team;
        let seat = self.players[owner].seat;
        let radius = if early_vault { base_radius + 1.15 } else { base_radius };
        let dmg_base = base_raw * if early_vault { 0.85 } else { 0.58 };
        let stun_secs = if early_vault { 0.85 } else { 0.55 };
        let slot: u8 = if early_vault { 2 } else { 0 };
        let ctrl = Some(Control { kind: EffectKind::Stun, seconds: stun_secs, strength: 0.0 });
        let enemies = self.champions_near(team, true, at, radius);
        let mut hit_any = !enemies.is_empty();
        for victim in enemies {
            let thorned = self.players[victim].effects
                .find(EffectKind::Mark, Some(seat), TAG_THORN)
                .is_some();
            let dmg = if thorned { dmg_base * 1.35 } else { dmg_base };
            let landed = self.ability_strike(owner, victim, slot, dmg, ctrl, (0.0, 0.0), events);
            if !landed.blocked && !landed.killed {
                self.players[victim].effects.apply(Effect::new(
                    EffectKind::Mark, Some(seat), TAG_THORN, 4.0, 0.0,
                ));
                if early_vault {
                    self.players[victim].effects.apply(Effect::new(
                        EffectKind::Shred, Some(seat), 2, 4.0, 15.0,
                    ));
                }
            }
        }
        if self.time >= DRAFT {
            self.blast_pets(owner, at, radius, dmg_base, ctrl, events);
        } else {
            let (sx, sz, thorned) = {
                let sp = &self.spar[team as usize];
                (sp.x, sp.z, sp.thorn > 0.0)
            };
            if (sx - at.0).hypot(sz - at.1) <= radius + 0.55 {
                let dmg = if thorned { dmg_base * 1.35 } else { dmg_base };
                self.damage_spar_bot(team as usize, dmg);
                self.stun_spar(owner, stun_secs, events);
                self.spar[team as usize].thorn = 4.0;
                hit_any = true;
            }
            self.blast_summons(owner, at, radius, dmg_base, ctrl, events);
        }
        if hit_any && self.active_in_arena(owner) {
            let max_hp = self.players[owner].stats().health;
            self.heal(owner, 30.0 + 0.025 * max_hp);
        }
        events.push(json!({
            "kind": "pet_arena_blast", "seat": seat, "champ": 3, "slot": slot,
            "zone": if early_vault { "bramble_fault_detonate" } else { "bramble_aftershock" },
            "x": at.0, "z": at.1, "radius": radius,
            "final": early_vault
        }));
        hit_any
    }
    pub(super) fn zones_view(&self) -> Value {
        json!(self.zones.iter().map(|zone| {
            let (end_x, end_z) = if matches!(zone.kind, ZoneKind::Moonbeam | ZoneKind::HookBuoy) {
                (self.players[zone.owner].runner.x, self.players[zone.owner].runner.z)
            } else if zone.kind == ZoneKind::VoodooDoll {
                if let Some(vi) = zone.linked_champ {
                    (self.players[vi].runner.x, self.players[vi].runner.z)
                } else if zone.linked_spar {
                    let sp = &self.spar[self.players[zone.owner].team as usize];
                    (sp.x, sp.z)
                } else {
                    zone.end
                }
            } else {
                zone.end
            };
            json!({
                "id":zone.id,"kind":zone.kind.code(),"seat":self.players[zone.owner].seat,
                "team":self.players[zone.owner].team,"champ":self.players[zone.owner].champ,
                "slot":zone.kind.slot(),"x":zone.x,"z":zone.z,"end_x":end_x,"end_z":end_z,
                "radius":zone.radius,"delay":zone.delay.max(0.0),"left":zone.left.max(0.0),
                "seconds":zone.total,"travelled":zone.travelled,
                "superheated":zone.superheat_ticks > 0,
                "variant":zone.superheat_ticks,
                "hits":zone.hits,
                "hp":zone.hp,
                "max_hp":zone.max_hp,
                "stun":zone.stun,
                "root":zone.root,
                "slow":zone.slow,
            })
        }).collect::<Vec<_>>())
    }
}
