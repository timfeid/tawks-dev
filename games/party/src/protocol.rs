use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::board::{Item, Map, Taunt, Upgrade};
use crate::room::RoomView;
use crate::roster::Character;

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMsg {
    RefreshCostume,
    /// Purchase a Snowdrift champion or skin from champ select using account tickets.
    BuySnowdriftItem {
        product_id: String,
        #[serde(default)]
        expected_price: Option<i32>,
    },
    Face { yaw: f32 },
    PositionInput { x: f32, z: f32 },
    ActivateItem,
    CancelItem,
    RaidInput { x:f32, z:f32, yaw:f32 },
    RaidSlash,
    CrawlerInput {x:f32,z:f32},
    RaidFire {on:bool,yaw:f32},
    BuyCandy,
    JoinCandyVisit,
    CandyVisitInput{x:f32,z:f32},
    DriveInput {throttle:f32,steer:f32,#[serde(default)] horn:bool},
    Hello {
        token: String,
        /// A voice companion: it is sent this user's proximity mix and may
        /// report whether they are talking. It never plays.
        #[serde(default)]
        voice: bool,
    },
    Input {
        x: f32,
        z: f32,
        #[serde(default)]
        yaw: f32,
        #[serde(default)]
        pitch: f32,
        #[serde(default)]
        jump: bool,
        #[serde(default)]
        crouch: bool,
        #[serde(default)]
        arena_target: Option<crate::bout::ArenaTarget>,
        #[serde(default)]
        reach: f32,
    },
    Fire {
        #[serde(default)]
        yaw: f32,
        #[serde(default)]
        pitch: f32,
    },
    /// A standing order for a Crownfall champion; `seq` comes back in the
    /// seat's snapshot once the order is applied.
    ArenaOrder {
        seq: u32,
        order: crate::bout::ArenaOrder,
    },
    ArenaCast {
        seq: u32,
        #[serde(flatten)]
        cast: crate::bout::ArenaCast,
    },
    ArenaCommand {
        command: crate::bout::ArenaCommand,
    },
    /// One tap for a bout that counts presses, sent the moment it happens.
    Press {
        hand: crate::bout::Press,
    },
    ChooseGame {
        key: String,
    },
    /// A vote for the next bout of a Tawkathon round.
    Vote {
        key: String,
    },
    /// A 1 to 5 rating of the bout just played, with an optional note.
    Feedback {
        rating: u8,
        #[serde(default)]
        note: String,
    },
    ChooseSkill {
        level: String,
    },
    ChooseMap {
        map: Map,
    },
    /// The host's Crownfall setup card. A field left out keeps its value.
    CrownfallSetup {
        #[serde(default)]
        split: Option<bool>,
        #[serde(default)]
        side: Option<u8>,
    },
    /// The host's Crownfall format: Clash, Rush or Duel by its bout key. In
    /// the open room it starts the room again in that format.
    CrownfallFormat {
        key: String,
    },
    /// Sit down in the Crownfall room, or in the match it is running. `prefer`
    /// lists the positions the sender likes (0 Top, 1 Carry, 2 Support,
    /// 3 Roamer), most played first; `seat` names a bot's seat (team * 4 +
    /// slot) in place of the room's suggestion.
    CrownfallJoin {
        #[serde(default)]
        prefer: Vec<u8>,
        #[serde(default)]
        seat: Option<u8>,
    },
    /// Watch the Crownfall match without a seat in it.
    CrownfallWatch,
    /// The host's Start in the Crownfall room.
    CrownfallBegin,
    /// Stop playing a Crownfall match for good, or stop watching: a bot
    /// keeps the champion and the sender stays in the lobby.
    CrownfallLeave,
    /// The host ends the Crownfall room or match for everyone, with no result.
    CrownfallEnd,
    /// Return a room back to the lobby / game picker when the game hasn't started
    /// yet or no human players remain alive.
    ReturnToLobby,
    /// Cross-lobby challenge: create a 4-character invite code for a Snowdrift format.
    ChallengeCreate {
        format: String,
    },
    /// Cross-lobby challenge: join an existing challenge by code.
    ChallengeJoin {
        code: String,
    },
    /// Cancel an active challenge created by this lobby.
    ChallengeCancel,
    /// Cross-lobby quick matchmaking queue join.
    QueueJoin {
        format: String,
        #[serde(default)]
        ranked: bool,
    },
    /// Leave the matchmaking queue.
    QueueLeave,
    /// Return from a cross-lobby match back to the player's home lobby.
    ReturnHome,
    /// Query ranked profile and leaderboard for `queue` (default `"snowdrift"`).
    RankedQuery {
        #[serde(default)]
        queue: String,
        #[serde(default)]
        scope: Option<String>,
    },
    /// Commend another human player in the match (`kind`: `"gg"` | `"clutch"` | `"team_player"`).
    GiveProps {
        seat: u8,
        kind: String,
    },
    /// A whole Tawkathon, or a single bout.
    ChooseMode {
        party: bool,
    },
    ChooseRounds { rounds:u8 },
    ChooseCity {police:u8,jobs:u8,#[serde(default)]host_police:bool},
    StartCity {#[serde(default)]watch:bool},
    CityAction {held:bool,#[serde(default)]suction:bool},
    CityTool {tool:crate::city_heist::Tool},
    CityAutomate {on:bool},
    CityReady,
    CityVehicle,
    CityResetCar,
    CityTrace {x:f32,y:f32},
    CityStruggle,
    CityCheck {input:crate::city_heist::CheckInput},
    CitySlip {input:crate::city_slip::SlipInput},
    CityItem {act:crate::city_heist::ItemAct,#[serde(default)]yaw:f32},
    CityDodge {#[serde(default)]yaw:f32},
    CityTakedown {#[serde(default)]yaw:f32},
    CityCallout {#[serde(default)]yaw:f32},
    CityClarity {held:bool},
    /// The host switching one of the city's optional rules, in the lobby.
    CityRule {rule:crate::city_heist::Rule,on:bool},
    /// A jailed robber taking the deal.
    CityDeal,
    /// A jailed robber choosing the teammate to follow.
    CityWatch {seat:u8},
    Pick {
        character: String,
    },
    Start,
    StartParty,
    /// Done practising; the bout counts in once everyone is.
    Ready,
    /// The host turning pairs on or off.
    ChoosePairs {
        on: bool,
    },
    /// The host turning the mature game on or off.
    ChooseMature {
        on: bool,
    },
    /// A dev stack's sandbox, and its tools.
    StartSandbox {
        #[serde(default)]
        costume: Option<crate::roster::Costume>,
    },
    /// Free-roam Cops & Robbers, gated like StartSandbox.
    StartCitySandbox {
        #[serde(default = "officer")]
        police: bool,
    },
    Dev {
        tool: crate::room::DevAction,
    },
    UseItem {
        item: Item,
        target: Option<u8>,
        #[serde(default)]
        number: Option<u8>,
    },
    PassItems,
    Roll,
    /// Buy an item or a vacuum upgrade at the shop, or neither to walk on.
    Shop {
        #[serde(default)]
        item: Option<Item>,
        #[serde(default)]
        upgrade: Option<Upgrade>,
    },
    FireCannon {
        power: u8,
        /// Where the fuse needle was stopped, 0 to 1; the middle flies true.
        #[serde(default)]
        stop: Option<f32>,
    },
    /// Throw the bomb: `yaw` the way (0 is +z, a quarter turn +x), `pitch`
    /// how steeply in radians, `power` from 0 to 1.
    Lob {
        yaw: f32,
        pitch: f32,
        power: f32,
    },
    /// Pull in the coins and a crate near you, once a turn.
    Suck,
    /// Point the vacuum (0 is +z, a quarter turn +x), turn it on or off, and
    /// suck or blow.
    Vacuum {
        yaw: f32,
        on: bool,
        #[serde(default)]
        blow: bool,
    },
    /// No target id or reward claim: the server checks the held aim while walking.
    WalkVacuum {
        yaw: f32,
        pitch: f32,
        on: bool,
        #[serde(default)]
        blow: bool,
    },
    StowVacuum,
    /// Hold on against someone else's vacuum while it drains you, or let go.
    Brace {
        on: bool,
    },
    /// Throw the crate you are holding.
    ThrowCrate,
    /// Throw the snowball you are holding.
    ThrowSnowball,
    /// Stop the skill check of the item in hand at `stop` (0 to 1, best at 0.5).
    Check {
        stop: f32,
    },
    /// Swing the bat toward `yaw`, the timing needle stopped at `stop` (0 to 1, best at 0.5).
    Swing {
        yaw: f32,
        stop: f32,
    },
    Bet {
        coins: i32,
    },
    Taunt {
        taunt: Taunt,
    },
    ChooseBranch {
        node: u8,
    },
    EndTurn,
    AddBot,
    RemoveBot {
        seat: u8,
    },
    /// A move in the table game, in that game's own shape.
    Table {
        action: Value,
    },
    /// Start or stop filming the room for the channel's files.
    Record {
        on: bool,
    },
    Ping {
        t: f64,
    },
    /// Sent after the hello by a client that can apply `delta` messages.
    SnapshotMode {
        delta: bool,
    },
    /// The client lost its base; the next snapshot must be whole.
    Resync,
}

impl ClientMsg{
    pub fn allowed_while_candy_paused(&self)->bool{matches!(self,Self::JoinCandyVisit|Self::CandyVisitInput{..}|Self::BuyCandy|Self::Ping{..}|Self::SnapshotMode{..}|Self::Resync|Self::Feedback{..}|Self::Dev{tool:crate::room::DevAction::Exit})}
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMsg<'a> {
    Welcome {
        user_id: &'a str,
        match_id: &'a str,
        roster: &'a [Character],
        tick_hz: u32,
        snapshot_hz: u32,
        guest: bool,
    },
    Room {
        room: RoomView,
        spectating: bool,
    },
    Snap {
        tick: u64,
        game: Value,
        events: Vec<Value>,
    },
    /// A patch (`snapdelta`) against the game this connection was sent last.
    Delta {
        tick: u64,
        patch: Value,
        events: Vec<Value>,
    },
    /// A listener's proximity mix: how loudly to play each seated player.
    VoiceMix {
        active: bool,
        gains: Vec<VoiceGainMsg>,
    },
    Pong {
        t: f64,
    },
    /// One seat's view of the card table; hands and face-down cards differ per seat.
    Table {
        game: &'static str,
        view: Value,
    },
    FeedbackResult{number:u32,with_note:bool,saved:bool,rewarded:bool,#[serde(skip_serializing_if="Option::is_none")]message:Option<String>},
    ChallengeState {
        active: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        code: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        format: Option<String>,
    },
    QueueState {
        active: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        format: Option<String>,
        ranked: bool,
        elapsed_secs: u32,
        queued_players: usize,
        needed_players: usize,
        status: String,
    },
    RankedProfile {
        queue: String,
        profile: crate::ranked::RankProfile,
    },
    RankedLeaderboard {
        queue: String,
        #[serde(default)]
        scope: String,
        entries: Vec<crate::ranked::LeaderEntry>,
        #[serde(skip_serializing_if = "Option::is_none")]
        me: Option<crate::ranked::LeaderEntry>,
    },
    RankedMatchDelta {
        match_id: String,
        queue: String,
        deltas: Vec<crate::ranked::RankDelta>,
    },
    PropsUpdate {
        counts: Vec<crate::ranked::SeatProps>,
        #[serde(skip_serializing_if = "Option::is_none")]
        last_giver_seat: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        last_target_seat: Option<u8>,
        #[serde(skip_serializing_if = "Option::is_none")]
        last_kind: Option<String>,
    },
    StorePurchaseResult {
        ok: bool,
        product_id: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        tickets: Option<i32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },
    Error {
        message: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        code: Option<&'a str>,
    },
}

fn officer() -> bool {
    true
}

#[cfg(test)]
mod arena_target_tests {
    use super::ClientMsg;
    use crate::bout::{ArenaCast, ArenaCommand, ArenaOrder, ArenaTarget};

    #[test]
    fn the_crownfall_room_messages_parse() {
        let parse = |text: &str| serde_json::from_str::<ClientMsg>(text).unwrap();
        assert!(matches!(parse(r#"{"type":"crownfall_join","prefer":[1,3,0,2]}"#),
            ClientMsg::CrownfallJoin { prefer, seat: None } if prefer == [1, 3, 0, 2]));
        assert!(matches!(parse(r#"{"type":"crownfall_join"}"#),
            ClientMsg::CrownfallJoin { prefer, seat: None } if prefer.is_empty()));
        assert!(matches!(parse(r#"{"type":"crownfall_join","seat":5}"#),
            ClientMsg::CrownfallJoin { seat: Some(5), .. }));
        assert!(matches!(parse(r#"{"type":"crownfall_watch"}"#), ClientMsg::CrownfallWatch));
        assert!(matches!(parse(r#"{"type":"crownfall_begin"}"#), ClientMsg::CrownfallBegin));
        assert!(matches!(parse(r#"{"type":"crownfall_setup","split":true}"#),
            ClientMsg::CrownfallSetup { split: Some(true), .. }));
        use crate::bout::ArenaCommand;
        for (text, command) in [
            (r#"{"kind":"swap_ask","seat":6}"#, ArenaCommand::SwapAsk { seat: 6 }),
            (r#"{"kind":"swap_answer","yes":true}"#, ArenaCommand::SwapAnswer { yes: true }),
            (r#"{"kind":"swap_cancel"}"#, ArenaCommand::SwapCancel),
        ] {
            let message = format!(r#"{{"type":"arena_command","command":{text}}}"#);
            assert!(matches!(parse(&message), ClientMsg::ArenaCommand { command: got } if got == command));
        }
    }
    #[test]
    fn crownfall_leave_and_end_parse_from_their_bare_shapes() {
        assert!(matches!(serde_json::from_str::<ClientMsg>(r#"{"type":"crownfall_leave"}"#).unwrap(),
            ClientMsg::CrownfallLeave));
        assert!(matches!(serde_json::from_str::<ClientMsg>(r#"{"type":"crownfall_end"}"#).unwrap(),
            ClientMsg::CrownfallEnd));
    }
    #[test]
    fn old_inputs_and_exact_arena_orders_decode() {
        let old: ClientMsg = serde_json::from_str(r#"{"type":"input","x":0,"z":0}"#).unwrap();
        assert!(matches!(old, ClientMsg::Input { arena_target: None, .. }));
        let champ: ClientMsg = serde_json::from_str(r#"{"type":"input","x":0,"z":0,"arena_target":{"kind":"champion","seat":3}}"#).unwrap();
        assert!(matches!(champ, ClientMsg::Input { arena_target: Some(ArenaTarget::Champion { seat: 3 }), .. }));
        let minion: ClientMsg = serde_json::from_str(r#"{"type":"input","x":0,"z":0,"arena_target":{"kind":"minion","id":42}}"#).unwrap();
        assert!(matches!(minion, ClientMsg::Input { arena_target: Some(ArenaTarget::Minion { id: 42 }), .. }));
        let tower: ClientMsg = serde_json::from_str(r#"{"type":"input","x":0,"z":0,"arena_target":{"kind":"tower","index":7}}"#).unwrap();
        assert!(matches!(tower, ClientMsg::Input { arena_target: Some(ArenaTarget::Tower { index: 7 }), .. }));
        let crown: ClientMsg = serde_json::from_str(r#"{"type":"input","x":0,"z":0,"arena_target":{"kind":"crown"}}"#).unwrap();
        assert!(matches!(crown, ClientMsg::Input { arena_target: Some(ArenaTarget::Crown), .. }));
    }

    #[test]
    fn arena_orders_decode_with_their_sequence() {
        let order = |text: &str| match serde_json::from_str::<ClientMsg>(text).unwrap() {
            ClientMsg::ArenaOrder { seq, order } => (seq, order),
            other => panic!("not an order: {other:?}"),
        };
        assert_eq!(order(r#"{"type":"arena_order","seq":4,"order":{"kind":"move","x":1.5,"z":-2}}"#),
            (4, ArenaOrder::Move { x: 1.5, z: -2.0 }));
        assert_eq!(order(r#"{"type":"arena_order","seq":5,"order":{"kind":"attack","target":{"kind":"minion","id":42}}}"#),
            (5, ArenaOrder::Attack { target: ArenaTarget::Minion { id: 42 } }));
        assert_eq!(order(r#"{"type":"arena_order","seq":6,"order":{"kind":"attack_move","x":0,"z":3}}"#),
            (6, ArenaOrder::AttackMove { x: 0.0, z: 3.0 }));
        assert_eq!(order(r#"{"type":"arena_order","seq":7,"order":{"kind":"stop"}}"#), (7, ArenaOrder::Stop));
        assert_eq!(order(r#"{"type":"arena_order","seq":8,"order":{"kind":"hold"}}"#), (8, ArenaOrder::Hold));
        assert!(serde_json::from_str::<ClientMsg>(r#"{"type":"arena_order","order":{"kind":"hold"}}"#).is_err());
        for sent in [ArenaOrder::Move { x: 1.0, z: 2.0 }, ArenaOrder::Stop,
            ArenaOrder::Attack { target: ArenaTarget::Crown }] {
            let text = serde_json::json!({"type":"arena_order","seq":1,"order":sent}).to_string();
            assert_eq!(order(&text), (1, sent));
        }
    }

    #[test]
    fn arena_casts_decode_with_and_without_a_target() {
        let cast = |text: &str| match serde_json::from_str::<ClientMsg>(text).unwrap() {
            ClientMsg::ArenaCast { seq, cast } => (seq, cast),
            other => panic!("not a cast: {other:?}"),
        };
        assert_eq!(cast(r#"{"type":"arena_cast","seq":9,"slot":2,"x":3.5,"z":-1}"#),
            (9, ArenaCast { slot: 2, x: 3.5, z: -1.0, target: None, to_x: None, to_z: None }));
        assert_eq!(cast(r#"{"type":"arena_cast","seq":10,"slot":0,"x":0,"z":0,"target":{"kind":"champion","seat":3}}"#),
            (10, ArenaCast { slot: 0, x: 0.0, z: 0.0, target: Some(ArenaTarget::Champion { seat: 3 }), to_x: None, to_z: None }));
        assert_eq!(cast(r#"{"type":"arena_cast","seq":11,"slot":1,"x":0,"z":0,"target":null}"#).1.target, None);
        let wall_cast = cast(r#"{"type":"arena_cast","seq":12,"slot":0,"x":1.0,"z":2.0,"to_x":5.5,"to_z":2.0}"#);
        assert_eq!(wall_cast, (12, ArenaCast { slot: 0, x: 1.0, z: 2.0, target: None, to_x: Some(5.5), to_z: Some(2.0) }));
        let plain = serde_json::to_string(&ArenaCast { slot: 0, x: 1.0, z: 2.0, target: None, to_x: None, to_z: None }).unwrap();
        assert!(!plain.contains("to_x") && !plain.contains("to_z"));
    }

    #[test]
    fn arena_commands_decode() {
        let command = |text: &str| match serde_json::from_str::<ClientMsg>(text).unwrap() {
            ClientMsg::ArenaCommand { command } => command,
            other => panic!("not a command: {other:?}"),
        };
        for (text, expected) in [
            (r#"{"kind":"rank_up","slot":3}"#, ArenaCommand::RankUp { slot: 3 }),
            (r#"{"kind":"buy","item":2}"#, ArenaCommand::Buy { item: 2 }),
            (r#"{"kind":"use_item"}"#, ArenaCommand::UseItem),
            (r#"{"kind":"recall"}"#, ArenaCommand::Recall),
            (r#"{"kind":"interact"}"#, ArenaCommand::Interact),
            (r#"{"kind":"concede"}"#, ArenaCommand::Concede),
            (r#"{"kind":"draft_preview","champion":7}"#, ArenaCommand::DraftPreview { champion: 7 }),
            (r#"{"kind":"draft_confirm","champion":7}"#, ArenaCommand::DraftConfirm { champion: 7 }),
            (r#"{"kind":"draft_unconfirm"}"#, ArenaCommand::DraftUnconfirm),
            (r#"{"kind":"draft_ban_preview","champion":3}"#, ArenaCommand::DraftBanPreview { champion: 3 }),
            (r#"{"kind":"draft_ban_confirm","champion":3}"#, ArenaCommand::DraftBanConfirm { champion: 3 }),
            (r#"{"kind":"draft_spells","spells":[2,5]}"#, ArenaCommand::DraftSpells { spells: [2, 5] }),
            (r#"{"kind":"draft_skin","skin":2}"#, ArenaCommand::DraftSkin { skin: 2 }),
            (r#"{"kind":"cast_spell","slot":1,"yaw":1.25,"reach":4.5}"#, ArenaCommand::CastSpell { slot: 1, yaw: 1.25, reach: 4.5 }),
            (r#"{"kind":"trade_seat","seat":6}"#, ArenaCommand::TradeSeat { seat: 6 }),
            (r#"{"kind":"practice_reset"}"#, ArenaCommand::PracticeReset),
            (r#"{"kind":"pick_augment","tier":1,"choice":0}"#, ArenaCommand::PickAugment { tier: 1, choice: 0 }),
            (r#"{"kind":"use_field_gadget","x":4.5,"z":-2.0}"#, ArenaCommand::UseFieldGadget { x: 4.5, z: -2.0 }),
        ] {
            assert_eq!(command(&format!(r#"{{"type":"arena_command","command":{text}}}"#)), expected);
            assert_eq!(serde_json::to_string(&expected).unwrap(), text);
        }
    }
}

/// One speaker in a listener's mix. Only a gain and a pan: never a position.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VoiceGainMsg {
    pub user_id: String,
    pub gain: f32,
    pub pan: f32,
}

/// The only messages a voice companion may send.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum VoiceMsg {
    VoiceState { speaking: bool },
}
