pub use tawks_bout::*;

const fn spec(
    key: &'static str,
    name: &'static str,
    rules: &'static str,
    controls: Controls,
    create: fn(&[Contestant], u64) -> Box<dyn Bout>,
) -> BoutSpec {
    BoutSpec {
        key,
        name,
        rules,
        controls,
        format: Format::FreeForAll,
        min_players: 2,
        max_players: 8,
        create,
    }
}

fn paint(
    variant: crate::paint_variant::PaintVariant,
    contestants: &[Contestant],
    seed: u64,
) -> Box<dyn Bout> {
    Box::new(crate::paint_variant::PaintPlaylist::new(
        variant,
        contestants,
        seed,
    ))
}

pub static BOUTS: &[BoutSpec] = &[
    bumper_balls::SPEC,
    BoutSpec {
        format: Format::Teams,
        ..spec(
            "shooter",
            "Paint Blasters",
            "One paintball eliminates. Win four speedball rounds to take the match.",
            Controls::FirstPerson,
            |c, s| Box::new(crate::shooter::PaintBlasters::new(c, s)),
        )
    },
    spec(
        "dodgeball",
        "Dodgeball",
        "Catch, throw, and knock your rivals out.",
        Controls::FirstPerson,
        |c, s| Box::new(crate::dodgeball::Dodgeball::new(c, s)),
    ),
    spec(
        "race",
        "Rocker Rally",
        "Pump left and right. Steer onto boost pads.",
        Controls::Move,
        |c, s| Box::new(crate::race::RockerRally::new(c, s)),
    ),
    spec(
        "redlight",
        "Red Light Rush",
        "Run on green. Freeze on red or lose checkpoint progress.",
        Controls::Move,
        |c, s| Box::new(crate::redlight::RedLightRush::new(c, s)),
    ),
    spec(
        "crumble",
        "Crumble Run",
        "Every tile you stand on gives way. Keep moving.",
        Controls::Move,
        |c, s| Box::new(crate::crumble::CrumbleRun::new(c, s)),
    ),
    spec(
        "hotpotato",
        "Hot Potato Panic",
        "Touch someone to pass the bomb before the fuse ends.",
        Controls::Move,
        |c, s| Box::new(crate::potato::HotPotato::new(c, s)),
    ),
    spec(
        crate::relay::KEY,
        "Bomb Relay",
        "Carry the bomb through the gates and touch the next runner. The fuse gets shorter every round.",
        Controls::Move,
        |c, s| Box::new(crate::relay::BombRelay::new(c, s)),
    ),
    spec(
        "balloon",
        "Balloon Brawl",
        "Dash into a rival to burst a balloon. Lose four and you are out.",
        Controls::MoveAction,
        |c, s| Box::new(crate::balloon::BalloonBrawl::new(c, s)),
    ),
    spec(
        "sumo",
        "Sumo",
        "Shove your rivals off the platform. It keeps shrinking.",
        Controls::Move,
        |c, s| Box::new(crate::sumo::Sumo::new(c, s)),
    ),
    spec(
        "ledge",
        "Ledge Shuffle",
        "Shove rivals off a ledge that crumbles from the rim in. Stand still to brace. Last one up wins.",
        Controls::MoveAction,
        |c, s| Box::new(crate::ledge::LedgeShuffle::new(c, s)),
    ),
    spec(
        "coins",
        "Coin Scramble",
        "Grab the coins raining in. Charge a rival to shake their coins loose.",
        Controls::MoveAction,
        |c, s| Box::new(crate::coins::CoinScramble::new(c, s)),
    ),
    spec(
        "target",
        "Target Frenzy",
        "Race to hit the shared wall light. Faster reactions score more.",
        Controls::FirstPerson,
        |c, s| paint(crate::paint_variant::PaintVariant::TargetFrenzy, c, s),
    ),
    spec(
        "popgun",
        "Popgun Knockout",
        "One hit knocks you out. Last player standing wins.",
        Controls::FirstPerson,
        |c, s| paint(crate::paint_variant::PaintVariant::PopgunKnockout, c, s),
    ),
    spec(
        "ricochet",
        "Ricochet Rumble",
        "Use every piece of cover in a paint rumble.",
        Controls::FirstPerson,
        |c, s| paint(crate::paint_variant::PaintVariant::RicochetRumble, c, s),
    ),
    BoutSpec {
        format: Format::Teams,
        ..spec(
            "retake",
            "Site Retake",
            "Attackers defend the planted core. Defenders retake and defuse.",
            Controls::FirstPerson,
            |c, s| paint(crate::paint_variant::PaintVariant::SiteRetake, c, s),
        )
    },
    spec(
        crate::hill::KEY,
        "King of the Hill",
        "Hold the summit while the slope and everyone else push you off. Small builds climb faster; broad builds hold ground and recover sooner.",
        Controls::Move,
        |c, s| Box::new(crate::hill::KingOfTheHill::new(c, s)),
    ),
    BoutSpec {
        format: Format::Teams,
        ..spec(
            crate::speedball::KEY,
            "Speedball",
            "Hang the centre flag at their station or take everyone out. First to three rounds.",
            Controls::FirstPerson,
            |c, s| Box::new(crate::speedball::Speedball::new(c, s)),
        )
    },
    spec(
        crate::memory::KEY,
        "Memory Tiles",
        "Watch the tiles light up, then walk them back in order and stomp each one. Small builds move faster; broad builds have a wider stomp. One wrong tile and you are out.",
        Controls::MoveAction,
        |c, s| Box::new(crate::memory::MemoryTiles::new(c, s)),
    ),
    spec(
        crate::rising::KEY,
        "Rising Water",
        "The arena is flooding. Jump up the platforms before they crumble. Small builds jump higher and leave pads standing longer; broad builds land and hold their ground more easily.",
        Controls::MoveAction,
        |c, s| Box::new(crate::rising::RisingWater::new(c, s)),
    ),
    spec(
        crate::minecart::KEY,
        "Minecart Rush",
        "Lean into each junction to take the short branch. Ram a rival and you both get knocked back.",
        Controls::Move,
        |c, s| Box::new(crate::minecart::MinecartRush::new(c, s)),
    ),
    spec(
        "tank",
        "Tank Clash",
        "Bounce shells off the walls. Small hulls drive and turn faster; broad hulls reload sooner. Most wrecks wins.",
        Controls::MoveAim,
        |c, s| Box::new(crate::tank::TankClash::new(c, s)),
    ),
    BoutSpec {
        format: Format::Teams,
        ..spec(
            crate::tug::KEY,
            "Tug of War",
            "Alternate your presses to heave the rope. Broad pullers haul farther; small pullers keep a faster rhythm.",
            Controls::MoveAction,
            |c, s| Box::new(crate::tug::TugOfWar::new(c, s)),
        )
    },
    spec(
        crate::buzzer::KEY,
        "Buzzer Round",
        "Quick questions for everyone at once. The first right answer scores. One guess each.",
        Controls::Move,
        |c, s| Box::new(crate::buzzer::BuzzerRound::new(c, s)),
    ),
    spec(
        crate::lineup::KEY,
        "Lineup",
        "Study the parade. The lights drop and someone changes. Click who changed, fast. Wrong clicks lock you out.",
        Controls::MoveAction,
        |c, s| Box::new(crate::lineup::Lineup::new(c, s)),
    ),
    spec(
        crate::ghosts::KEY,
        "Ghost Busting",
        "Hold a ghost in your vacuum's cone to suck it in. Gold is worth three; the big one takes two of you.",
        Controls::FirstPerson,
        |c, s| Box::new(crate::ghosts::GhostBusting::new(c, s)),
    ),
    spec(
        crate::stencil::KEY,
        "Stencil Rush",
        "Trace the glowing outline with your cutting torch. Stay on the line, finish fast. Best cut takes the round.",
        Controls::MoveAim,
        |c, s| Box::new(crate::stencil::StencilRush::new(c, s)),
    ),
    spec(
        crate::teeter::KEY,
        "Tower Teeter",
        "Stack furniture on your raft as the sea gets rougher. Tallest tower standing at the horn wins; pieces in the water cost height.",
        Controls::MoveAim,
        |c, s| Box::new(crate::teeter::TowerTeeter::new(c, s)),
    ),
    spec(
        crate::glass::KEY,
        "Glass Cannon",
        "Shoot panes in your color. Small builds fire sooner; broad marbles forgive lead. A rival's pane gives them the point.",
        Controls::FirstPerson,
        |c, s| Box::new(crate::glass::GlassCannon::new(c, s)),
    ),
    spec(
        crate::echo::KEY,
        "Echo Chamber",
        "Watch the chimes ring, then play them back. The room turns in between, so follow the colors, not the spots. Two misses and you are out.",
        Controls::MoveAction,
        |c, s| Box::new(crate::echo::EchoChamber::new(c, s)),
    ),
    spec(
        crate::lastfloor::KEY,
        "Last Floor",
        "Jump off the falling elevator onto a passing floor. Lower pays more. Ride to the bottom and you crash.",
        Controls::MoveAction,
        |c, s| Box::new(crate::lastfloor::LastFloor::new(c, s)),
    ),
    spec(
        crate::fuse::KEY,
        "Overcooked Fuse",
        "Hold the lit cannonball to earn. Pass it before it blows. Broad builds swat more easily; small builds recover faster.",
        Controls::MoveAim,
        |c, s| Box::new(crate::fuse::OvercookedFuse::new(c, s)),
    ),
    spec(
        crate::mugshot::KEY,
        "Mugshot",
        "A witness describes the suspect. Build the face from your kit, then vote for the best match in the lineup.",
        Controls::Move,
        |c, s| Box::new(crate::mugshot::Mugshot::new(c, s)),
    ),
    spec(
        crate::blueprints::KEY,
        "Blueprints",
        "Name the object as it is revealed. First right answer scores most; a wrong guess locks you out.",
        Controls::MoveAction,
        |c, s| Box::new(crate::blueprints::Blueprints::new(c, s)),
    ),
    spec(
        crate::diner::KEY,
        "High Stakes Diner",
        "Five cuts, one perfect at the buzzer. Read the sear, sizzle and smoke, pick it, and bet chips. Early locks pay better odds.",
        Controls::MoveAction,
        |c, s| Box::new(crate::diner::HighStakesDiner::new(c, s)),
    ),
    BoutSpec {
        format: Format::Teams,
        ..spec(
            crate::bridgecrew::KEY,
            "Bridge Crew",
            crate::bridgecrew::RULE,
            Controls::MoveAction,
            |c, s| Box::new(crate::bridgecrew::BridgeCrew::new(c, s)),
        )
    },
    BoutSpec {
        min_players: 3,
        max_players: 6,
        ..spec(
            crate::gallery::KEY,
            "Ghost in the Gallery",
            "One ghost steals paintings in the dark. Guards hold a flashlight on it to catch it. Four paintings wins it for the ghost.",
            Controls::MoveAim,
            |c, s| Box::new(crate::gallery::GhostGallery::new(c, s)),
        )
    },
    spec(
        crate::rime::KEY,
        "Rime Rink",
        "Slide across the ice and ring the lit floor bell before it moves. Carry your momentum through each turn.",
        Controls::Move,
        |c, s| Box::new(crate::rime::RimeRink::new(c, s)),
    ),
    spec(
        crate::flux_skip::KEY,
        "Flux Skip",
        "Move around the court and spring over each expanding energy wave. Clean timing scores extra.",
        Controls::MoveAction,
        |c, s| Box::new(crate::flux_skip::FluxSkip::new(c, s)),
    ),
    spec(
        crate::powder::KEY,
        "Powder Pop",
        "Build sled speed on an open snow bowl. Tap at a lift ramp, land clean, then use a different ramp to grow your combo.",
        Controls::MoveAction,
        |c, s| Box::new(crate::powder::PowderPop::new(c, s)),
    ),
    spec(crate::pet_arena::KEYS[0], crate::pet_arena::NAMES[0], crate::pet_arena::RULES[0], Controls::MoveAim, |c, s| Box::new(crate::pet_arena::PetArena::new(0, c, s))),
    BoutSpec { format: Format::Teams, min_players: 8, ..spec(crate::pet_arena::KEYS[1], crate::pet_arena::NAMES[1], crate::pet_arena::RULES[1], Controls::MoveAim, |c, s| Box::new(crate::pet_arena::PetArena::new(1, c, s))) },
    BoutSpec { format: Format::Teams, min_players: 8, max_players: 8, ..spec(crate::pet_arena::YULE_KEY, crate::pet_arena::YULE_NAME, crate::pet_arena::YULE_RULES, Controls::MoveAim, |c, s| Box::new(crate::pet_arena::PetArena::new_yule(c, s))) },
    BoutSpec { format: Format::Teams, min_players: 10, max_players: 10, ..spec(crate::pet_arena::SUMMIT_KEY, crate::pet_arena::SUMMIT_NAME, crate::pet_arena::SUMMIT_RULES, Controls::MoveAim, |c, s| Box::new(crate::pet_arena::PetArena::new_summit(c, s))) },
    BoutSpec { format: Format::Teams, max_players: 2, ..spec(crate::pet_arena::DUEL_KEY, crate::pet_arena::DUEL_NAME, crate::pet_arena::DUEL_RULES, Controls::MoveAim, |c, s| Box::new(crate::pet_arena::PetArena::new_crown_duel(c, s))) },
    BoutSpec { format: Format::Teams, max_players: 4, ..spec(crate::pet_arena::RUSH_2_KEY, "Snowdrift Rush 2v2", crate::pet_arena::SHORT_RULES, Controls::MoveAim, |c, s| Box::new(crate::pet_arena::PetArena::new_rush_sized(c, s, 2))) },
    BoutSpec { format: Format::Teams, max_players: 10, ..spec(crate::pet_arena::SHORT_KEY, crate::pet_arena::SHORT_NAME, crate::pet_arena::SHORT_RULES, Controls::MoveAim, |c, s| Box::new(crate::pet_arena::PetArena::new_short(c, s))) },
    BoutSpec { format: Format::Teams, max_players: 8, ..spec(crate::pet_arena::RUSH_4_KEY, "Snowdrift Rush 4v4", crate::pet_arena::SHORT_RULES, Controls::MoveAim, |c, s| Box::new(crate::pet_arena::PetArena::new_rush_sized(c, s, 4))) },
    BoutSpec { format: Format::Teams, max_players: 10, ..spec(crate::pet_arena::RUSH_5_KEY, "Snowdrift Rush 5v5", crate::pet_arena::SHORT_RULES, Controls::MoveAim, |c, s| Box::new(crate::pet_arena::PetArena::new_rush_sized(c, s, 5))) },
    BoutSpec { format: Format::Teams, min_players: 10, max_players: 10, ..spec(crate::pet_arena::TRAIN_KEY, crate::pet_arena::TRAIN_NAME, crate::pet_arena::TRAIN_RULES, Controls::MoveAim, |c, s| Box::new(crate::pet_arena::PetArena::new_train(c, s))) },
    // Full-blown arcade sports & dynamic racing lineup
    BoutSpec {
        format: Format::Teams,
        max_players: 10,
        ..spec(
            crate::soccer::KEY,
            "Arcade Soccer",
            "Dribble, pass, and blast goals past the enemy keeper. Slide-tackle to steal the ball!",
            Controls::MoveAction,
            |c, s| Box::new(crate::soccer::ArcadeSoccer::new(c, s)),
        )
    },
    BoutSpec {
        format: Format::Teams,
        max_players: 10,
        ..spec(
            crate::hockey::KEY,
            "Ice Hockey",
            "Carve the ice, hammer slapshots from anywhere, and body-check rivals into the boards!",
            Controls::MoveAction,
            |c, s| Box::new(crate::hockey::IceHockey::new(c, s)),
        )
    },
    BoutSpec {
        format: Format::Teams,
        max_players: 10,
        ..spec(
            crate::basketball::KEY,
            "Street Basketball",
            "Drive for explosive slam dunks or drain 3-pointers from beyond the arc. Jump to block and rebound!",
            Controls::MoveAction,
            |c, s| Box::new(crate::basketball::StreetBasketball::new(c, s)),
        )
    },
    BoutSpec {
        format: Format::Teams,
        max_players: 10,
        ..spec(
            crate::football::KEY,
            "Arcade Football",
            "Four downs to drive for a touchdown — throw forward passes, run, juke, intercept, and wrap-up tackle!",
            Controls::MoveAction,
            |c, s| Box::new(crate::football::ArcadeFootball::new(c, s)),
        )
    },
    BoutSpec {
        format: Format::Teams,
        max_players: 10,
        ..spec(
            crate::volleyball::KEY,
            "Arcade Volleyball",
            "Stand in the glowing landing ring to bump, set, and jump-spike the ball over the net!",
            Controls::MoveAction,
            |c, s| Box::new(crate::volleyball::ArcadeVolleyball::new(c, s)),
        )
    },
    BoutSpec {
        format: Format::Teams,
        max_players: 10,
        ..spec(
            crate::tennis::KEY,
            "Arcade Tennis",
            "Time clean forehands, lobs, and overhead smashes before the second bounce to win the rally!",
            Controls::MoveAction,
            |c, s| Box::new(crate::tennis::ArcadeTennis::new(c, s)),
        )
    },
    BoutSpec {
        max_players: 10,
        ..spec(
            crate::jetski::KEY,
            "Jet Ski Wave Race",
            "Carve through tropical ocean swells, hit floating ramps and boost rings, and blast jet turbo to finish first!",
            Controls::MoveAction,
            |c, s| Box::new(crate::jetski::JetSkiRace::new(c, s)),
        )
    },
    BoutSpec {
        max_players: 10,
        ..spec(
            crate::kart::KEY,
            "Kart Grand Prix",
            "Drift around dynamic shifting corners for mini-turbo boosts, dodge track sweepers, and cross the line first!",
            Controls::MoveAction,
            |c, s| Box::new(crate::kart::KartGrandPrix::new(c, s)),
        )
    },
];

pub fn find(key: &str) -> Option<&'static BoutSpec> {
    BOUTS.iter().find(|spec| spec.key == key)
}

/// The bout as a room plays it, with every bot on its form for the day.
pub fn create(key: &str, contestants: &[Contestant], seed: u64) -> Option<Box<dyn Bout>> {
    // A one-step skill gap plays differently in each bout; keep the favorite beatable.
    let scale = match key {
        "redlight" | "glass" => 1.5,
        "stencil" | "race" => 1.2,
        "lineup" | "blueprints" => 0.5,
        "crumble" => 0.4,
        // Crownfall's three difficulties are tiers; a bot plays its tier.
        key if crate::pet_arena::is_crownfall(key) => 0.0,
        _ => 1.0,
    };
    find(key).map(|spec| (spec.create)(&on_form_scaled(contestants, seed, scale), seed))
}
