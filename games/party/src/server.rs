//! The WebSocket side of party rooms. One task per room ticks the simulation
//! at 60 Hz and streams snapshots at 20 Hz to everyone connected.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use axum::Router;
use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::IntoResponse;
use axum::routing::get;
use dashmap::DashMap;
use futures::{SinkExt, StreamExt};
use rand::Rng;
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;
use tracing::{error, info, warn};

use crate::auth::{self, Claims};
use crate::protocol::{ClientMsg, ServerMsg};
use crate::room::{Phase, Recording, Room, SNAPSHOT_EVERY_TICKS, TICK_DT, TICK_HZ};
use crate::roster::ROSTER;

const IDLE_ROOM_TICKS: u64 = TICK_HZ as u64 * 120;

/// Films a room from somewhere else: opens it as a spectator with the pass in
/// `watch` and records what it sees into the lobby's channel files.
pub trait SessionRecorder: Send + Sync {
    fn start(&self, match_id: &str, title: &str, recorded_by: &str, watch: serde_json::Value) -> Result<(), String>;
    fn stop(&self, match_id: &str);
}

/// Where ratings of Tawkathon bouts go: filed for the team and rewarded.
/// It returns at once and does its work in the background.
pub type FeedbackFuture=std::pin::Pin<Box<dyn std::future::Future<Output=Result<crate::feedback::FeedbackReceipt,String>>+Send>>;
pub trait FeedbackSink: Send + Sync {
    fn submit(&self,feedback:crate::room::BoutFeedback)->FeedbackFuture;
}

#[derive(Clone, Debug)]
pub enum RecorderStatus {
    Live,
    Ended(Option<String>),
}

#[derive(Clone, Debug)]
pub struct PartyConfig {
    pub bind: SocketAddr,
    pub public_url: String,
}

impl PartyConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        let bind = std::env::var("PARTY_BIND")
            .unwrap_or_else(|_| "0.0.0.0:8095".into())
            .parse()?;
        let public_url = std::env::var("PARTY_PUBLIC_URL")
            .unwrap_or_else(|_| "ws://localhost:8095/party/ws".into());
        Ok(PartyConfig { bind, public_url })
    }
}

pub(crate) enum RoomCmd {
    Connect {
        conn: u64,
        claims: Claims,
        native: bool,
        wardrobe: Option<crate::roster::Wardrobe>,
        out: mpsc::UnboundedSender<Message>,
        home_lobby_id: String,
        room_tx: tokio::sync::watch::Sender<mpsc::UnboundedSender<RoomCmd>>,
        team_lock: Option<u8>,
        origin_lobby_id: Option<String>,
    },
    Disconnect {
        conn: u64,
    },
    Client {
        conn: u64,
        msg: ClientMsg,
    },
    DetachLobby {
        lobby_id: Option<String>,
        conn: Option<u64>,
        reply: tokio::sync::oneshot::Sender<Vec<DetachedConn>>,
    },
    AttachLobby {
        conns: Vec<DetachedConn>,
        team_lock: Option<u8>,
        origin_lobby_id: Option<String>,
        start_format: Option<(String, bool)>,
    },
    QueueUpdate(Option<crate::matchmaking::QueueSnapshot>),
    FeedbackStored{conn:u64,feedback:crate::room::BoutFeedback,result:Result<crate::feedback::FeedbackReceipt,String>},
    Recorder(RecorderStatus),
    CostumeLoaded { user_id: String, wardrobe: crate::roster::Wardrobe },
    StorePurchaseDone {
        conn: u64,
        user_id: String,
        product_id: String,
        result: Result<crate::roster::Wardrobe, String>,
    },
    RankProfileLoaded {
        conn: u64,
        user_id: String,
        queue: String,
        profile: crate::ranked::RankProfile,
    },
    RankedQueryResult {
        conn: u64,
        user_id: String,
        queue: String,
        scope: String,
        profile: crate::ranked::RankProfile,
        entries: Vec<crate::ranked::LeaderEntry>,
        me: Option<crate::ranked::LeaderEntry>,
    },
    PropsLoaded {
        user_id: String,
        total_props: u64,
    },
    PropsPersisted {
        summary: crate::ranked::PropsSummary,
    },
    QueueJoinWithMmr {
        conn: u64,
        format: String,
        ranked: bool,
        avg_mmr: i32,
    },
    RankedMatchRecorded {
        match_id: String,
        queue: String,
        deltas: Vec<crate::ranked::RankDelta>,
    },
    VoiceConnect { conn: u64, user_id: String, out: mpsc::UnboundedSender<Message> },
    VoiceState { conn: u64, speaking: bool },
    VoiceDisconnect { conn: u64 },
}

pub(crate) struct DetachedConn {
    conn: u64,
    user_id: String,
    name: String,
    avatar_url: String,
    out: mpsc::UnboundedSender<Message>,
    spectator: bool,
    guest: bool,
    delta: bool,
    native: bool,
    owner: bool,
    wardrobe: Option<crate::roster::Wardrobe>,
    costume: Option<crate::roster::Costume>,
    unlocked: Option<Vec<usize>>,
    unlocked_skins: Option<Vec<u8>>,
    tickets: Option<i32>,
    home_lobby_id: String,
    room_tx: tokio::sync::watch::Sender<mpsc::UnboundedSender<RoomCmd>>,
}

struct Inner {
    wardrobe_web: std::sync::RwLock<Option<Arc<tawks_bot::web_client::WebClient>>>,
    milestone_web: std::sync::RwLock<Option<Arc<tawks_bot::web_client::WebClient>>>,
    ranked_web: std::sync::RwLock<Option<Arc<tawks_bot::web_client::WebClient>>>,
    local_ranked: Arc<crate::ranked::InMemoryRankedStore>,
    secret: [u8; 32],
    native_passes: auth::NativePasses,
    /// Rooms opened for one game only, by match id.
    pinned: dashmap::DashMap<String, String>,
    public_url: String,
    rooms: DashMap<String, mpsc::UnboundedSender<RoomCmd>>,
    next_conn: AtomicU64,
    next_match_seq: AtomicU64,
    recorder: std::sync::RwLock<Option<Arc<dyn SessionRecorder>>>,
    feedback: std::sync::RwLock<Option<Arc<dyn FeedbackSink>>>,
    challenge_registry: std::sync::Mutex<crate::matchmaking::ChallengeRegistry>,
    matchmaker: std::sync::Mutex<crate::matchmaking::Matchmaker>,
    queue_fill_timeout: std::sync::RwLock<Duration>,
    active_match: DashMap<String, (String, u8)>,
    recent_rivals: DashMap<String, Vec<String>>,
    quic_addr: std::sync::RwLock<Option<SocketAddr>>,
    quic_cert_sha256: std::sync::RwLock<Option<String>>,
}

#[derive(Clone)]
pub struct PartyServer {
    inner: Arc<Inner>,
}

impl PartyServer {
    pub async fn start(config: PartyConfig) -> anyhow::Result<Self> {
        Self::start_with(config, Router::new()).await
    }

    /// Starts the party socket with more routes served on the same port.
    pub async fn start_with(config: PartyConfig, extra: Router) -> anyhow::Result<Self> {
        let secret = signing_secret("PARTY_SECRET");
        let server = PartyServer {
            inner: Arc::new(Inner {
                wardrobe_web: std::sync::RwLock::new(None),
                milestone_web: std::sync::RwLock::new(None),
                ranked_web: std::sync::RwLock::new(None),
                local_ranked: Arc::new(crate::ranked::InMemoryRankedStore::default()),
                secret,
                native_passes: auth::NativePasses::default(),
                pinned: dashmap::DashMap::new(),
                public_url: config.public_url.clone(),
                rooms: DashMap::new(),
                next_conn: AtomicU64::new(1),
                next_match_seq: AtomicU64::new(1),
                recorder: std::sync::RwLock::new(None),
                feedback: std::sync::RwLock::new(None),
                challenge_registry: std::sync::Mutex::new(Default::default()),
                matchmaker: std::sync::Mutex::new(Default::default()),
                queue_fill_timeout: std::sync::RwLock::new(Duration::from_secs(15)),
                active_match: DashMap::new(),
                recent_rivals: DashMap::new(),
                quic_addr: std::sync::RwLock::new(None),
                quic_cert_sha256: std::sync::RwLock::new(None),
            }),
        };
        let mm_server = server.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(1));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                interval.tick().await;
                let fill_timeout = *mm_server.inner.queue_fill_timeout.read().unwrap();
                let (matches, statuses) = {
                    let mut mm = mm_server.inner.matchmaker.lock().unwrap();
                    let matches = mm.poll_matches(fill_timeout);
                    let statuses = mm.all_statuses_at(std::time::Instant::now());
                    (matches, statuses)
                };
                for (lobby_id, snap) in statuses {
                    if let Some(tx) = mm_server.inner.rooms.get(&lobby_id) {
                        let _ = tx.send(RoomCmd::QueueUpdate(Some(snap)));
                    }
                }
                for pair in matches {
                    let srv = mm_server.clone();
                    let mm_match_id = srv.next_cross_lobby_id("mm");
                    tokio::spawn(async move {
                        handoff_lobbies(
                            srv,
                            mm_match_id,
                            pair.format,
                            pair.ranked,
                            pair.blue_lobbies,
                            pair.red_lobbies,
                            false,
                        )
                        .await;
                    });
                }
            }
        });
        let app = Router::new()
            .route("/party/ws", get(ws_handler))
            .route("/party/health", get(|| async { "ok" }))
            .route("/party/quic-info", get(quic_info_handler))
            .route("/party/native-pass", axum::routing::post(native_pass_handler).layer(axum::extract::DefaultBodyLimit::max(32 * 1024)))
            .with_state(server.clone())
            .merge(extra);
        let listener = tokio::net::TcpListener::bind(config.bind).await?;
        let bound_tcp = listener.local_addr()?;
        // Start companion QUIC UDP listener for zero-HoL-blocking competitive gameplay.
        // Port defaults to PARTY_QUIC_BIND, or same IP + port 0 (if TCP was ephemeral) or TCP port + 1.
        let quic_bind = std::env::var("PARTY_QUIC_BIND")
            .ok()
            .and_then(|s| s.parse::<SocketAddr>().ok())
            .unwrap_or_else(|| {
                let port = if config.bind.port() == 0 {
                    0
                } else {
                    bound_tcp.port().saturating_add(1)
                };
                SocketAddr::new(bound_tcp.ip(), port)
            });
        match crate::quic::spawn_quic_listener(server.clone(), quic_bind) {
            Ok((qaddr, pin)) => {
                *server.inner.quic_addr.write().unwrap() = Some(qaddr);
                *server.inner.quic_cert_sha256.write().unwrap() = Some(pin);
            }
            Err(err) => {
                warn!(error = %err, quic_bind = %quic_bind, "party QUIC listener unavailable; continuing on WebSocket only");
            }
        }
        info!(bind = %bound_tcp, public_url = %config.public_url, quic = ?server.quic_addr(), "party server listening");
        tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, app).await {
                error!(error = %e, "party server stopped");
            }
        });
        Ok(server)
    }

    /// Returns the bound QUIC UDP address if the QUIC listener started cleanly.
    pub fn quic_addr(&self) -> Option<SocketAddr> {
        *self.inner.quic_addr.read().unwrap()
    }

    /// Returns the lowercase hex SHA-256 pin of the QUIC TLS certificate.
    pub fn quic_cert_sha256(&self) -> Option<String> {
        self.inner.quic_cert_sha256.read().unwrap().clone()
    }

    /// Authenticates a transport client (QUIC or custom) and attaches it to its room.
    pub(crate) async fn attach_transport_client(
        &self,
        token: &str,
        out_tx: mpsc::UnboundedSender<Message>,
    ) -> Option<(u64, tokio::sync::watch::Receiver<mpsc::UnboundedSender<RoomCmd>>)> {
        let now = auth::now_unix();
        let native = token.starts_with("native-");
        let claims = if native {
            self.inner.native_passes.consume(token, now)
        } else {
            auth::verify(token, &self.inner.secret, now)
        }?;
        let conn = self.inner.next_conn.fetch_add(1, Ordering::Relaxed);
        let wardrobe = if !claims.guest && !claims.spectator {
            self.wardrobe(&claims.user_id).await
        } else {
            None
        };
        let home_lobby_id = claims.match_id.clone();
        let active = if !claims.spectator {
            self.inner
                .active_match
                .get(&home_lobby_id)
                .map(|entry| entry.value().clone())
        } else {
            None
        };
        let (target_match_id, team_lock, origin_lobby_id) = match active {
            Some((target, team)) => (target, Some(team), Some(home_lobby_id.clone())),
            None => (home_lobby_id.clone(), None, None),
        };
        let mut initial_room = self.room(&target_match_id);
        let (room_tx, room_rx) = tokio::sync::watch::channel(initial_room.clone());
        let connect = |claims: Claims,
                       out: mpsc::UnboundedSender<Message>,
                       home_lobby_id: String,
                       room_tx: tokio::sync::watch::Sender<mpsc::UnboundedSender<RoomCmd>>,
                       team_lock: Option<u8>,
                       origin_lobby_id: Option<String>| RoomCmd::Connect {
            conn,
            claims,
            native,
            wardrobe: wardrobe.clone(),
            out,
            home_lobby_id,
            room_tx,
            team_lock,
            origin_lobby_id,
        };
        if initial_room
            .send(connect(
                claims.clone(),
                out_tx.clone(),
                home_lobby_id.clone(),
                room_tx.clone(),
                team_lock,
                origin_lobby_id.clone(),
            ))
            .is_err()
        {
            initial_room = self.room(&target_match_id);
            let _ = room_tx.send(initial_room.clone());
            let _ = initial_room.send(connect(
                claims,
                out_tx,
                home_lobby_id,
                room_tx,
                team_lock,
                origin_lobby_id,
            ));
        }
        Some((conn, room_rx))
    }

    pub(crate) fn dispatch_transport_msg(
        &self,
        room_rx: &tokio::sync::watch::Receiver<mpsc::UnboundedSender<RoomCmd>>,
        conn: u64,
        msg: ClientMsg,
    ) -> bool {
        let current_room = room_rx.borrow().clone();
        current_room.send(RoomCmd::Client { conn, msg }).is_ok()
    }

    pub(crate) fn detach_transport_client(
        &self,
        room_rx: &tokio::sync::watch::Receiver<mpsc::UnboundedSender<RoomCmd>>,
        conn: u64,
    ) {
        let current_room = room_rx.borrow().clone();
        let _ = current_room.send(RoomCmd::Disconnect { conn });
    }

    pub fn set_wardrobe_client(&self, web: Arc<tawks_bot::web_client::WebClient>) { *self.inner.wardrobe_web.write().unwrap()=Some(web); }
    pub fn set_milestone_client(&self, web: Arc<tawks_bot::web_client::WebClient>) {
        *self.inner.milestone_web.write().unwrap() = Some(web);
    }
    pub fn set_ranked_client(&self, web: Arc<tawks_bot::web_client::WebClient>) {
        *self.inner.ranked_web.write().unwrap() = Some(web);
    }

    pub async fn ranked_profile(
        &self,
        user_id: &str,
        name: &str,
        queue: &str,
    ) -> crate::ranked::RankProfile {
        let queue = crate::ranked::normalize_queue(queue);
        let web = self.inner.ranked_web.read().unwrap().clone();
        if let Some(web) = web {
            let req = serde_json::json!({
                "queue": queue,
                "user_ids": [user_id],
            });
            if let Ok(Ok(mut list)) = tokio::time::timeout(
                Duration::from_secs(3),
                web.query::<_, Vec<ApiRankedProfile>>("ranked_profiles_for", &req),
            )
            .await
            {
                if let Some(api_p) = list.pop() {
                    return api_p.into_rank_profile();
                }
            }
        }
        self.inner.local_ranked.profile(user_id, name, queue)
    }

    pub async fn ranked_leaderboard(
        &self,
        user_id: &str,
        queue: &str,
        scope: &str,
        cohort_ids: Option<&[String]>,
    ) -> (Vec<crate::ranked::LeaderEntry>, Option<crate::ranked::LeaderEntry>) {
        let queue = crate::ranked::normalize_queue(queue);
        let scope = crate::ranked::normalize_scope(Some(scope));
        let web = self.inner.ranked_web.read().unwrap().clone();
        if let Some(web) = web {
            let mut req = serde_json::json!({
                "queue": queue,
                "limit": 50i64,
                "scope": scope,
            });
            if !user_id.is_empty() {
                req["viewer_id"] = serde_json::Value::String(user_id.to_string());
            }
            if scope == "lobby" {
                req["user_ids"] = serde_json::json!(cohort_ids.unwrap_or(&[]));
            }
            if let Ok(Ok(board)) = tokio::time::timeout(
                Duration::from_secs(3),
                web.query::<_, ApiRankedLeaderboard>("ranked_leaderboard", &req),
            )
            .await
            {
                let entries: Vec<crate::ranked::LeaderEntry> = board
                    .entries
                    .into_iter()
                    .map(ApiLeaderEntry::into_leader_entry)
                    .collect();
                let me = board
                    .me
                    .map(ApiLeaderEntry::into_leader_entry)
                    .or_else(|| entries.iter().find(|e| e.user_id == user_id).cloned());
                return (entries, me);
            }
        }
        match scope {
            "lobby" => {
                let ids = cohort_ids
                    .map(|ids| ids.to_vec())
                    .unwrap_or_else(|| {
                        if user_id.is_empty() {
                            Vec::new()
                        } else {
                            vec![user_id.to_string()]
                        }
                    });
                self.inner.local_ranked.leaderboard(queue, user_id, 50, Some(&ids))
            }
            "friends" => {
                let mut ids = self.inner.local_ranked.known_friends(user_id);
                if ids.is_empty() {
                    if let Some(cohort) = cohort_ids {
                        ids.extend(cohort.iter().cloned());
                    }
                }
                if !user_id.is_empty() && !ids.iter().any(|id| id == user_id) {
                    ids.push(user_id.to_string());
                }
                self.inner.local_ranked.leaderboard(queue, user_id, 50, Some(&ids))
            }
            _ => self.inner.local_ranked.leaderboard(queue, user_id, 50, None),
        }
    }

    pub fn record_recent_rivals(&self, participants: &[(String, u8)]) {
        for (uid, _) in participants {
            let mut entry = self.inner.recent_rivals.entry(uid.clone()).or_default();
            for (other, _) in participants {
                if other != uid && !entry.iter().any(|id| id == other) {
                    entry.push(other.clone());
                }
            }
            if entry.len() > 20 {
                let drop = entry.len() - 20;
                entry.drain(..drop);
            }
        }
    }

    pub fn recent_rivals_for(&self, user_id: &str) -> Vec<String> {
        self.inner
            .recent_rivals
            .get(user_id)
            .map(|r| r.value().clone())
            .unwrap_or_default()
    }

    pub async fn give_props(
        &self,
        match_id: &str,
        giver_user_id: &str,
        recipient_user_id: &str,
        kind: crate::ranked::PropsKind,
    ) -> Result<crate::ranked::PropsSummary, String> {
        let web = self.inner.ranked_web.read().unwrap().clone();
        if let Some(web) = web {
            let req = serde_json::json!({
                "match_id": match_id,
                "giver_user_id": giver_user_id,
                "recipient_user_id": recipient_user_id,
                "kind": kind.as_str(),
            });
            if let Ok(Ok(summary)) = tokio::time::timeout(
                Duration::from_secs(3),
                web.mutate::<_, ApiPropsSummary>("ranked_give_props", &req),
            )
            .await
            {
                return Ok(summary.into_props_summary());
            }
        }
        self.inner
            .local_ranked
            .give_props(match_id, giver_user_id, recipient_user_id, kind)
    }

    pub async fn props_summary(&self, user_id: &str) -> crate::ranked::PropsSummary {
        let web = self.inner.ranked_web.read().unwrap().clone();
        if let Some(web) = web {
            let req = serde_json::json!({
                "user_ids": [user_id],
            });
            if let Ok(Ok(mut list)) = tokio::time::timeout(
                Duration::from_secs(3),
                web.query::<_, Vec<ApiPropsSummary>>("ranked_props_summary", &req),
            )
            .await
            {
                if let Some(summary) = list.pop() {
                    return summary.into_props_summary();
                }
            }
        }
        self.inner
            .local_ranked
            .props_summaries(&[user_id.to_string()])
            .into_iter()
            .next()
            .unwrap_or_default()
    }

    pub async fn record_ranked_match(
        &self,
        match_id: &str,
        bout_number: u32,
        queue: &str,
        winner_team: u8,
        participants: &[(String, u8)],
    ) -> Vec<crate::ranked::RankDelta> {
        self.record_recent_rivals(participants);
        let queue = crate::ranked::normalize_queue(queue);
        let web = self.inner.ranked_web.read().unwrap().clone();
        if let Some(web) = web {
            let players: Vec<serde_json::Value> = participants
                .iter()
                .map(|(uid, team)| serde_json::json!({ "user_id": uid, "team": i16::from(*team) }))
                .collect();
            let req = serde_json::json!({
                "queue": queue,
                "match_id": match_id,
                "bout_number": bout_number as i32,
                "winner_team": i16::from(winner_team),
                "players": players,
            });
            if let Ok(Ok(deltas)) = tokio::time::timeout(
                Duration::from_secs(5),
                web.mutate::<_, Vec<ApiRankedDeltaView>>("ranked_match_record", &req),
            )
            .await
            {
                return deltas
                    .into_iter()
                    .map(ApiRankedDeltaView::into_rank_delta)
                    .collect();
            }
        }
        self.inner
            .local_ranked
            .record_match(match_id, bout_number, queue, winner_team, participants)
    }

    /// Overrides the quick matchmaking fill timeout (default 15s), e.g. for tests.
    pub fn set_queue_fill_timeout(&self, timeout: Duration) {
        *self.inner.queue_fill_timeout.write().unwrap() = timeout;
    }

    fn next_cross_lobby_id(&self, prefix: &str) -> String {
        let seq = self.inner.next_match_seq.fetch_add(1, Ordering::Relaxed);
        let nonce: u64 = rand::rng().random();
        format!("{prefix}-{seq:08x}{nonce:012x}")
    }

    fn clear_active_match(&self, target_match_id: &str) {
        self.inner
            .active_match
            .retain(|_, (target, _)| target != target_match_id);
    }

    fn report_milestones(&self, events: Vec<serde_json::Value>) {
        if events.is_empty() {
            return;
        }
        let Some(web) = self.inner.milestone_web.read().unwrap().clone() else { return };
        for event in events {
            let web = web.clone();
            tokio::spawn(async move {
                if let Err(error) = web.mutate::<_, ()>("milestone_event", &event).await {
                    warn!(%error, "a Tawkathon milestone event did not send");
                }
            });
        }
    }
    fn report_stakes(&self, reports: Vec<serde_json::Value>) {
        if reports.is_empty() {
            return;
        }
        let Some(web) = self.inner.milestone_web.read().unwrap().clone() else { return };
        tokio::spawn(async move {
            for report in reports {
                if let Err(error) = web.mutate::<_, ()>("prediction_game_report", &report).await {
                    warn!(%error, "a stake report did not send");
                }
            }
        });
    }
    fn report_awards(&self, awards: Vec<serde_json::Value>) {
        if awards.is_empty() {
            return;
        }
        let Some(web) = self.inner.milestone_web.read().unwrap().clone() else { return };
        for award in awards {
            let web = web.clone();
            tokio::spawn(async move {
                match web.mutate::<_, serde_json::Value>("game_award", &award).await {
                    Ok(outcome) => info!(game = %award["game"], reference = %award["reference_id"], %outcome, "game award reported"),
                    Err(error) => warn!(%error, game = %award["game"], reference = %award["reference_id"], "a game award did not send"),
                }
            });
        }
    }
    async fn wardrobe(&self, user: &str) -> Option<crate::roster::Wardrobe> {
        let web=self.inner.wardrobe_web.read().ok()?.clone()?;
        tokio::time::timeout(Duration::from_secs(3),web.query("party_wardrobe_for",&user)).await.ok()?.ok()
    }
    async fn purchase_snowdrift_item(
        &self,
        user: &str,
        product_id: &str,
        expected_price: i32,
    ) -> Result<crate::roster::Wardrobe, String> {
        let web = self
            .inner
            .wardrobe_web
            .read()
            .ok()
            .and_then(|web| web.clone())
            .ok_or_else(|| "Store is unavailable right now.".to_string())?;
        let payload = serde_json::json!({
            "user_id": user,
            "product_id": product_id,
            "expected_price": expected_price,
        });
        match tokio::time::timeout(
            Duration::from_secs(8),
            web.mutate::<_, crate::roster::Wardrobe>("party_store_purchase_for", &payload),
        )
        .await
        {
            Ok(Ok(wardrobe)) => Ok(wardrobe),
            Ok(Err(err)) => Err(err.to_string()),
            Err(_) => Err("Store purchase timed out. Please try again.".to_string()),
        }
    }

    /// The room for `match_id` will play only this bout: its lobby cannot
    /// choose another game, a Tawkathon or the city. Call before anyone joins.
    pub fn pin_game(&self, match_id: &str, key: &str) {
        self.inner.pinned.insert(match_id.to_string(), key.to_string());
    }

    pub fn public_url(&self) -> &str {
        &self.inner.public_url
    }

    pub fn issue_token(
        &self,
        match_id: &str,
        user_id: &str,
        name: &str,
        avatar_url: &str,
    ) -> String {
        self.issue_token_for(match_id, user_id, name, avatar_url, None, false, false)
    }

    pub fn issue_token_for(
        &self,
        match_id: &str,
        user_id: &str,
        name: &str,
        avatar_url: &str,
        game: Option<&str>,
        guest: bool,
        owner: bool,
    ) -> String {
        self.issue_pass(match_id, user_id, name, avatar_url, game, false, guest, owner)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn issue_pass(
        &self,
        match_id: &str,
        user_id: &str,
        name: &str,
        avatar_url: &str,
        game: Option<&str>,
        pinned: bool,
        guest: bool,
        owner: bool,
    ) -> String {
        let claims = Claims {
            match_id: match_id.to_string(),
            user_id: user_id.to_string(),
            name: name.to_string(),
            avatar_url: avatar_url.to_string(),
            exp: auth::now_unix() + auth::TOKEN_TTL_SECS,
            spectator: guest,
            guest,
            drives: Vec::new(),
            game: game.map(str::to_string),
            pinned,
            owner,
            library: false,
        };
        auth::sign(&claims, &self.inner.secret)
    }

    pub fn set_feedback(&self, sink: Arc<dyn FeedbackSink>) {
        *self.inner.feedback.write().unwrap() = Some(sink);
    }

    fn feedback_sink(&self) -> Option<Arc<dyn FeedbackSink>> {
        self.inner.feedback.read().unwrap().clone()
    }

    pub fn set_recorder(&self, recorder: Arc<dyn SessionRecorder>) {
        *self.inner.recorder.write().unwrap() = Some(recorder);
    }

    fn recorder(&self) -> Option<Arc<dyn SessionRecorder>> {
        self.inner.recorder.read().unwrap().clone()
    }

    /// Passes word from the recorder to the room it is filming, if still open.
    pub fn recorder_status(&self, match_id: &str, status: RecorderStatus) {
        if let Some(room) = self.inner.rooms.get(match_id) {
            let _ = room.send(RoomCmd::Recorder(status));
        }
    }

    /// A watch-only pass for the recorder's browser.
    fn recorder_pass(&self, match_id: &str) -> String {
        let claims = Claims {
            match_id: match_id.to_string(),
            user_id: format!("rec-{match_id}"),
            name: "Recorder".into(),
            avatar_url: String::new(),
            exp: auth::now_unix() + auth::TOKEN_TTL_SECS,
            spectator: true,
            guest: false,
            drives: Vec::new(),
            game: None,
            pinned: false,
            owner: false,
            library: false,
        };
        auth::sign(&claims, &self.inner.secret)
    }

    fn room(&self, match_id: &str) -> mpsc::UnboundedSender<RoomCmd> {
        let mut entry = self
            .inner
            .rooms
            .entry(match_id.to_string())
            .or_insert_with(|| self.spawn_room(match_id));
        if entry.is_closed() {
            *entry = self.spawn_room(match_id);
        }
        entry.clone()
    }

    fn spawn_room(&self, match_id: &str) -> mpsc::UnboundedSender<RoomCmd> {
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(run_room(self.clone(), match_id.to_string(), rx));
        tx
    }
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct NativePassRequest { token: String, user_id: String, match_id: String }

async fn native_pass_handler(State(server): State<PartyServer>, axum::Json(request): axum::Json<NativePassRequest>) -> axum::response::Response {
    let now = auth::now_unix();
    let token = server.inner.native_passes.exchange(&request.token, &request.user_id, &request.match_id, &server.inner.secret, now);
    match token {
        Some(token) => (
            [(axum::http::header::CACHE_CONTROL, "no-store")],
            axum::Json(serde_json::json!({
                "token": token,
                "user_id": request.user_id,
                "match_id": request.match_id,
                "expires_at": now + auth::NATIVE_PASS_TTL_SECS,
                "quic_cert_sha256": server.quic_cert_sha256(),
            })),
        ).into_response(),
        None => (axum::http::StatusCode::UNAUTHORIZED, "Rejoin the game before opening Tawkathon.").into_response(),
    }
}

async fn quic_info_handler(State(server): State<PartyServer>) -> impl IntoResponse {
    axum::Json(serde_json::json!({
        "quic_addr": server.quic_addr().map(|a| a.to_string()),
        "quic_port": server.quic_addr().map(|a| a.port()),
        "quic_cert_sha256": server.quic_cert_sha256(),
        "alpn": "tawks-party-v1",
    }))
}

async fn ws_handler(ws: WebSocketUpgrade, State(server): State<PartyServer>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(server, socket))
}

fn encode(msg: &ServerMsg) -> Message {
    Message::Text(serde_json::to_string(msg).unwrap_or_default())
}

async fn handle_socket(server: PartyServer, socket: WebSocket) {
    let (mut sink, mut stream) = socket.split();
    let hello = tokio::time::timeout(Duration::from_secs(10), stream.next()).await;
    let token = match hello {
        Ok(Some(Ok(Message::Text(text)))) => match serde_json::from_str::<ClientMsg>(&text) {
            Ok(ClientMsg::Hello { token, voice }) => (token, voice),
            _ => return,
        },
        _ => return,
    };
    let (token, voice) = token;
    let now = auth::now_unix();
    let native = token.starts_with("native-");
    // A game ticket is single use and belongs to the game; a voice
    // companion presents the lobby's ordinary party pass.
    if voice && native {
        return;
    }
    let claims = if native {
        server.inner.native_passes.consume(&token, now)
    } else {
        auth::verify(&token, &server.inner.secret, now)
    };
    let Some(claims) = claims else {
        let _ = sink
            .send(encode(&ServerMsg::Error {
                message: "Your party pass expired. Reconnecting.".into(),
                code: Some("auth"),
            }))
            .await;
        let _ = sink.close().await;
        return;
    };

    if voice {
        return handle_voice(server, claims, sink, stream).await;
    }

    let conn = server.inner.next_conn.fetch_add(1, Ordering::Relaxed);
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Message>();
    let writer = tokio::spawn(async move {
        while let Some(message) = out_rx.recv().await {
            // About 20s of snapshots behind: the player has stalled, so close rather than queue without limit.
            if out_rx.len() > 600 || sink.send(message).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });

    let wardrobe = if !claims.guest && !claims.spectator { server.wardrobe(&claims.user_id).await } else {None};
    let home_lobby_id = claims.match_id.clone();
    let active = if !claims.spectator {
        server
            .inner
            .active_match
            .get(&home_lobby_id)
            .map(|entry| entry.value().clone())
    } else {
        None
    };
    let (target_match_id, team_lock, origin_lobby_id) = match active {
        Some((target, team)) => (target, Some(team), Some(home_lobby_id.clone())),
        None => (home_lobby_id.clone(), None, None),
    };
    let mut initial_room = server.room(&target_match_id);
    let (room_tx, room_rx) = tokio::sync::watch::channel(initial_room.clone());
    let connect = |claims: Claims,
                   out: mpsc::UnboundedSender<Message>,
                   home_lobby_id: String,
                   room_tx: tokio::sync::watch::Sender<mpsc::UnboundedSender<RoomCmd>>,
                   team_lock: Option<u8>,
                   origin_lobby_id: Option<String>| RoomCmd::Connect {
        conn,
        claims,
        native,
        wardrobe: wardrobe.clone(),
        out,
        home_lobby_id,
        room_tx,
        team_lock,
        origin_lobby_id,
    };
    if initial_room
        .send(connect(
            claims.clone(),
            out_tx.clone(),
            home_lobby_id.clone(),
            room_tx.clone(),
            team_lock,
            origin_lobby_id.clone(),
        ))
        .is_err()
    {
        // The room shut down between lookup and send; start a fresh one.
        initial_room = server.room(&target_match_id);
        let _ = room_tx.send(initial_room.clone());
        let _ = initial_room.send(connect(
            claims,
            out_tx.clone(),
            home_lobby_id,
            room_tx,
            team_lock,
            origin_lobby_id,
        ));
    }
    drop(out_tx);

    // Clients ping every 2s; a background tab can stretch that to a minute, so 90s of silence is a half-open socket.
    while let Ok(Some(Ok(message))) = tokio::time::timeout(Duration::from_secs(90), stream.next()).await {
        match message {
            Message::Text(text) => {
                if let Ok(msg) = serde_json::from_str::<ClientMsg>(&text) {
                    let current_room = room_rx.borrow().clone();
                    if current_room.send(RoomCmd::Client { conn, msg }).is_err() {
                        break;
                    }
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }
    let current_room = room_rx.borrow().clone();
    let _ = current_room.send(RoomCmd::Disconnect { conn });
    // The room drops its sender for this connection, which ends the writer.
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        writer.abort();
    });
}

/// The longest message a voice companion may send.
const VOICE_MESSAGE_BYTES: usize = 256;
/// A companion's messages beyond this many in a second are dropped.
const VOICE_MESSAGES_PER_SECOND: u32 = 10;
/// A listener's mix is worked out this often, about eight times a second.
const VOICE_EVERY_TICKS: u64 = 8;
/// An unchanged mix is still sent this often, so the app knows it is fresh.
const VOICE_KEEPALIVE_TICKS: u64 = 30;

/// A voice companion: the Tawks app of someone in this lobby. Its identity
/// is the verified pass's user and nothing it sends can change that. It is
/// never connected to the room as a player or spectator, so it cannot take a
/// seat or send input: the only commands it can produce are the three
/// voice ones below.
async fn handle_voice(
    server: PartyServer,
    claims: Claims,
    mut sink: futures::stream::SplitSink<WebSocket, Message>,
    mut stream: futures::stream::SplitStream<WebSocket>,
) {
    let conn = server.inner.next_conn.fetch_add(1, Ordering::Relaxed);
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Message>();
    let writer = tokio::spawn(async move {
        while let Some(message) = out_rx.recv().await {
            if out_rx.len() > 64 || sink.send(message).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });
    let room = server.room(&claims.match_id);
    if room
        .send(RoomCmd::VoiceConnect { conn, user_id: claims.user_id.clone(), out: out_tx })
        .is_err()
    {
        writer.abort();
        return;
    }
    let started = tokio::time::Instant::now();
    let mut limiter = VoiceLimiter::default();
    loop {
        // The writer ends when a newer companion for the same user replaces this one.
        if writer.is_finished() {
            break;
        }
        let message = match tokio::time::timeout(Duration::from_secs(5), stream.next()).await {
            Err(_) => continue,
            Ok(Some(Ok(message))) => message,
            Ok(_) => break,
        };
        let Message::Text(text) = message else {
            if matches!(message, Message::Close(_)) {
                break;
            }
            continue;
        };
        if !limiter.allow(started.elapsed().as_secs_f64(), text.len()) {
            continue;
        }
        match serde_json::from_str::<crate::protocol::VoiceMsg>(&text) {
            Ok(crate::protocol::VoiceMsg::VoiceState { speaking }) => {
                if room.send(RoomCmd::VoiceState { conn, speaking }).is_err() {
                    break;
                }
            }
            Err(_) => {}
        }
    }
    let _ = room.send(RoomCmd::VoiceDisconnect { conn });
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(5)).await;
        writer.abort();
    });
}

/// Drops a companion's messages past ten in any one second, and long ones.
#[derive(Default)]
pub(crate) struct VoiceLimiter {
    window: f64,
    count: u32,
}

impl VoiceLimiter {
    /// Whether a message of this size arriving at `now` seconds is read.
    pub(crate) fn allow(&mut self, now: f64, bytes: usize) -> bool {
        if now - self.window >= 1. {
            self.window = now;
            self.count = 0;
        }
        self.count += 1;
        self.count <= VOICE_MESSAGES_PER_SECOND && bytes <= VOICE_MESSAGE_BYTES
    }
}

struct VoiceConn {
    conn: u64,
    out: mpsc::UnboundedSender<Message>,
    mixer: crate::city_heist::voice::VoiceMixer,
    sent: Option<Message>,
    sent_tick: u64,
}

fn voice_linked(voices: &HashMap<String, VoiceConn>) -> Vec<String> {
    voices.keys().cloned().collect()
}

/// Sends each companion its listener's mix: gains and pans for people
/// seated in this room, or an inactive mix that restores normal voice.
fn send_voice(room: &Room, voices: &mut HashMap<String, VoiceConn>) {
    for (user, voice) in voices.iter_mut() {
        let message = match room.voice_mix_for(user) {
            Some(mix) => {
                let targets: Vec<_> = mix.iter().map(|(_, gain)| *gain).collect();
                let sent = voice.mixer.update(&targets);
                encode(&ServerMsg::VoiceMix {
                    active: true,
                    gains: mix
                        .iter()
                        .zip(sent)
                        .map(|((user_id, _), gain)| crate::protocol::VoiceGainMsg {
                            user_id: user_id.clone(),
                            gain: gain.gain,
                            pan: gain.pan,
                        })
                        .collect(),
                })
            }
            None => {
                voice.mixer.clear();
                encode(&ServerMsg::VoiceMix { active: false, gains: Vec::new() })
            }
        };
        let fresh = voice.sent.as_ref() != Some(&message);
        if fresh || room.tick.saturating_sub(voice.sent_tick) >= VOICE_KEEPALIVE_TICKS {
            let _ = voice.out.send(message.clone());
            voice.sent = Some(message);
            voice.sent_tick = room.tick;
        }
    }
}

struct Conn {
    conn: u64,
    user_id: String,
    name: String,
    avatar_url: String,
    out: mpsc::UnboundedSender<Message>,
    seated: bool,
    spectator: bool,
    guest: bool,
    native: bool,
    owner: bool,
    wardrobe: Option<crate::roster::Wardrobe>,
    home_lobby_id: String,
    room_tx: tokio::sync::watch::Sender<mpsc::UnboundedSender<RoomCmd>>,
    delta: bool,
    /// The wire-rounded game this connection holds, and snapshots since it
    /// was last sent whole.
    base: Option<Arc<serde_json::Value>>,
    since_keyframe: u32,
}

/// A whole snapshot at least this often, as a safety net (5 s at 30 Hz).
const KEYFRAME_EVERY: u32 = 150;

fn send_to(conn: &Conn, msg: &ServerMsg) {
    let _ = conn.out.send(encode(msg));
}

fn broadcast_room(room: &Room, conns: &HashMap<u64, Conn>) {
    // Each seat sees its own traps and nobody else's, so the view is built
    // per seat; spectators and the unseated share one with none of them.
    let mut by_seat: HashMap<Option<u8>, Message> = HashMap::new();
    for conn in conns.values() {
        let seat = if conn.seated { room.seat_of(&conn.user_id) } else { None };
        let message = by_seat.entry(seat).or_insert_with(|| {
            encode(&ServerMsg::Room {
                room: room.view_for(seat),
                spectating: !conn.seated,
            })
        });
        let _ = conn.out.send(message.clone());
    }
}

/// Sends everyone the bout. A bout that hides something gets each seat its
/// own view, looked up by the user's seat even on a spectator socket so a
/// player cannot watch their own game from the stands.
fn send_snaps(room: &Room, conns: &mut HashMap<u64, Conn>, events: Vec<serde_json::Value>) {
    let deltas = room.fast_snapshots();
    let mut base_snap: Option<Option<serde_json::Value>> = None;
    let mut shared: Option<Option<Message>> = None;
    let mut private: HashMap<Option<u8>, Message> = HashMap::new();
    let mut wire: HashMap<Option<u8>, Arc<serde_json::Value>> = HashMap::new();
    for conn in conns.values_mut() {
        let seat = room.seat_of(&conn.user_id);
        if deltas && conn.delta {
            // The patch is made from this seat's fogged view, so it can
            // carry nothing the whole snapshot would not.
            let Some(game) = wire.get(&seat).cloned().or_else(|| {
                let base = base_snap.get_or_insert_with(|| room.snapshot()).as_ref()?;
                let mut game = room.snapshot_for_with_base(seat, base);
                crate::snapdelta::quantise(&mut game);
                let game = Arc::new(game);
                wire.insert(seat, game.clone());
                Some(game)
            }) else {
                conn.base = None;
                continue;
            };
            let events = room.events_for(seat, &events);
            let patch = match conn.base.as_deref().filter(|base| {
                conn.since_keyframe < KEYFRAME_EVERY && base["game"] == game["game"]
            }) {
                Some(base) => match crate::snapdelta::diff(base, &game) {
                    crate::snapdelta::Diff::Same => Some(serde_json::json!({})),
                    crate::snapdelta::Diff::Patch(patch) => Some(patch),
                    crate::snapdelta::Diff::Replace => None,
                },
                None => None,
            };
            let message = match patch {
                Some(patch) => {
                    conn.since_keyframe += 1;
                    encode(&ServerMsg::Delta { tick: room.tick, patch, events })
                }
                None => {
                    conn.since_keyframe = 0;
                    encode(&ServerMsg::Snap { tick: room.tick, game: (*game).clone(), events })
                }
            };
            conn.base = Some(game);
            let _ = conn.out.send(message);
            continue;
        }
        conn.base = None;
        let message = if let Some(cached) = private.get(&seat) {
            cached.clone()
        } else {
            let base_opt = base_snap.get_or_insert_with(|| room.snapshot()).as_ref();
            match base_opt.and_then(|base| room.private_snapshot_with_base(seat, base)) {
                Some(game) => {
                    let msg = encode(&ServerMsg::Snap {
                        tick: room.tick,
                        game,
                        events: room.events_for(seat, &events),
                    });
                    private.insert(seat, msg.clone());
                    msg
                }
                None => match shared.get_or_insert_with(|| {
                    base_opt.map(|game| {
                        encode(&ServerMsg::Snap {
                            tick: room.tick,
                            game: game.clone(),
                            events: events.clone(),
                        })
                    })
                }) {
                    Some(message) => message.clone(),
                    None => continue,
                },
            }
        };
        let _ = conn.out.send(message);
    }
}

async fn run_room(server: PartyServer, match_id: String, mut rx: mpsc::UnboundedReceiver<RoomCmd>) {
    info!(%match_id, "party room opened");
    let mut room = Room::new(match_id.clone(), rand::rng().random());
    room.dev_tools = dev_tools();
    if let Some(key) = server.inner.pinned.get(&match_id) {
        if let Err(error) = room.host_game(key.value()) {
            warn!(%match_id, %error, "could not pin the room's game");
        }
    }
    let mut conns: HashMap<u64, Conn> = HashMap::new();
    let mut voices: HashMap<String, VoiceConn> = HashMap::new();
    let mut interval = tokio::time::interval(Duration::from_secs_f32(TICK_DT));
    interval.set_missed_tick_behavior(MissedTickBehavior::Skip);
    let mut idle_ticks = 0u64;
    let mut events = Vec::new();
    let mut pending_feedback=std::collections::HashSet::new();
    let mut milestones = crate::milestones::MilestoneTracker::default();
    let mut stakes = crate::stakes::StakeTracker::default();
    // Tawks counts a pet's hello once a day; once per room is enough to ask.
    let mut cross_lobby_started = false;
    let mut cross_lobby_had_humans = false;
    let mut last_ranked_bout: u32 = 0;

    loop {
        tokio::select! {
            cmd = rx.recv() => {
                let Some(cmd) = cmd else { break };
                match cmd {
                    RoomCmd::FeedbackStored{conn,feedback,result}=>{
                        pending_feedback.remove(&(feedback.party_id.clone(),feedback.user_id.clone(),feedback.bout.number,!feedback.note.is_empty()));
                        let (saved,rewarded,message)=match result{
                            Ok(receipt)=>{room.commit_feedback(&feedback);(true,receipt.rewarded,None)},
                            Err(error)=>{
                                warn!(%error,party=%feedback.party_id,"saving bout feedback failed");
                                let message=if error==crate::feedback::UNCONFIRMED{"We couldn't confirm your feedback was saved. Try again; it is only paid once."}else{"Your feedback wasn't saved. Please try again."};
                                (false,false,Some(message.to_string()))
                            }
                        };
                        if let Some(entry)=conns.get(&conn){send_to(entry,&ServerMsg::FeedbackResult{number:feedback.bout.number,with_note:!feedback.note.is_empty(),saved,rewarded,message});}
                    }
                    RoomCmd::CostumeLoaded { user_id, wardrobe } => {
                        for entry in conns.values_mut().filter(|c| c.user_id == user_id) {
                            entry.wardrobe = Some(wardrobe.clone());
                        }
                        room.set_unlocked_champions(&user_id, Some(crate::pet_arena::unlocked_from_wardrobe(&wardrobe.owned)));
                        room.set_unlocked_skins(&user_id, Some(crate::pet_arena::unlocked_skins_from_wardrobe(&wardrobe.owned)));
                        room.set_tickets(&user_id, Some(wardrobe.tickets));
                        room.apply_costume(&user_id, wardrobe.costume);
                    }
                    RoomCmd::StorePurchaseDone { conn, user_id, product_id, result } => {
                        match result {
                            Ok(wardrobe) => {
                                let tickets = wardrobe.tickets;
                                for entry in conns.values_mut().filter(|c| c.user_id == user_id) {
                                    entry.wardrobe = Some(wardrobe.clone());
                                }
                                room.set_unlocked_champions(
                                    &user_id,
                                    Some(crate::pet_arena::unlocked_from_wardrobe(&wardrobe.owned)),
                                );
                                room.set_unlocked_skins(
                                    &user_id,
                                    Some(crate::pet_arena::unlocked_skins_from_wardrobe(&wardrobe.owned)),
                                );
                                room.set_tickets(&user_id, Some(tickets));
                                if let Some(skin) = crate::pet_arena::all_skins()
                                    .iter()
                                    .find(|s| s.product_id == product_id)
                                {
                                    room.equip_purchased_skin(&user_id, skin.champion_index, skin.slot);
                                }
                                if let Some(entry) = conns.get(&conn) {
                                    send_to(
                                        entry,
                                        &ServerMsg::StorePurchaseResult {
                                            ok: true,
                                            product_id,
                                            tickets: Some(tickets),
                                            error: None,
                                        },
                                    );
                                }
                            }
                            Err(err) => {
                                warn!(%user_id, %product_id, %err, "in-room snowdrift store purchase failed");
                                if let Some(entry) = conns.get(&conn) {
                                    send_to(
                                        entry,
                                        &ServerMsg::StorePurchaseResult {
                                            ok: false,
                                            product_id,
                                            tickets: None,
                                            error: Some(err),
                                        },
                                    );
                                }
                            }
                        }
                    }
                    RoomCmd::RankProfileLoaded { conn, user_id, queue, profile } => {
                        if queue == "snowdrift" {
                            room.set_member_rank(&user_id, Some(profile.label.clone()));
                        }
                        if let Some(entry) = conns.get(&conn) {
                            send_to(entry, &ServerMsg::RankedProfile { queue, profile });
                        }
                    }
                    RoomCmd::RankedQueryResult { conn, user_id, queue, scope, profile, entries, me } => {
                        if queue == "snowdrift" {
                            room.set_member_rank(&user_id, Some(profile.label.clone()));
                        }
                        if let Some(entry) = conns.get(&conn) {
                            send_to(entry, &ServerMsg::RankedProfile {
                                queue: queue.clone(),
                                profile,
                            });
                            send_to(entry, &ServerMsg::RankedLeaderboard {
                                queue,
                                scope,
                                entries,
                                me,
                            });
                        }
                    }
                    RoomCmd::PropsLoaded { user_id, total_props } => {
                        room.set_member_lifetime_props(&user_id, total_props);
                    }
                    RoomCmd::PropsPersisted { summary } => {
                        room.set_member_lifetime_props(&summary.user_id, summary.total_props);
                    }
                    RoomCmd::QueueJoinWithMmr { conn, format, ranked, avg_mmr } => {
                        if room.is_cross_lobby() || room.phase != Phase::Lobby {
                            if let Some(entry) = conns.get(&conn) {
                                send_to(entry, &ServerMsg::Error {
                                    message: crate::room::RoomError::WrongPhase.to_string(),
                                    code: None,
                                });
                            }
                        } else {
                            let count = room.members.iter().filter(|m| !m.is_bot && m.connected).count();
                            let res = {
                                let mut mm = server.inner.matchmaker.lock().unwrap();
                                mm.enqueue_with_mmr(match_id.clone(), format, ranked, count, avg_mmr)
                                    .map(|()| mm.status_for(&match_id))
                            };
                            match res {
                                Err(message) => {
                                    if let Some(entry) = conns.get(&conn) {
                                        send_to(entry, &ServerMsg::Error { message, code: None });
                                    }
                                }
                                Ok(snap) => {
                                    if server.inner.challenge_registry.lock().unwrap().cancel(&match_id) {
                                        let c_msg = ServerMsg::ChallengeState {
                                            active: false,
                                            code: None,
                                            format: None,
                                        };
                                        for c in conns.values() {
                                            send_to(c, &c_msg);
                                        }
                                    }
                                    let msg = queue_state_msg(snap);
                                    for c in conns.values() {
                                        send_to(c, &msg);
                                    }
                                }
                            }
                        }
                    }
                    RoomCmd::RankedMatchRecorded { match_id: mid, queue, deltas } => {
                        for delta in &deltas {
                            room.set_member_rank(&delta.user_id, Some(delta.label_after.clone()));
                        }
                        let msg = ServerMsg::RankedMatchDelta {
                            match_id: mid,
                            queue,
                            deltas,
                        };
                        for c in conns.values() {
                            send_to(c, &msg);
                        }
                    }
                    RoomCmd::VoiceConnect { conn, user_id, out } => {
                        let _ = out.send(encode(&ServerMsg::VoiceMix { active: false, gains: Vec::new() }));
                        // One companion for each user: a new one replaces the old,
                        // whose socket closes when its sender is dropped here.
                        voices.insert(user_id, VoiceConn { conn, out, mixer: Default::default(), sent: None, sent_tick: room.tick });
                        room.set_voice_linked(voice_linked(&voices));
                    }
                    RoomCmd::VoiceState { conn, speaking } => {
                        if let Some(user) = voices.iter().find(|(_, v)| v.conn == conn).map(|(user, _)| user.clone()) {
                            room.voice_speaking(&user, speaking);
                        }
                    }
                    RoomCmd::VoiceDisconnect { conn } => {
                        voices.retain(|_, v| v.conn != conn);
                        room.set_voice_linked(voice_linked(&voices));
                    }
                    RoomCmd::QueueUpdate(snap) => {
                        let msg = queue_state_msg(snap);
                        for entry in conns.values() {
                            send_to(entry, &msg);
                        }
                    }
                    RoomCmd::DetachLobby { lobby_id, conn, reply } => {
                        let mut detached = Vec::new();
                        if let Some(target_conn) = conn {
                            if let Some(entry) = conns.remove(&target_conn) {
                                detached.push(detach_one(&mut room, &conns, entry));
                            }
                        } else {
                            let target_ids: Vec<u64> = conns
                                .iter()
                                .filter(|(_, c)| {
                                    !c.spectator
                                        && lobby_id.as_ref().is_none_or(|lid| &c.home_lobby_id == lid)
                                })
                                .map(|(id, _)| *id)
                                .collect();
                            for id in target_ids {
                                if let Some(entry) = conns.remove(&id) {
                                    detached.push(detach_one(&mut room, &conns, entry));
                                }
                            }
                        }
                        if room.recording().is_some() && !conns.values().any(|c| !c.spectator) {
                            stop_recording(&server, &match_id, &mut room);
                        }
                        if room.is_cross_lobby() && cross_lobby_had_humans && conns.values().all(|c| c.spectator) {
                            server.clear_active_match(&match_id);
                        }
                        let _ = reply.send(detached);
                    }
                    RoomCmd::AttachLobby { conns: incoming, team_lock, origin_lobby_id, start_format } => {
                        let self_tx = server.room(&match_id);
                        let mut attached_entries = Vec::new();
                        for detached in incoming {
                            if detached.room_tx.is_closed() || detached.out.is_closed() {
                                continue;
                            }
                            let _ = detached.room_tx.send(self_tx.clone());
                            let seated = !detached.spectator
                                && room.connect(&detached.user_id, &detached.name, &detached.avatar_url).is_ok();
                            milestones.note_player(&detached.user_id, detached.guest);
                            if seated && detached.native {
                                room.enable_native_mode();
                            }
                            if seated {
                                room.set_member_team_lock(
                                    &detached.user_id,
                                    team_lock,
                                    origin_lobby_id.clone(),
                                );
                                if let Some(ref wardrobe) = detached.wardrobe {
                                    room.set_unlocked_champions(
                                        &detached.user_id,
                                        Some(crate::pet_arena::unlocked_from_wardrobe(&wardrobe.owned)),
                                    );
                                    room.set_unlocked_skins(
                                        &detached.user_id,
                                        Some(crate::pet_arena::unlocked_skins_from_wardrobe(&wardrobe.owned)),
                                    );
                                    room.set_tickets(&detached.user_id, Some(wardrobe.tickets));
                                    room.apply_costume(&detached.user_id, wardrobe.costume.clone());
                                } else {
                                    if let Some(unlocked) = detached.unlocked.clone() {
                                        room.set_unlocked_champions(&detached.user_id, Some(unlocked));
                                    }
                                    if let Some(unlocked_skins) = detached.unlocked_skins.clone() {
                                        room.set_unlocked_skins(&detached.user_id, Some(unlocked_skins));
                                    }
                                    if let Some(tickets) = detached.tickets {
                                        room.set_tickets(&detached.user_id, Some(tickets));
                                    }
                                    if let Some(costume) = detached.costume.clone() {
                                        room.apply_costume(&detached.user_id, costume);
                                    }
                                }
                            }
                            if seated && detached.owner && !room.is_cross_lobby() && start_format.is_none() {
                                room.set_owner(&detached.user_id);
                            }
                            let entry = Conn {
                                conn: detached.conn,
                                user_id: detached.user_id,
                                name: detached.name,
                                avatar_url: detached.avatar_url,
                                out: detached.out,
                                seated,
                                spectator: detached.spectator,
                                guest: detached.guest,
                                native: detached.native,
                                owner: detached.owner,
                                wardrobe: detached.wardrobe,
                                home_lobby_id: detached.home_lobby_id,
                                room_tx: detached.room_tx,
                                delta: detached.delta,
                                base: None,
                                since_keyframe: 0,
                            };
                            attached_entries.push(entry);
                        }
                        if let Some((format, ranked)) = start_format {
                            if !room.is_cross_lobby() {
                                room.set_cross_lobby(true, ranked);
                                if let Err(err) = room.start_cross_lobby_crownfall(&format) {
                                    warn!(%match_id, %err, "failed to start cross-lobby crownfall");
                                }
                                cross_lobby_started = true;
                            }
                        }
                        if room.is_cross_lobby() && room.phase == Phase::Playing {
                            cross_lobby_started = true;
                            for entry in &attached_entries {
                                if entry.seated {
                                    let _ = room.crownfall_join(&entry.user_id, &[], None);
                                }
                            }
                        }
                        for entry in attached_entries {
                            if !entry.spectator {
                                cross_lobby_had_humans = true;
                                if !entry.guest {
                                    spawn_wardrobe_refresh(&server, &match_id, &entry.user_id);
                                }
                                spawn_rank_profile_load(&server, &match_id, entry.conn, &entry.user_id, &entry.name);
                                spawn_props_summary_load(&server, &match_id, &entry.user_id);
                            }
                            send_welcome_room_snap(&room, &match_id, &entry);
                            conns.insert(entry.conn, entry);
                        }
                        sync_lobby_queue_count(&server, &match_id, &room);
                    }
                    RoomCmd::Connect { conn, claims, native, wardrobe, out, home_lobby_id, room_tx, team_lock, origin_lobby_id } => {
                        if native && (!room.native_compatible() || room.pinned_to().is_some_and(|key| !crate::room::NATIVE_BOUTS.contains(&key))) {
                            let _ = out.send(encode(&ServerMsg::Error {message:"This match is using a browser-only game or board. Rejoin from native Tawkathon after it finishes.".into(),code:Some("unsupported")}));
                            continue;
                        }
                        if !claims.spectator && !room.is_cross_lobby() {
                            match claims.game.as_deref() {
                                // A card table's lobby entry is for that game alone, like a classic's.
                                Some(game) if claims.pinned || crate::table::spec(game).is_some() => room.pin_game(game),
                                Some(game) => { room.unpin(); room.prefer_game(game); }
                                None if !native => room.unpin(),
                                None => {}
                            }
                        }
                        let seated = !claims.spectator && room.connect(&claims.user_id, &claims.name, &claims.avatar_url).is_ok();
                        milestones.note_player(&claims.user_id, claims.guest);
                        if seated && native { room.enable_native_mode(); }
                        if seated {
                            if team_lock.is_some() || origin_lobby_id.is_some() {
                                room.set_member_team_lock(&claims.user_id, team_lock, origin_lobby_id);
                            }
                            if let Some(ref wardrobe) = wardrobe {
                                room.set_unlocked_champions(&claims.user_id, Some(crate::pet_arena::unlocked_from_wardrobe(&wardrobe.owned)));
                                room.set_unlocked_skins(&claims.user_id, Some(crate::pet_arena::unlocked_skins_from_wardrobe(&wardrobe.owned)));
                                room.set_tickets(&claims.user_id, Some(wardrobe.tickets));
                                room.apply_costume(&claims.user_id, wardrobe.costume.clone());
                            }
                            if room.is_cross_lobby() && room.phase == Phase::Playing {
                                let _ = room.crownfall_join(&claims.user_id, &[], None);
                            }
                        }
                        if seated && claims.owner && !room.is_cross_lobby() {
                            room.set_owner(&claims.user_id);
                        }
                        let entry = Conn {
                            conn,
                            user_id: claims.user_id,
                            name: claims.name,
                            avatar_url: claims.avatar_url,
                            out,
                            seated,
                            spectator: claims.spectator,
                            guest: claims.guest,
                            native,
                            owner: claims.owner,
                            wardrobe,
                            home_lobby_id,
                            room_tx,
                            delta: false,
                            base: None,
                            since_keyframe: 0,
                        };
                        if room.is_cross_lobby() && !entry.spectator {
                            cross_lobby_had_humans = true;
                        }
                        send_welcome_room_snap(&room, &match_id, &entry);
                        if !room.is_cross_lobby() {
                            let active_challenge = server
                                .inner
                                .challenge_registry
                                .lock()
                                .unwrap()
                                .active_for(&match_id)
                                .map(|(c, f)| (c.to_string(), f.to_string()));
                            if let Some((code, format)) = active_challenge {
                                send_to(&entry, &ServerMsg::ChallengeState {
                                    active: true,
                                    code: Some(code),
                                    format: Some(format),
                                });
                            }
                            let queue_snap = server.inner.matchmaker.lock().unwrap().status_for(&match_id);
                            if queue_snap.is_some() {
                                send_to(&entry, &queue_state_msg(queue_snap));
                            }
                        }
                        if !entry.spectator {
                            spawn_rank_profile_load(&server, &match_id, entry.conn, &entry.user_id, &entry.name);
                            spawn_props_summary_load(&server, &match_id, &entry.user_id);
                        }
                        conns.insert(conn, entry);
                        sync_lobby_queue_count(&server, &match_id, &room);
                    }
                    RoomCmd::Disconnect { conn } => {
                        if let Some(gone) = conns.remove(&conn) {
                            if !gone.spectator && !conns.values().any(|c| c.user_id == gone.user_id) {
                                room.disconnect(&gone.user_id);
                            }
                        }
                        if room.recording().is_some() && !conns.values().any(|c| !c.spectator) {
                            stop_recording(&server, &match_id, &mut room);
                        }
                        if room.is_cross_lobby() && cross_lobby_had_humans && conns.values().all(|c| c.spectator) {
                            server.clear_active_match(&match_id);
                        }
                        sync_lobby_queue_count(&server, &match_id, &room);
                    }
                    RoomCmd::Client { conn, msg } => {
                        match msg {
                            ClientMsg::SnapshotMode { delta } => {
                                if let Some(entry) = conns.get_mut(&conn) {
                                    entry.delta = delta;
                                    entry.base = None;
                                }
                                continue;
                            }
                            ClientMsg::Resync => {
                                if let Some(entry) = conns.get_mut(&conn) {
                                    entry.base = None;
                                }
                                continue;
                            }
                            _ => {}
                        }
                        let Some(entry) = conns.get(&conn) else { continue };
                        let user_id = entry.user_id.clone();
                        if entry.spectator && !matches!(msg, ClientMsg::Ping { .. } | ClientMsg::RankedQuery { .. }) {
                            continue;
                        }
                        if room.board_paused()&&!msg.allowed_while_candy_paused(){continue;}
                        let result = match msg {
                            ClientMsg::Face { yaw } => room.face(&user_id, yaw),
                            ClientMsg::PositionInput { x, z } => room.position_input(&user_id, x, z),
                            ClientMsg::ActivateItem => room.activate_item(&user_id),
                            ClientMsg::CancelItem => room.cancel_item(&user_id),
                            ClientMsg::DriveInput {throttle,steer,horn} => room.drive_input(&user_id,throttle,steer,horn),
                            ClientMsg::RaidInput {x,z,yaw} => room.raid_input(&user_id,x,z,yaw),
                            ClientMsg::RaidSlash => room.raid_slash(&user_id),
                            ClientMsg::CrawlerInput{x,z} => room.crawler_input(&user_id,x,z),
                            ClientMsg::RaidFire{on,yaw} => room.raid_fire(&user_id,on,yaw),
                            ClientMsg::BuyCandy => room.buy_candy(&user_id),
                            ClientMsg::JoinCandyVisit => room.join_candy_visit(&user_id),
                            ClientMsg::CandyVisitInput{x,z} => room.candy_visit_input(&user_id,x,z),
                            ClientMsg::WalkVacuum {yaw,pitch,on,blow} => room.aim_walk_vacuum_with(&user_id,yaw,pitch,on,blow),
                            ClientMsg::RefreshCostume => {
                                if (room.phase == crate::room::Phase::Lobby
                                    || matches!(room.phase, crate::room::Phase::Countdown { .. })
                                    || room.in_crownfall_draft())
                                    && !entry.guest
                                {
                                    spawn_wardrobe_refresh(&server, &match_id, &user_id);
                                }
                                Ok(())
                            },
                            ClientMsg::BuySnowdriftItem { product_id, expected_price } => {
                                if entry.guest {
                                    send_to(
                                        entry,
                                        &ServerMsg::StorePurchaseResult {
                                            ok: false,
                                            product_id,
                                            tickets: None,
                                            error: Some("Sign in to buy champions and skins.".into()),
                                        },
                                    );
                                    Ok(())
                                } else if !room.in_crownfall_draft() {
                                    send_to(
                                        entry,
                                        &ServerMsg::StorePurchaseResult {
                                            ok: false,
                                            product_id,
                                            tickets: None,
                                            error: Some("Purchases are only available during champ select.".into()),
                                        },
                                    );
                                    Ok(())
                                } else if let Some(price) = snowdrift_store_price(&product_id) {
                                    if expected_price.is_some_and(|p| p != price) {
                                        send_to(
                                            entry,
                                            &ServerMsg::StorePurchaseResult {
                                                ok: false,
                                                product_id,
                                                tickets: None,
                                                error: Some("Price changed. Refresh and try again.".into()),
                                            },
                                        );
                                    } else {
                                        let srv = server.clone();
                                        let sender = server.room(&match_id);
                                        let uid = user_id.clone();
                                        let pid = product_id.clone();
                                        tokio::spawn(async move {
                                            let result = srv.purchase_snowdrift_item(&uid, &pid, price).await;
                                            let _ = sender.send(RoomCmd::StorePurchaseDone {
                                                conn,
                                                user_id: uid,
                                                product_id: pid,
                                                result,
                                            });
                                        });
                                    }
                                    Ok(())
                                } else {
                                    send_to(
                                        entry,
                                        &ServerMsg::StorePurchaseResult {
                                            ok: false,
                                            product_id,
                                            tickets: None,
                                            error: Some("That item cannot be bought from champ select.".into()),
                                        },
                                    );
                                    Ok(())
                                }
                            }
                            ClientMsg::Input { x, z, yaw, pitch, jump, crouch, arena_target, reach } => {
                                room.set_input(&user_id, crate::bout::Stick { x, z }, yaw, pitch, jump, crouch);
                                room.set_arena_target(&user_id, arena_target);
                                room.set_aim_reach(&user_id, reach);
                                Ok(())
                            }
                            ClientMsg::Fire { yaw, pitch } => {
                                room.queue_fire(&user_id, yaw, pitch);
                                Ok(())
                            }
                            ClientMsg::ArenaOrder { seq, order } => {
                                room.arena_action(&user_id, crate::bout::ArenaAction::Order { seq, order });
                                Ok(())
                            }
                            ClientMsg::ArenaCast { seq, cast } => {
                                room.arena_action(&user_id, crate::bout::ArenaAction::Cast { seq, cast });
                                Ok(())
                            }
                            ClientMsg::ArenaCommand { command } => {
                                room.arena_action(&user_id, crate::bout::ArenaAction::Command(command));
                                Ok(())
                            }
                            ClientMsg::Press { hand } => {
                                room.queue_press(&user_id, hand);
                                Ok(())
                            }
                            ClientMsg::ChooseGame { key } => {
                                let res = room.choose_game(&user_id, &key);
                                if res.is_ok() && crate::pet_arena::is_crownfall(&key) {
                                    refresh_room_wardrobes(&server, &match_id, &conns);
                                }
                                res
                            }
                            ClientMsg::Vote { key } => room.vote(&user_id, &key),
                            ClientMsg::Feedback { rating, note } => {
                                if entry.guest {Ok(())}else{
                                    room.prepare_feedback(&user_id,rating,&note).map(|feedback|{
                                        let key=(feedback.party_id.clone(),feedback.user_id.clone(),feedback.bout.number,!feedback.note.is_empty());
                                        if pending_feedback.insert(key.clone()){
                                            if let Some(sink)=server.feedback_sink(){
                                                let sender=server.room(&match_id);
                                                tokio::spawn(async move{let result=sink.submit(feedback.clone()).await;let _=sender.send(RoomCmd::FeedbackStored{conn,feedback,result});});
                                            }else{
                                                pending_feedback.remove(&key);
                                                send_to(entry,&ServerMsg::FeedbackResult{number:feedback.bout.number,with_note:!feedback.note.is_empty(),saved:false,rewarded:false,message:Some("Your feedback wasn't saved. The feedback service is unavailable; please try again.".into())});
                                            }
                                        }
                                    })
                                }
                            }
                            ClientMsg::ChooseSkill { level } => room.choose_skill(&user_id, &level),
                            ClientMsg::ChooseMap { map } => room.choose_map(&user_id, map),
                            ClientMsg::CrownfallSetup { split, side } => {
                                let res = room.crownfall_setup_sized(&user_id, split, side);
                                if res.is_ok() {
                                    refresh_room_wardrobes(&server, &match_id, &conns);
                                }
                                res
                            }
                            ClientMsg::CrownfallFormat { key } => room.crownfall_format(&user_id, &key),
                            ClientMsg::CrownfallJoin { prefer, seat } => {
                                let res = room.crownfall_join(&user_id, &prefer[..prefer.len().min(4)], seat);
                                if res.is_ok() && !entry.guest {
                                    spawn_wardrobe_refresh(&server, &match_id, &user_id);
                                }
                                res
                            }
                            ClientMsg::CrownfallWatch => room.crownfall_watch(&user_id),
                            ClientMsg::CrownfallBegin => room.crownfall_begin(&user_id),
                            ClientMsg::CrownfallLeave => {
                                if room.is_cross_lobby() {
                                    return_conn_home(&server, &match_id, &mut room, &mut conns, conn);
                                    continue;
                                }
                                room.crownfall_leave(&user_id)
                            }
                            ClientMsg::CrownfallEnd => room.crownfall_end(&user_id),
                            ClientMsg::ReturnToLobby => room.return_to_lobby(&user_id),
                            ClientMsg::ReturnHome => {
                                if room.is_cross_lobby() {
                                    return_conn_home(&server, &match_id, &mut room, &mut conns, conn);
                                    continue;
                                }
                                Ok(())
                            }
                            ClientMsg::RankedQuery { queue, scope } => {
                                let queue = crate::ranked::normalize_queue(&queue).to_string();
                                let scope = crate::ranked::normalize_scope(scope.as_deref()).to_string();
                                let mut cohort_ids: Vec<String> = room
                                    .members
                                    .iter()
                                    .filter(|m| !m.is_bot)
                                    .map(|m| m.user_id.clone())
                                    .collect();
                                for rival in server.recent_rivals_for(&user_id) {
                                    if !cohort_ids.iter().any(|id| id == &rival) {
                                        cohort_ids.push(rival);
                                    }
                                }
                                if !cohort_ids.iter().any(|id| id == &user_id) {
                                    cohort_ids.push(user_id.clone());
                                }
                                let srv = server.clone();
                                let sender = server.room(&match_id);
                                let uid = user_id.clone();
                                let uname = entry.name.clone();
                                tokio::spawn(async move {
                                    let profile = srv.ranked_profile(&uid, &uname, &queue).await;
                                    let (entries, me) = srv
                                        .ranked_leaderboard(&uid, &queue, &scope, Some(&cohort_ids))
                                        .await;
                                    let _ = sender.send(RoomCmd::RankedQueryResult {
                                        conn,
                                        user_id: uid,
                                        queue,
                                        scope,
                                        profile,
                                        entries,
                                        me,
                                    });
                                });
                                Ok(())
                            }
                            ClientMsg::GiveProps { seat, kind } => {
                                room.give_props(&user_id, seat, &kind).map(|res| {
                                    let msg = ServerMsg::PropsUpdate {
                                        counts: res.counts,
                                        last_giver_seat: Some(res.giver_seat),
                                        last_target_seat: Some(res.target_seat),
                                        last_kind: Some(res.kind.as_str().to_string()),
                                    };
                                    for c in conns.values() {
                                        send_to(c, &msg);
                                    }
                                    let srv = server.clone();
                                    let sender = server.room(&match_id);
                                    let mid = res.match_id;
                                    let giver = res.giver_user_id;
                                    let recipient = res.recipient_user_id;
                                    let pkind = res.kind;
                                    tokio::spawn(async move {
                                        if let Ok(summary) = srv.give_props(&mid, &giver, &recipient, pkind).await {
                                            let _ = sender.send(RoomCmd::PropsPersisted { summary });
                                        }
                                    });
                                })
                            }
                            ClientMsg::ChallengeCreate { format } => {
                                if room.is_cross_lobby() || room.phase != Phase::Lobby {
                                    Err(crate::room::RoomError::WrongPhase)
                                } else if !crate::matchmaking::valid_format(&format) {
                                    Err(crate::room::RoomError::UnknownMinigame)
                                } else {
                                    let count = room.members.iter().filter(|m| !m.is_bot && m.connected).count();
                                    let cap = crate::matchmaking::team_cap(&format);
                                    if count == 0 {
                                        Err(crate::room::RoomError::NotEnoughPlayers)
                                    } else if count > cap {
                                        Err(crate::room::RoomError::TooManyPlayers)
                                    } else {
                                        server.inner.matchmaker.lock().unwrap().dequeue(&match_id);
                                        let code = server.inner.challenge_registry.lock().unwrap().create(&match_id, &format);
                                        let q_msg = queue_state_msg(None);
                                        let c_msg = ServerMsg::ChallengeState {
                                            active: true,
                                            code: Some(code),
                                            format: Some(format),
                                        };
                                        for c in conns.values() {
                                            send_to(c, &q_msg);
                                            send_to(c, &c_msg);
                                        }
                                        Ok(())
                                    }
                                }
                            }
                            ClientMsg::ChallengeCancel => {
                                server.inner.challenge_registry.lock().unwrap().cancel(&match_id);
                                let msg = ServerMsg::ChallengeState {
                                    active: false,
                                    code: None,
                                    format: None,
                                };
                                for c in conns.values() {
                                    send_to(c, &msg);
                                }
                                Ok(())
                            }
                            ClientMsg::ChallengeJoin { code } => {
                                if room.is_cross_lobby() || room.phase != Phase::Lobby {
                                    Err(crate::room::RoomError::WrongPhase)
                                } else {
                                    let count = room.members.iter().filter(|m| !m.is_bot && m.connected).count();
                                    let cap_err = {
                                        let reg = server.inner.challenge_registry.lock().unwrap();
                                        reg.active_format_for_code(&code).and_then(|fmt| {
                                            let cap = crate::matchmaking::team_cap(fmt);
                                            (count > cap).then_some(format!("Too many players in lobby for {fmt} (max {cap})."))
                                        })
                                    };
                                    if let Some(message) = cap_err {
                                        send_to(entry, &ServerMsg::Error { message, code: None });
                                        Ok(())
                                    } else {
                                        let taken = server.inner.challenge_registry.lock().unwrap().take_by_code(&code, &match_id);
                                        match taken {
                                            Err(message) => {
                                                send_to(entry, &ServerMsg::Error { message, code: None });
                                                Ok(())
                                            }
                                            Ok((host_lobby_id, format)) => {
                                                let srv = server.clone();
                                                let vs_match_id = srv.next_cross_lobby_id("vs");
                                                let join_lobby_id = match_id.clone();
                                                tokio::spawn(async move {
                                                    handoff_lobbies(
                                                        srv,
                                                        vs_match_id,
                                                        format,
                                                        false,
                                                        vec![host_lobby_id],
                                                        vec![join_lobby_id],
                                                        true,
                                                    )
                                                    .await;
                                                });
                                                Ok(())
                                            }
                                        }
                                    }
                                }
                            }
                            ClientMsg::QueueJoin { format, ranked } => {
                                if room.is_cross_lobby() || room.phase != Phase::Lobby {
                                    Err(crate::room::RoomError::WrongPhase)
                                } else if !crate::matchmaking::valid_format(&format) {
                                    send_to(entry, &ServerMsg::Error {
                                        message: "Unsupported Snowdrift format.".to_string(),
                                        code: None,
                                    });
                                    Ok(())
                                } else {
                                    let humans: Vec<(String, String)> = room
                                        .members
                                        .iter()
                                        .filter(|m| !m.is_bot && m.connected)
                                        .map(|m| (m.user_id.clone(), m.name.clone()))
                                        .collect();
                                    let cap = crate::matchmaking::team_cap(&format);
                                    if humans.is_empty() {
                                        send_to(entry, &ServerMsg::Error {
                                            message: "Your lobby needs at least one player to queue.".to_string(),
                                            code: None,
                                        });
                                        Ok(())
                                    } else if humans.len() > cap {
                                        send_to(entry, &ServerMsg::Error {
                                            message: format!("Too many players ({}) for {format} (max {cap} per team).", humans.len()),
                                            code: None,
                                        });
                                        Ok(())
                                    } else if ranked {
                                        let srv = server.clone();
                                        let sender = server.room(&match_id);
                                        let queue = crate::ranked::queue_key(&format).to_string();
                                        tokio::spawn(async move {
                                            let mut total_mmr = 0i64;
                                            let mut n = 0i64;
                                            for (uid, uname) in humans {
                                                let profile = srv.ranked_profile(&uid, &uname, &queue).await;
                                                total_mmr += i64::from(profile.mmr);
                                                n += 1;
                                            }
                                            let avg_mmr = if n == 0 {
                                                crate::ranked::DEFAULT_MMR
                                            } else {
                                                (total_mmr / n) as i32
                                            };
                                            let _ = sender.send(RoomCmd::QueueJoinWithMmr {
                                                conn,
                                                format,
                                                ranked: true,
                                                avg_mmr,
                                            });
                                        });
                                        Ok(())
                                    } else {
                                        let count = humans.len();
                                        let res = {
                                            let mut mm = server.inner.matchmaker.lock().unwrap();
                                            mm.enqueue_with_mmr(
                                                match_id.clone(),
                                                format,
                                                false,
                                                count,
                                                crate::ranked::DEFAULT_MMR,
                                            )
                                            .map(|()| mm.status_for(&match_id))
                                        };
                                        match res {
                                            Err(message) => {
                                                send_to(entry, &ServerMsg::Error { message, code: None });
                                            }
                                            Ok(snap) => {
                                                if server.inner.challenge_registry.lock().unwrap().cancel(&match_id) {
                                                    let c_msg = ServerMsg::ChallengeState {
                                                        active: false,
                                                        code: None,
                                                        format: None,
                                                    };
                                                    for c in conns.values() {
                                                        send_to(c, &c_msg);
                                                    }
                                                }
                                                let msg = queue_state_msg(snap);
                                                for c in conns.values() {
                                                    send_to(c, &msg);
                                                }
                                            }
                                        }
                                        Ok(())
                                    }
                                }
                            }
                            ClientMsg::QueueLeave => {
                                server.inner.matchmaker.lock().unwrap().dequeue(&match_id);
                                let msg = queue_state_msg(None);
                                for c in conns.values() {
                                    send_to(c, &msg);
                                }
                                Ok(())
                            }
                            ClientMsg::ChooseMode { party } => room.choose_mode(&user_id, party),
                            ClientMsg::ChooseRounds { rounds } => room.choose_rounds(&user_id,rounds),
                            ClientMsg::ChooseCity{police,jobs,host_police}=>room.choose_city(&user_id,police,jobs,host_police),
                            ClientMsg::StartCity{watch}=>room.start_city(&user_id,watch),
                            ClientMsg::CityAction{held,suction}=>room.city_action(&user_id,held,suction),
                            ClientMsg::CityTool{tool}=>room.city_tool(&user_id,tool),
                            ClientMsg::CityAutomate{on}=>room.city_automate(&user_id,on),
                            ClientMsg::CityReady=>room.city_ready(&user_id),
                            ClientMsg::CityVehicle=>room.city_vehicle(&user_id),
                            ClientMsg::CityResetCar=>room.city_reset_car(&user_id),
                            ClientMsg::CityTrace{x,y}=>room.city_trace(&user_id,x,y),
                            ClientMsg::CityStruggle=>room.city_struggle(&user_id),
                            ClientMsg::CityItem{act,yaw}=>room.city_item(&user_id,act,yaw),
                            ClientMsg::CityDodge{yaw}=>room.city_dodge(&user_id,yaw),
                            ClientMsg::CityTakedown{yaw}=>room.city_takedown(&user_id,yaw),
                            ClientMsg::CityCallout{yaw}=>room.city_callout(&user_id,yaw),
                            ClientMsg::CityClarity{held}=>room.city_clarity(&user_id,held),
                            ClientMsg::CityRule{rule,on}=>room.city_rule(&user_id,rule,on),
                            ClientMsg::CityDeal=>room.city_deal(&user_id),
                            ClientMsg::CityWatch{seat}=>room.city_watch(&user_id,seat),
                            ClientMsg::CityCheck{input}=>room.city_check(&user_id,input),
                            ClientMsg::CitySlip{input}=>room.city_slip(&user_id,input),
                            ClientMsg::ChooseMature { on } => room.choose_mature(&user_id, on),
                            ClientMsg::ChoosePairs { on } => room.choose_pairs(&user_id, on),
                            ClientMsg::Ready => room.ready(&user_id),
                            ClientMsg::Pick { character } => room.pick(&user_id, &character),
                            ClientMsg::Start => {
                                let res = room.start(&user_id);
                                if res.is_ok() {
                                    refresh_room_wardrobes(&server, &match_id, &conns);
                                }
                                res
                            }
                            ClientMsg::StartParty => room.start_party(&user_id),
                            ClientMsg::UseItem {
                                item,
                                target,
                                number,
                            } => room.use_item(&user_id, item, target, number),
                            ClientMsg::PassItems => room.pass_items(&user_id),
                            ClientMsg::Roll => room.roll(&user_id),
                            ClientMsg::Shop { item, upgrade } => room.shop(&user_id, item, upgrade),
                            ClientMsg::FireCannon { power, stop } => room.fire(&user_id, power, stop),
                            ClientMsg::Lob { yaw, pitch, power } => room.lob(&user_id, yaw, pitch, power),
                            ClientMsg::Swing { yaw, stop } => room.swing(&user_id, yaw, stop),
                            ClientMsg::Check { stop } => room.check(&user_id, stop),
                            ClientMsg::Suck => room.suck(&user_id),
                            ClientMsg::Vacuum { yaw, on, blow } => room.aim_vacuum(&user_id, yaw, on, blow),
                            ClientMsg::StowVacuum => room.stow_vacuum(&user_id),
                            ClientMsg::Brace { on } => room.brace(&user_id, on),
                            ClientMsg::ThrowCrate => room.throw_crate(&user_id),
                            ClientMsg::ThrowSnowball => room.throw_snowball(&user_id),
                            ClientMsg::StartSandbox { costume } => {
                                match room.check_start_sandbox(&user_id) {
                                    Err(error) => Err(error),
                                    Ok(()) => if let Some(costume) = costume {
                                        let imported = costume.model_id.as_deref().is_some_and(|id| !crate::roster::cosmetics().iter().any(|item| item.slot == "model" && item.id == id));
                                        let wardrobe = if imported && !entry.guest { server.wardrobe(&user_id).await } else { None };
                                        room.start_sandbox_with_preview(&user_id, costume, wardrobe.as_ref())
                                    } else { room.start_sandbox(&user_id) },
                                }
                            },
                            ClientMsg::Dev { tool } => room.dev(&user_id, tool),
                            ClientMsg::StartCitySandbox { police } => room.start_city_sandbox(&user_id, police),
                            ClientMsg::Bet { coins } => room.bet(&user_id, coins),
                            ClientMsg::Taunt { taunt } => room.taunt(&user_id, taunt),
                            ClientMsg::ChooseBranch { node } => room.choose_branch(&user_id, node),
                            ClientMsg::EndTurn => room.end_turn(&user_id),
                            ClientMsg::AddBot => room.add_bot(&user_id),
                            ClientMsg::RemoveBot { seat } => room.remove_bot(&user_id, seat),
                            ClientMsg::Table { action } => room.table_act(&user_id, action),
                            ClientMsg::Record { on } => {
                                if let Err(message) = record(&server, &match_id, &mut room, entry, on) {
                                    send_to(entry, &ServerMsg::Error { message, code: None });
                                }
                                Ok(())
                            }
                            ClientMsg::Ping { t } => {
                                send_to(entry, &ServerMsg::Pong { t });
                                Ok(())
                            }
                            ClientMsg::Hello { .. } | ClientMsg::SnapshotMode { .. } | ClientMsg::Resync => Ok(()),
                        };
                        if let Err(e) = result {
                            send_to(entry, &ServerMsg::Error { message: e.to_string(), code: None });
                        }
                    }
                    RoomCmd::Recorder(status) => match status {
                        RecorderStatus::Live => {
                            if let Some(recording) = room.recording().cloned() {
                                room.set_recording(Some(Recording { live: true, ..recording }));
                            }
                        }
                        RecorderStatus::Ended(message) => {
                            let was_recording = room.recording().is_some();
                            room.set_recording(None);
                            if let (true, Some(message)) = (was_recording, message) {
                                let notice = ServerMsg::Error { message: format!("Recording stopped: {message}"), code: None };
                                for entry in conns.values() {
                                    send_to(entry, &notice);
                                }
                            }
                        }
                    },
                }
            }
            _ = interval.tick() => {
                events.extend(room.step());
                let is_cross_lobby = match_id.starts_with("vs-")
                    || match_id.starts_with("mm-")
                    || room.is_cross_lobby();
                if is_cross_lobby && room.phase == Phase::Playing {
                    cross_lobby_started = true;
                }
                if is_cross_lobby && cross_lobby_started && !matches!(room.phase, Phase::Playing | Phase::Countdown { .. }) {
                    server.clear_active_match(&match_id);
                }
                let mut milestone_events = milestones.observe(&room);
                let mut awards = milestones.take_awards();
                if is_cross_lobby {
                    for ev in &mut milestone_events {
                        if let Some(obj) = ev.as_object_mut() {
                            obj.insert("lobby_id".to_string(), serde_json::Value::Null);
                        }
                    }
                    for award in &mut awards {
                        if let Some(obj) = award.as_object_mut() {
                            obj.insert("lobby_id".to_string(), serde_json::Value::Null);
                        }
                    }
                }
                server.report_milestones(milestone_events);
                if !is_cross_lobby {
                    server.report_stakes(stakes.observe(&room));
                }
                server.report_awards(awards);

                if room.ranked {
                    if let Some((bout_number, format_key, winner_team, participants)) =
                        room.ranked_bout_outcome()
                    {
                        if bout_number > last_ranked_bout {
                            last_ranked_bout = bout_number;
                            let queue = crate::ranked::queue_key(format_key).to_string();
                            let srv = server.clone();
                            let sender = server.room(&match_id);
                            let mid = match_id.clone();
                            tokio::spawn(async move {
                                let deltas = srv
                                    .record_ranked_match(
                                        &mid,
                                        bout_number,
                                        &queue,
                                        winner_team,
                                        &participants,
                                    )
                                    .await;
                                let _ = sender.send(RoomCmd::RankedMatchRecorded {
                                    match_id: mid,
                                    queue,
                                    deltas,
                                });
                            });
                        }
                    }
                }

                // Anyone watching gets a seat as soon as the lobby has room.
                if room.phase == Phase::Lobby && room.tick % TICK_HZ as u64 == 0 {
                    for entry in conns.values_mut().filter(|c| !c.seated && !c.spectator) {
                        entry.seated = room.connect(&entry.user_id, &entry.name, &entry.avatar_url).is_ok();
                    }
                }

                let dirty = room.take_dirty();
                if dirty || room.tick % TICK_HZ as u64 == 0 {
                    broadcast_room(&room, &conns);
                }
                if room.table.is_some() && (dirty || room.tick % 30 == 0) {
                    for entry in conns.values() {
                        if let Some((game, view)) = room.table_view(room.table_seat_of(&entry.user_id)) {
                            send_to(entry, &ServerMsg::Table { game, view });
                        }
                    }
                }
                if room.tick % VOICE_EVERY_TICKS == 0 {
                    send_voice(&room, &mut voices);
                }
                let live = room.phase != Phase::Lobby;
                if (live && room.tick % room.snapshot_every_ticks() == 0) || (!live && (dirty || room.tick % 30 == 0)) {
                    send_snaps(&room, &mut conns, std::mem::take(&mut events));
                }

                if conns.values().all(|c| c.spectator) {
                    idle_ticks += 1;
                    if idle_ticks > IDLE_ROOM_TICKS {
                        break;
                    }
                } else {
                    idle_ticks = 0;
                }
            }
        }
    }
    if room.recording().is_some() {
        stop_recording(&server, &match_id, &mut room);
    }
    let is_cross_lobby = match_id.starts_with("vs-")
        || match_id.starts_with("mm-")
        || room.is_cross_lobby();
    if !is_cross_lobby {
        server.report_stakes(stakes.closed(&room).into_iter().collect());
    }
    server.clear_active_match(&match_id);
    if !is_cross_lobby {
        server.inner.challenge_registry.lock().unwrap().cancel(&match_id);
        server.inner.matchmaker.lock().unwrap().dequeue(&match_id);
    }
    drop(rx);
    server
        .inner
        .rooms
        .remove_if(&match_id, |_, tx| tx.is_closed());
    if conns.is_empty() {
        info!(%match_id, "party room closed after sitting empty");
    } else {
        warn!(%match_id, "party room closed with connections open");
    }
}

fn spawn_rank_profile_load(
    server: &PartyServer,
    match_id: &str,
    conn: u64,
    user_id: &str,
    name: &str,
) {
    let srv = server.clone();
    let sender = server.room(match_id);
    let uid = user_id.to_string();
    let uname = name.to_string();
    tokio::spawn(async move {
        let profile = srv.ranked_profile(&uid, &uname, "snowdrift").await;
        let _ = sender.send(RoomCmd::RankProfileLoaded {
            conn,
            user_id: uid,
            queue: "snowdrift".to_string(),
            profile,
        });
    });
}

fn snowdrift_store_price(product_id: &str) -> Option<i32> {
    if let Some(slug) = product_id.strip_prefix("tawkathon-champ-") {
        if (0..crate::pet_arena::CHAMPIONS.len()).any(|idx| {
            !crate::pet_arena::is_starter_champion(idx)
                && crate::pet_arena::champion_slug(idx) == slug
        }) {
            return Some(crate::pet_arena::CHAMPION_UNLOCK_TICKETS as i32);
        }
    }
    crate::pet_arena::all_skins()
        .iter()
        .find(|skin| skin.product_id == product_id)
        .map(|skin| skin.price as i32)
}

fn spawn_wardrobe_refresh(server: &PartyServer, match_id: &str, user_id: &str) {
    let srv = server.clone();
    let sender = server.room(match_id);
    let uid = user_id.to_string();
    tokio::spawn(async move {
        if let Some(wardrobe) = srv.wardrobe(&uid).await {
            let _ = sender.send(RoomCmd::CostumeLoaded {
                user_id: uid,
                wardrobe,
            });
        }
    });
}

fn refresh_room_wardrobes(
    server: &PartyServer,
    match_id: &str,
    conns: &HashMap<u64, Conn>,
) {
    let mut seen = std::collections::HashSet::new();
    for entry in conns.values() {
        if entry.seated && !entry.guest && seen.insert(entry.user_id.as_str()) {
            spawn_wardrobe_refresh(server, match_id, &entry.user_id);
        }
    }
}

fn spawn_props_summary_load(server: &PartyServer, match_id: &str, user_id: &str) {
    let srv = server.clone();
    let sender = server.room(match_id);
    let uid = user_id.to_string();
    tokio::spawn(async move {
        let summary = srv.props_summary(&uid).await;
        let _ = sender.send(RoomCmd::PropsLoaded {
            user_id: uid,
            total_props: summary.total_props,
        });
    });
}

#[derive(serde::Deserialize)]
struct ApiRankedProfile {
    queue: String,
    user_id: String,
    mmr: i32,
    peak_mmr: i32,
    rp: i32,
    tier: String,
    division: i16,
    games: i32,
    wins: i32,
    losses: i32,
    placements_played: i32,
    placements_total: i32,
    win_streak: i32,
}

impl ApiRankedProfile {
    fn into_rank_profile(self) -> crate::ranked::RankProfile {
        let tier = crate::ranked::Tier::from_str_lossy(&self.tier);
        let placements_played = self.placements_played.max(0) as u8;
        let placements_needed = self.placements_total.max(1) as u8;
        let division = if tier == crate::ranked::Tier::Unranked {
            0
        } else {
            self.division.max(0) as u8
        };
        let label = crate::ranked::display_label(tier, division, placements_played);
        crate::ranked::RankProfile {
            user_id: self.user_id,
            queue: self.queue,
            mmr: self.mmr,
            peak_mmr: self.peak_mmr,
            rp: self.rp,
            tier: tier.as_str().to_string(),
            division,
            label,
            games: self.games.max(0) as u32,
            wins: self.wins.max(0) as u32,
            losses: self.losses.max(0) as u32,
            placements_played,
            placements_needed,
            win_streak: self.win_streak.max(0) as u32,
            provisional: placements_played < placements_needed,
        }
    }
}

#[derive(serde::Deserialize)]
struct ApiLeaderEntry {
    rank: i32,
    user_id: String,
    username: String,
    display_name: String,
    mmr: i32,
    rp: i32,
    tier: String,
    division: i16,
    wins: i32,
    losses: i32,
}

impl ApiLeaderEntry {
    fn into_leader_entry(self) -> crate::ranked::LeaderEntry {
        let tier = crate::ranked::Tier::from_str_lossy(&self.tier);
        let division = if tier == crate::ranked::Tier::Unranked {
            0
        } else {
            self.division.max(0) as u8
        };
        let placements_played = if tier == crate::ranked::Tier::Unranked {
            0
        } else {
            crate::ranked::PLACEMENTS_NEEDED
        };
        let label = crate::ranked::display_label(tier, division, placements_played);
        let name = if self.display_name.trim().is_empty() {
            self.username
        } else {
            self.display_name
        };
        crate::ranked::LeaderEntry {
            rank: self.rank.max(0) as u32,
            user_id: self.user_id,
            name,
            tier: tier.as_str().to_string(),
            division,
            label,
            mmr: self.mmr,
            rp: self.rp,
            wins: self.wins.max(0) as u32,
            losses: self.losses.max(0) as u32,
        }
    }
}

#[derive(serde::Deserialize)]
struct ApiRankedLeaderboard {
    entries: Vec<ApiLeaderEntry>,
    me: Option<ApiLeaderEntry>,
}

#[derive(serde::Deserialize)]
struct ApiPropsSummary {
    user_id: String,
    gg_count: i64,
    clutch_count: i64,
    team_player_count: i64,
    total_props: i64,
}

impl ApiPropsSummary {
    fn into_props_summary(self) -> crate::ranked::PropsSummary {
        crate::ranked::PropsSummary {
            user_id: self.user_id,
            gg_count: self.gg_count.max(0) as u64,
            clutch_count: self.clutch_count.max(0) as u64,
            team_player_count: self.team_player_count.max(0) as u64,
            total_props: self.total_props.max(0) as u64,
        }
    }
}

#[derive(serde::Deserialize)]
struct ApiRankedDeltaView {
    user_id: String,
    team: i16,
    won: bool,
    mmr_before: i32,
    mmr_after: i32,
    rp_before: i32,
    rp_after: i32,
    rp_delta: i32,
    tier_before: String,
    div_before: i16,
    tier_after: String,
    div_after: i16,
    placements_played: i32,
    placements_total: i32,
    #[serde(default)]
    win_streak: i32,
    #[serde(default)]
    base_rp: Option<i32>,
    #[serde(default)]
    upset_rp: Option<i32>,
    #[serde(default)]
    streak_rp: Option<i32>,
    #[serde(default)]
    is_placement: Option<bool>,
}

impl ApiRankedDeltaView {
    fn into_rank_delta(self) -> crate::ranked::RankDelta {
        let tier_b = crate::ranked::Tier::from_str_lossy(&self.tier_before);
        let tier_a = crate::ranked::Tier::from_str_lossy(&self.tier_after);
        let placements_played = self.placements_played.max(0) as u8;
        let placements_needed = self.placements_total.max(1) as u8;
        let div_before = if tier_b == crate::ranked::Tier::Unranked {
            0
        } else {
            self.div_before.max(0) as u8
        };
        let div_after = if tier_a == crate::ranked::Tier::Unranked {
            0
        } else {
            self.div_after.max(0) as u8
        };
        let label_before = if tier_b == crate::ranked::Tier::Unranked {
            "Unranked".to_string()
        } else {
            crate::ranked::display_label(tier_b, div_before, placements_needed)
        };
        let label_after = crate::ranked::display_label(tier_a, div_after, placements_played);
        let ord = |t: crate::ranked::Tier, d: u8| -> u16 {
            if t == crate::ranked::Tier::Unranked {
                0
            } else {
                let ds = if t == crate::ranked::Tier::Crown {
                    4
                } else {
                    5u16.saturating_sub(u16::from(d)).clamp(1, 4)
                };
                (t as u16) * 10 + ds
            }
        };
        let (promoted, demoted) = if tier_b != crate::ranked::Tier::Unranked {
            let ob = ord(tier_b, div_before);
            let oa = ord(tier_a, div_after);
            (oa > ob, oa < ob)
        } else {
            (false, false)
        };
        let win_streak = self.win_streak.max(0) as u32;
        let is_placement = self
            .is_placement
            .unwrap_or(tier_b == crate::ranked::Tier::Unranked);
        let (base_rp, upset_rp, streak_rp) = match (self.base_rp, self.upset_rp, self.streak_rp) {
            (Some(b), Some(u), Some(s)) => (b, u, s),
            _ => crate::ranked::derive_rp_breakdown(
                self.mmr_before,
                self.mmr_after,
                self.rp_delta,
                self.won,
                win_streak,
                is_placement,
            ),
        };
        crate::ranked::RankDelta {
            user_id: self.user_id,
            team: self.team.max(0) as u8,
            won: self.won,
            mmr_before: self.mmr_before,
            mmr_after: self.mmr_after,
            rp_before: self.rp_before,
            rp_after: self.rp_after,
            rp_delta: self.rp_delta,
            tier_before: tier_b.as_str().to_string(),
            div_before,
            label_before,
            tier_after: tier_a.as_str().to_string(),
            div_after,
            label_after,
            promoted,
            demoted,
            placements_played,
            placements_needed,
            base_rp,
            upset_rp,
            streak_rp,
            win_streak,
            is_placement,
        }
    }
}

fn queue_state_msg(snap: Option<crate::matchmaking::QueueSnapshot>) -> ServerMsg<'static> {
    match snap {
        Some(s) => ServerMsg::QueueState {
            active: true,
            format: Some(s.format),
            ranked: s.ranked,
            elapsed_secs: s.elapsed_secs,
            queued_players: s.queued_players,
            needed_players: s.needed_players,
            status: s.status,
        },
        None => ServerMsg::QueueState {
            active: false,
            format: None,
            ranked: false,
            elapsed_secs: 0,
            queued_players: 0,
            needed_players: 0,
            status: String::new(),
        },
    }
}

fn send_welcome_room_snap(room: &Room, match_id: &str, entry: &Conn) {
    send_to(
        entry,
        &ServerMsg::Welcome {
            user_id: &entry.user_id,
            match_id,
            roster: ROSTER,
            tick_hz: TICK_HZ,
            snapshot_hz: TICK_HZ / SNAPSHOT_EVERY_TICKS as u32,
            guest: entry.guest,
        },
    );
    let seat = if entry.seated { room.seat_of(&entry.user_id) } else { None };
    send_to(
        entry,
        &ServerMsg::Room {
            room: room.view_for(seat),
            spectating: !entry.seated,
        },
    );
    if let Some(game) = room.snapshot_for(room.seat_of(&entry.user_id)) {
        let _ = entry.out.send(encode(&ServerMsg::Snap {
            tick: room.tick,
            game,
            events: Vec::new(),
        }));
    }
    if let Some((game, view)) = room.table_view(room.table_seat_of(&entry.user_id)) {
        send_to(entry, &ServerMsg::Table { game, view });
    }
}

fn detach_one(room: &mut Room, conns: &HashMap<u64, Conn>, entry: Conn) -> DetachedConn {
    let member = room.members.iter().find(|m| m.user_id == entry.user_id);
    let costume = member.and_then(|m| m.costume.clone());
    let unlocked = member.and_then(|m| m.unlocked.clone());
    let unlocked_skins = member.and_then(|m| m.unlocked_skins.clone());
    let tickets = member.and_then(|m| m.tickets);
    if !entry.spectator && !conns.values().any(|c| c.user_id == entry.user_id) {
        if room.is_cross_lobby() && room.phase == Phase::Playing {
            let _ = room.crownfall_leave(&entry.user_id);
        }
        room.disconnect(&entry.user_id);
    }
    DetachedConn {
        conn: entry.conn,
        user_id: entry.user_id,
        name: entry.name,
        avatar_url: entry.avatar_url,
        out: entry.out,
        spectator: entry.spectator,
        guest: entry.guest,
        delta: entry.delta,
        native: entry.native,
        owner: entry.owner,
        wardrobe: entry.wardrobe,
        costume,
        unlocked,
        unlocked_skins,
        tickets,
        home_lobby_id: entry.home_lobby_id,
        room_tx: entry.room_tx,
    }
}

fn return_conn_home(
    server: &PartyServer,
    match_id: &str,
    room: &mut Room,
    conns: &mut HashMap<u64, Conn>,
    conn: u64,
) {
    let Some(entry) = conns.remove(&conn) else { return };
    let home_lobby_id = entry.home_lobby_id.clone();
    let detached = detach_one(room, conns, entry);
    if conns.values().all(|c| c.spectator) {
        server.clear_active_match(match_id);
    }
    if home_lobby_id != match_id {
        let home_room = server.room(&home_lobby_id);
        let _ = home_room.send(RoomCmd::AttachLobby {
            conns: vec![detached],
            team_lock: None,
            origin_lobby_id: None,
            start_format: None,
        });
    }
}

fn sync_lobby_queue_count(server: &PartyServer, match_id: &str, room: &Room) {
    if room.is_cross_lobby() {
        return;
    }
    let count = room.members.iter().filter(|m| !m.is_bot && m.connected).count();
    if count == 0 {
        server.inner.challenge_registry.lock().unwrap().cancel(match_id);
        server.inner.matchmaker.lock().unwrap().dequeue(match_id);
    } else {
        server.inner.matchmaker.lock().unwrap().update_player_count(match_id, count);
    }
}

async fn detach_side(
    server: &PartyServer,
    lobbies: &[String],
) -> Vec<(String, Vec<DetachedConn>)> {
    let mut out = Vec::new();
    for lobby_id in lobbies {
        let Some(tx) = server.inner.rooms.get(lobby_id).map(|r| r.clone()) else {
            continue;
        };
        let (reply_tx, reply_rx) = tokio::sync::oneshot::channel();
        if tx
            .send(RoomCmd::DetachLobby {
                lobby_id: Some(lobby_id.clone()),
                conn: None,
                reply: reply_tx,
            })
            .is_ok()
        {
            if let Ok(conns) = reply_rx.await {
                if !conns.is_empty() {
                    out.push((lobby_id.clone(), conns));
                }
            }
        }
    }
    out
}

async fn handoff_lobbies(
    server: PartyServer,
    target_match_id: String,
    format: String,
    ranked: bool,
    blue_lobbies: Vec<String>,
    red_lobbies: Vec<String>,
    require_both_sides: bool,
) {
    {
        let mut reg = server.inner.challenge_registry.lock().unwrap();
        for lobby in blue_lobbies.iter().chain(&red_lobbies) {
            reg.cancel(lobby);
        }
    }
    {
        let mut mm = server.inner.matchmaker.lock().unwrap();
        for lobby in blue_lobbies.iter().chain(&red_lobbies) {
            mm.dequeue(lobby);
        }
    }

    let (blue_detached, red_detached) = tokio::join!(
        detach_side(&server, &blue_lobbies),
        detach_side(&server, &red_lobbies),
    );

    if (blue_detached.is_empty() && red_detached.is_empty())
        || (require_both_sides && (blue_detached.is_empty() || red_detached.is_empty()))
    {
        let notice = encode(&ServerMsg::Error {
            message: "The opposing lobby is no longer available.".into(),
            code: None,
        });
        for (lobby_id, conns) in blue_detached.into_iter().chain(red_detached) {
            for c in &conns {
                let _ = c.out.send(notice.clone());
            }
            let home_room = server.room(&lobby_id);
            let _ = home_room.send(RoomCmd::AttachLobby {
                conns,
                team_lock: None,
                origin_lobby_id: None,
                start_format: None,
            });
        }
        return;
    }

    let clear_challenge = encode(&ServerMsg::ChallengeState {
        active: false,
        code: None,
        format: None,
    });
    let clear_queue = encode(&queue_state_msg(None));
    for (_, conns) in blue_detached.iter().chain(&red_detached) {
        for c in conns {
            let _ = c.out.send(clear_challenge.clone());
            let _ = c.out.send(clear_queue.clone());
        }
    }

    for (lobby_id, _) in &blue_detached {
        server
            .inner
            .active_match
            .insert(lobby_id.clone(), (target_match_id.clone(), 0));
    }
    for (lobby_id, _) in &red_detached {
        server
            .inner
            .active_match
            .insert(lobby_id.clone(), (target_match_id.clone(), 1));
    }

    let target_room = server.room(&target_match_id);
    let mut started = false;
    for (team, groups) in [(0u8, blue_detached), (1u8, red_detached)] {
        for (lobby_id, conns) in groups {
            let start_format = if !started {
                started = true;
                Some((format.clone(), ranked))
            } else {
                None
            };
            let _ = target_room.send(RoomCmd::AttachLobby {
                conns,
                team_lock: Some(team),
                origin_lobby_id: Some(lobby_id),
                start_format,
            });
        }
    }
}

fn record(server: &PartyServer, match_id: &str, room: &mut Room, by: &Conn, on: bool) -> Result<(), String> {
    if !on {
        stop_recording(server, match_id, room);
        return Ok(());
    }
    if by.guest {
        return Err("Sign in to record.".into());
    }
    if match_id.starts_with("PLAY-") {
        return Err("Games in play channels are not recorded yet.".into());
    }
    if match_id.starts_with("vs-") || match_id.starts_with("mm-") || room.is_cross_lobby() {
        return Err("Cross-lobby matches cannot be recorded yet.".into());
    }
    if !by.seated {
        return Err("Take a seat to record.".into());
    }
    if room.recording().is_some() {
        return Ok(());
    }
    let recorder = server.recorder().ok_or("Recording is not available here.")?;
    let watch = serde_json::json!({
        "ws_url": server.public_url(),
        "token": server.recorder_pass(match_id),
        "match_id": match_id,
    });
    recorder.start(match_id, room.view().minigame_name, &by.user_id, watch)?;
    room.set_recording(Some(Recording {
        by: by.name.clone(),
        by_user_id: by.user_id.clone(),
        since: auth::now_unix(),
        live: false,
    }));
    Ok(())
}

fn stop_recording(server: &PartyServer, match_id: &str, room: &mut Room) {
    if room.recording().is_some() {
        if let Some(recorder) = server.recorder() {
            recorder.stop(match_id);
        }
        room.set_recording(None);
    }
}

/// The key passes are signed with. Set `PARTY_SECRET` so passes stay valid across a
/// restart or a failover to another copy; without it each process makes its own.
pub fn signing_secret(var: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    match std::env::var(var) {
        Ok(value) if !value.is_empty() => Sha256::digest(value.as_bytes()).into(),
        _ => {
            let mut secret = [0u8; 32];
            rand::rng().fill(&mut secret);
            secret
        }
    }
}

/// Whether this is a dev stack, where the sandbox is open: `PARTY_DEV_TOOLS=1`.
fn dev_tools() -> bool {
    std::env::var("PARTY_DEV_TOOLS").is_ok_and(|v| v == "1")
}

#[cfg(test)]
mod native_handoff_tests {
    use super::*;
    use serde_json::{Value, json};
    use tokio_tungstenite::{
        MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message as ClientMessage,
    };

    async fn until_message(
        socket: &mut WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>,
        label: &str,
        matches: impl Fn(&Value) -> bool,
    ) -> Value {
        tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                let frame = socket.next().await.expect("socket closed").expect("socket error");
                let ClientMessage::Text(text) = frame else { continue };
                let message: Value = serde_json::from_str(&text).expect("server JSON");
                if message["type"] == "error" {
                    panic!("{label}: {message}");
                }
                if matches(&message) {
                    return message;
                }
            }
        })
        .await
        .unwrap_or_else(|_| panic!("timed out waiting for {label}"))
    }

    async fn native_player(
        server: &PartyServer,
        url: &str,
        endpoint: &str,
        match_id: &str,
        id: &str,
        owner: bool,
    ) -> WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>> {
        let source = server.issue_token_for(match_id, id, id, "", None, false, owner);
        let ticket: Value = reqwest::Client::new()
            .post(endpoint)
            .json(&json!({"token":source,"user_id":id,"match_id":match_id}))
            .send()
            .await
            .unwrap()
            .error_for_status()
            .unwrap()
            .json()
            .await
            .unwrap();
        let (mut socket, _) = connect_async(url).await.unwrap();
        socket
            .send(ClientMessage::Text(json!({"type":"hello","token":ticket["token"]}).to_string().into()))
            .await
            .unwrap();
        until_message(&mut socket, "welcome", |message| {
            message["type"] == "welcome" && message["user_id"] == id
        })
        .await;
        socket
    }

    #[tokio::test]
    async fn two_native_players_can_start_the_same_one_vs_one_bout() {
        let reserve = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = reserve.local_addr().unwrap().port();
        drop(reserve);
        let url = format!("ws://127.0.0.1:{port}/party/ws");
        let server = PartyServer::start(PartyConfig {
            bind: format!("127.0.0.1:{port}").parse().unwrap(),
            public_url: url.clone(),
        })
        .await
        .unwrap();
        let endpoint = format!("http://127.0.0.1:{port}/party/native-pass");
        let mut first = native_player(&server, &url, &endpoint, "native-1v1", "player-one", true).await;
        let mut second = native_player(&server, &url, &endpoint, "native-1v1", "player-two", false).await;
        for socket in [&mut first, &mut second] {
            let room = until_message(socket, "two seats", |message| {
                message["type"] == "room"
                    && message["room"]["members"].as_array().is_some_and(|m| m.len() == 2)
            })
            .await;
            assert_eq!(room["room"]["match_id"], "native-1v1");
            assert_eq!(room["spectating"], false);
        }
        first.send(ClientMessage::Text(json!({"type":"choose_game","key":"bumper"}).to_string().into())).await.unwrap();
        first.send(ClientMessage::Text(json!({"type":"start"}).to_string().into())).await.unwrap();
        for socket in [&mut first, &mut second] {
            let room = until_message(socket, "shared practice", |message| {
                message["type"] == "room"
                    && message["room"]["phase"]["name"] == "practice"
                    && message["room"]["minigame"] == "bumper"
            })
            .await;
            assert_eq!(room["room"]["members"].as_array().unwrap().len(), 2);
            until_message(socket, "bout snapshot", |message| {
                message["type"] == "snap" && message["game"]["game"] == "bumper"
            })
            .await;
        }
        first.send(ClientMessage::Text(json!({"type":"ready"}).to_string().into())).await.unwrap();
        second.send(ClientMessage::Text(json!({"type":"ready"}).to_string().into())).await.unwrap();
        for socket in [&mut first, &mut second] {
            until_message(socket, "shared countdown", |message| {
                message["type"] == "room"
                    && message["room"]["phase"]["name"] == "countdown"
            })
            .await;
        }
        for socket in [&mut first, &mut second] {
            until_message(socket, "live one-vs-one bout", |message| {
                message["type"] == "room"
                    && message["room"]["phase"]["name"] == "playing"
                    && message["room"]["members"].as_array().is_some_and(|m| m.len() == 2)
            })
            .await;
        }
    }

    #[tokio::test]
    async fn two_native_players_draft_and_replicate_crownfall_combat() {
        let reserve = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = reserve.local_addr().unwrap().port();
        drop(reserve);
        let url = format!("ws://127.0.0.1:{port}/party/ws");
        let server = PartyServer::start(PartyConfig {
            bind: format!("127.0.0.1:{port}").parse().unwrap(),
            public_url: url.clone(),
        })
        .await
        .unwrap();
        let endpoint = format!("http://127.0.0.1:{port}/party/native-pass");
        let mut first = native_player(&server, &url, &endpoint, "native-crownfall", "player-one", true).await;
        let mut second = native_player(&server, &url, &endpoint, "native-crownfall", "player-two", false).await;
        until_message(&mut first, "second player seated", |message| {
            message["type"] == "room"
                && message["room"]["members"].as_array().is_some_and(|m| m.len() == 2)
        })
        .await;
        first.send(ClientMessage::Text(json!({"type":"choose_game","key":"pet_teamfight"}).to_string().into())).await.unwrap();
        first.send(ClientMessage::Text(json!({"type":"crownfall_setup","split":true}).to_string().into())).await.unwrap();
        first.send(ClientMessage::Text(json!({"type":"start"}).to_string().into())).await.unwrap();
        let mut seats = [0u64; 2];
        let mut picks = [0u64; 2];
        for (index, socket) in [&mut first, &mut second].into_iter().enumerate() {
            let user = if index == 0 { "player-one" } else { "player-two" };
            // The room opens with the host seated; the other person is asked.
            let room = until_message(socket, "the Crownfall room", |message| {
                message["type"] == "room" && message["room"]["minigame"] == "pet_teamfight"
                    && message["room"]["phase"]["name"] == "playing"
            })
            .await;
            let members = room["room"]["members"].as_array().unwrap();
            assert_eq!(members.len(), 2, "the room seats no bots of its own");
            assert_eq!(room["room"]["crownfall_starter"], "player-one");
            assert_eq!(room["spectating"], false);
            let member = members.iter().find(|member| member["user_id"] == user).unwrap();
            seats[index] = member["seat"].as_u64().unwrap();
            if index == 1 {
                assert_eq!(member["crownfall"], "out");
                socket.send(ClientMessage::Text(json!({"type":"crownfall_join","prefer":[2, 1]})
                    .to_string().into())).await.unwrap();
            }
            let snapshot = until_message(socket, "a seat in the Crownfall room", |message| {
                message["type"] == "snap" && message["game"]["game"] == "pet_teamfight"
                    && message["game"]["players"].as_array().is_some_and(|players| players.iter()
                        .any(|player| player["seat"].as_u64() == Some(seats[index])))
            })
            .await;
            assert_eq!(snapshot["game"]["draft_flow"]["open"], true);
            let me = snapshot["game"]["players"].as_array().unwrap().iter()
                .find(|player| player["seat"].as_u64() == Some(seats[index])).unwrap();
            assert_eq!(me["suggested"], true);
            if index == 1 {
                // Two teams: the second person is seated on the other side,
                // in the position they asked for first.
                assert!(me["team"] == 1 && me["position"] == 2 && me["reason"] == "played");
            }
            picks[index] = me["champ"].as_u64().unwrap();
        }
        for (index, (socket, champion)) in [(&mut first, picks[0]), (&mut second, picks[1])].into_iter().enumerate() {
            // The first player confirms with the code bots and old clients
            // put in `input`, the second with the command.
            let confirm = if index == 0 {
                json!({"type":"input","x":0.0,"z":0.0,"yaw":champion as f32,"pitch":1.0})
            } else {
                json!({"type":"arena_command","command":{"kind":"draft_confirm","champion":champion}})
            };
            socket.send(ClientMessage::Text(confirm.to_string().into())).await.unwrap();
        }
        until_message(&mut first, "both locked in", |message| {
            message["type"] == "snap" && message["game"]["players"].as_array().is_some_and(|players|
                seats.iter().all(|seat| players.iter().any(|player|
                    player["seat"].as_u64() == Some(*seat) && player["selected"] == true)))
        }).await;
        first.send(ClientMessage::Text(json!({"type":"crownfall_begin"}).to_string().into())).await.unwrap();
        let battle_first = until_message(&mut first, "first Crownfall champion in combat", |message| {
            message["type"] == "snap" && message["game"]["draft"] == false
                && message["game"]["players"].as_array().is_some_and(|players|
                    players.iter().any(|player| player["seat"].as_u64() == Some(seats[0])
                        && player["selected"] == true))
        }).await;
        let battle_second = until_message(&mut second, "second Crownfall champion in combat", |message| {
            message["type"] == "snap" && message["game"]["draft"] == false
                && message["game"]["players"].as_array().is_some_and(|players|
                    players.iter().any(|player| player["seat"].as_u64() == Some(seats[1])
                        && player["selected"] == true))
        }).await;
        let my_player = battle_first["game"]["players"].as_array().unwrap().iter()
            .find(|player| player["seat"].as_u64() == Some(seats[0])).unwrap();
        let their_player = battle_second["game"]["players"].as_array().unwrap().iter()
            .find(|player| player["seat"].as_u64() == Some(seats[1])).unwrap();
        assert_ne!(my_player["team"], their_player["team"]);
        let start_x = my_player["pet_x"].as_f64().unwrap();
        let start_z = my_player["pet_z"].as_f64().unwrap();
        // One order, sent while the gates are still shut: it is kept and
        // walked once they open, with no further packets.
        first.send(ClientMessage::Text(json!({"type":"arena_order","seq":1,
            "order":{"kind":"move","x":start_x + 3.0,"z":start_z}}).to_string().into())).await.unwrap();
        first.send(ClientMessage::Text(json!({"type":"arena_command",
            "command":{"kind":"rank_up","slot":0}}).to_string().into())).await.unwrap();
        let moved = until_message(&mut first, "Crownfall movement replicated", |message| {
            message["type"] == "snap" && message["game"]["players"].as_array()
                .into_iter().flatten().any(|player| player["seat"].as_u64() == Some(seats[0])
                    && player["pet_x"].as_f64().is_some_and(|x| x > start_x + 0.25))
        }).await;
        assert_eq!(moved["game"]["order_seq"], 1);
        assert_eq!(moved["game"]["players"].as_array().unwrap().iter()
            .find(|player| player["seat"].as_u64() == Some(seats[0])).unwrap()["ranks"][0], 1);
        first.send(ClientMessage::Text(json!({"type":"arena_cast","seq":2,"slot":0,
            "x":start_x + 10.0,"z":start_z}).to_string().into())).await.unwrap();
        let cast = until_message(&mut first, "own Crownfall cast", |message| {
            message["type"] == "snap" && message["events"].as_array()
                .into_iter().flatten().any(|event| event["kind"] == "pet_arena_cast"
                    && event["seat"].as_u64() == Some(seats[0]))
        }).await;
        let cast_tick = cast["tick"].as_u64().unwrap();
        let opposing = until_message(&mut second, "opponent view after hidden cast", |message| {
            message["type"] == "snap" && message["tick"].as_u64()
                .is_some_and(|tick| tick >= cast_tick)
        }).await;
        assert!(opposing["game"]["players"].as_array().unwrap().iter()
            .any(|player| player["seat"].as_u64() == Some(seats[0])
                && player["hidden"] == true && player["pet_x"].is_null()));
        assert!(!opposing["events"].as_array().unwrap().iter().any(|event|
            event["kind"] == "pet_arena_cast" && event["seat"].as_u64() == Some(seats[0])));

        let source = server.issue_token_for("native-crownfall", "spectator", "Spectator",
            "", None, true, false);
        let ticket: Value = reqwest::Client::new().post(&endpoint)
            .json(&json!({"token":source,"user_id":"spectator",
                "match_id":"native-crownfall"}))
            .send().await.unwrap().error_for_status().unwrap().json().await.unwrap();
        let (mut viewer, _) = connect_async(&url).await.unwrap();
        viewer.send(ClientMessage::Text(json!({"type":"hello","token":ticket["token"]})
            .to_string().into())).await.unwrap();
        until_message(&mut viewer, "spectator welcome", |message|
            message["type"] == "welcome").await;
        let spectator_room = until_message(&mut viewer, "spectator room", |message|
            message["type"] == "room").await;
        assert_eq!(spectator_room["spectating"], true);
        let public = until_message(&mut viewer, "public Crownfall view", |message|
            message["type"] == "snap" && message["game"]["draft"] == false).await;
        for seat in seats {
            assert!(public["game"]["players"].as_array().unwrap().iter().any(|player|
                player["seat"].as_u64() == Some(seat)
                    && player["hidden"] == true && player["pet_x"].is_null()));
        }
    }

    #[tokio::test]
    async fn a_delta_client_gets_patches_and_a_plain_one_whole_snapshots() {
        let reserve = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = reserve.local_addr().unwrap().port();
        drop(reserve);
        let url = format!("ws://127.0.0.1:{port}/party/ws");
        let server = PartyServer::start(PartyConfig {
            bind: format!("127.0.0.1:{port}").parse().unwrap(),
            public_url: url.clone(),
        })
        .await
        .unwrap();
        let endpoint = format!("http://127.0.0.1:{port}/party/native-pass");
        let mut modern = native_player(&server, &url, &endpoint, "native-delta", "player-one", true).await;
        let mut plain = native_player(&server, &url, &endpoint, "native-delta", "player-two", false).await;
        modern.send(ClientMessage::Text(json!({"type":"snapshot_mode","delta":true}).to_string().into())).await.unwrap();
        until_message(&mut modern, "second player seated", |message| {
            message["type"] == "room"
                && message["room"]["members"].as_array().is_some_and(|m| m.len() == 2)
        })
        .await;
        modern.send(ClientMessage::Text(json!({"type":"choose_game","key":"pet_teamfight"}).to_string().into())).await.unwrap();
        modern.send(ClientMessage::Text(json!({"type":"start"}).to_string().into())).await.unwrap();
        for socket in [&mut modern, &mut plain] {
            until_message(socket, "Crownfall playing phase", |message| {
                message["type"] == "room" && message["room"]["phase"]["name"] == "playing"
            }).await;
        }

        let keyframe = until_message(&mut modern, "a whole Crownfall snapshot", |message| {
            message["type"] == "snap" && message["game"]["game"] == "pet_teamfight"
        }).await;
        let mut game = keyframe["game"].clone();
        let mut tick = keyframe["tick"].as_u64().unwrap();
        for _ in 0..40 {
            let message = until_message(&mut modern, "a delta", |message|
                matches!(message["type"].as_str(), Some("snap" | "delta"))).await;
            assert_eq!(message["type"], "delta", "a negotiated client is sent patches");
            assert_eq!(message["tick"].as_u64().unwrap(), tick + 2, "Crownfall is sent every second tick");
            tick += 2;
            let before = game["time"].as_f64().unwrap();
            crate::snapdelta::apply(&mut game, &message["patch"]).unwrap();
            assert!(game["time"].as_f64().unwrap() > before);
            assert_eq!(game["players"].as_array().unwrap().len(), 8);
        }

        modern.send(ClientMessage::Text(json!({"type":"resync"}).to_string().into())).await.unwrap();
        let mut whole = None;
        for _ in 0..30 {
            let message = until_message(&mut modern, "a snapshot after the resync", |message|
                matches!(message["type"].as_str(), Some("snap" | "delta"))).await;
            if message["type"] == "snap" {
                whole = Some(message);
                break;
            }
            crate::snapdelta::apply(&mut game, &message["patch"]).unwrap();
        }
        let whole = whole.expect("a resync is answered with a whole snapshot");
        // The patched copy is one snapshot behind the whole one at most, so
        // everything that does not move between two snapshots must agree.
        for field in ["towers", "champions", "crown_hp", "team_score", "limit"] {
            assert_eq!(game[field], whole["game"][field], "{field} drifted from the server");
        }
        let after = until_message(&mut modern, "deltas resume", |message|
            matches!(message["type"].as_str(), Some("snap" | "delta"))).await;
        assert_eq!(after["type"], "delta");

        let mut last = None;
        for _ in 0..20 {
            let message = until_message(&mut plain, "a whole snapshot", |message|
                matches!(message["type"].as_str(), Some("snap" | "delta"))).await;
            assert_eq!(message["type"], "snap", "a client that never asked keeps whole snapshots");
            let tick = message["tick"].as_u64().unwrap();
            if let Some(last) = last {
                assert_eq!(tick, last + 2);
            }
            last = Some(tick);
        }
    }

    #[tokio::test]
    async fn four_native_players_share_a_crownfall_team_match() {
        let reserve = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = reserve.local_addr().unwrap().port();
        drop(reserve);
        let url = format!("ws://127.0.0.1:{port}/party/ws");
        let server = PartyServer::start(PartyConfig {
            bind: format!("127.0.0.1:{port}").parse().unwrap(),
            public_url: url.clone(),
        }).await.unwrap();
        let endpoint = format!("http://127.0.0.1:{port}/party/native-pass");
        let mut sockets = Vec::new();
        for index in 0..4 {
            sockets.push(native_player(&server, &url, &endpoint,
                "native-crownfall-team", &format!("player-{index}"), index == 0).await);
        }
        for socket in &mut sockets {
            until_message(socket, "four human seats", |message| {
                message["type"] == "room" && message["room"]["members"]
                    .as_array().is_some_and(|members| members.len() == 4)
            }).await;
        }
        sockets[0].send(ClientMessage::Text(json!({"type":"choose_game",
            "key":"pet_teamfight"}).to_string().into())).await.unwrap();
        sockets[0].send(ClientMessage::Text(json!({"type":"start"})
            .to_string().into())).await.unwrap();
        let mut seats = [0u64; 4];
        let mut picks = [0u64; 4];
        for (index, socket) in sockets.iter_mut().enumerate() {
            let room = until_message(socket, "the Crownfall room", |message| {
                message["type"] == "room" && message["room"]["minigame"] == "pet_teamfight"
                    && message["room"]["phase"]["name"] == "playing"
            }).await;
            let members = room["room"]["members"].as_array().unwrap();
            assert_eq!(members.len(), 4, "the room seats no bots of its own");
            seats[index] = members.iter().find(|member|
                member["user_id"] == format!("player-{index}"))
                .and_then(|member| member["seat"].as_u64()).unwrap();
            if index > 0 {
                socket.send(ClientMessage::Text(json!({"type":"crownfall_join"})
                    .to_string().into())).await.unwrap();
            }
            let snapshot = until_message(socket, "a seat in the team draft", |message|
                message["type"] == "snap" && message["game"]["game"] == "pet_teamfight"
                    && message["game"]["players"].as_array().is_some_and(|players| players.iter()
                        .any(|player| player["seat"].as_u64() == Some(seats[index]))))
                .await;
            picks[index] = snapshot["game"]["players"].as_array().unwrap().iter()
                .find(|player| player["seat"].as_u64() == Some(seats[index]))
                .and_then(|player| player["champ"].as_u64()).unwrap();
        }
        for (socket, champion) in sockets.iter_mut().zip(picks) {
            until_message(socket, "team draft playing phase", |message|
                message["type"] == "room"
                    && message["room"]["phase"]["name"] == "playing").await;
            socket.send(ClientMessage::Text(json!({"type":"input", "x":0.0,
                "z":0.0, "yaw":champion as f32, "pitch":1.0})
                .to_string().into())).await.unwrap();
        }
        until_message(&mut sockets[0], "everyone locked in", |message| {
            message["type"] == "snap" && message["game"]["players"].as_array().is_some_and(|players|
                seats.iter().all(|seat| players.iter().any(|player|
                    player["seat"].as_u64() == Some(*seat) && player["selected"] == true)))
        }).await;
        sockets[0].send(ClientMessage::Text(json!({"type":"crownfall_begin"})
            .to_string().into())).await.unwrap();
        let mut start_x = 0.0;
        let mut start_z = 0.0;
        for (index, socket) in sockets.iter_mut().enumerate() {
            let battle = until_message(socket, "four selected champions in combat", |message| {
                message["type"] == "snap" && message["game"]["draft"] == false
                    && message["game"]["players"].as_array().is_some_and(|players|
                        players.iter().any(|player| player["seat"].as_u64() == Some(seats[index])
                            && player["selected"] == true))
            }).await;
            let players = battle["game"]["players"].as_array().unwrap();
            let me = players.iter().find(|player|
                player["seat"].as_u64() == Some(seats[index])).unwrap();
            assert_eq!(me["team"], 0);
            assert_eq!(me["position"], index);
            if index == 0 {
                start_x = me["pet_x"].as_f64().unwrap();
                start_z = me["pet_z"].as_f64().unwrap();
            }
        }
        sockets[0].send(ClientMessage::Text(json!({"type":"arena_order","seq":1,
            "order":{"kind":"move","x":start_x + 3.0,"z":start_z}}).to_string().into())).await.unwrap();
        until_message(&mut sockets[2], "ally movement replicated", |message| {
            message["type"] == "snap" && message["game"]["players"].as_array()
                .into_iter().flatten().any(|player|
                    player["seat"].as_u64() == Some(seats[0])
                        && player["pet_x"].as_f64().is_some_and(|x| x > start_x + 0.25))
        }).await;
    }

    #[tokio::test]
    async fn native_ticket_exchange_authenticates_the_same_player_and_consumes_once() {
        let reserve = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = reserve.local_addr().unwrap().port(); drop(reserve);
        let url = format!("ws://127.0.0.1:{port}/party/ws");
        let server = PartyServer::start(PartyConfig { bind: format!("127.0.0.1:{port}").parse().unwrap(), public_url: url.clone() }).await.unwrap();
        let source = server.issue_token("native-room", "native-player", "Player", "");
        let client = reqwest::Client::new();
        let endpoint = format!("http://127.0.0.1:{port}/party/native-pass");
        let wrong = client.post(&endpoint).json(&json!({"token":source,"user_id":"different","match_id":"native-room"})).send().await.unwrap();
        assert_eq!(wrong.status(), reqwest::StatusCode::UNAUTHORIZED);
        let response = client.post(&endpoint).json(&json!({"token":source,"user_id":"native-player","match_id":"native-room"})).send().await.unwrap();
        assert_eq!(response.status(), reqwest::StatusCode::OK);
        assert_eq!(response.headers()["cache-control"], "no-store");
        let ticket: Value = response.json().await.unwrap();
        assert_eq!(ticket["user_id"], "native-player"); assert_eq!(ticket["match_id"], "native-room");
        assert_ne!(ticket["token"], source);
        let token = ticket["token"].as_str().unwrap();
        let (mut first, _) = connect_async(&url).await.unwrap();
        first.send(ClientMessage::Text(json!({"type":"hello","token":token}).to_string().into())).await.unwrap();
        let message = tokio::time::timeout(Duration::from_secs(3), first.next()).await.unwrap().unwrap().unwrap();
        let data: Value = serde_json::from_str(message.to_text().unwrap()).unwrap();
        assert_eq!(data["type"], "welcome"); assert_eq!(data["user_id"], "native-player");
        let (mut second, _) = connect_async(&url).await.unwrap();
        second.send(ClientMessage::Text(json!({"type":"hello","token":token}).to_string().into())).await.unwrap();
        let message = tokio::time::timeout(Duration::from_secs(3), second.next()).await.unwrap().unwrap().unwrap();
        let data: Value = serde_json::from_str(message.to_text().unwrap()).unwrap();
        assert_eq!(data["type"], "error"); assert_eq!(data["code"], "auth");
        let _ = first.close(None).await;
    }

    #[tokio::test]
    async fn lobby_vs_lobby_challenge_handoff_and_return_home() {
        let reserve = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = reserve.local_addr().unwrap().port();
        drop(reserve);
        let url = format!("ws://127.0.0.1:{port}/party/ws");
        let server = PartyServer::start(PartyConfig {
            bind: format!("127.0.0.1:{port}").parse().unwrap(),
            public_url: url.clone(),
        })
        .await
        .unwrap();
        let endpoint = format!("http://127.0.0.1:{port}/party/native-pass");

        let mut alice = native_player(&server, &url, &endpoint, "lobby-a", "alice", true).await;
        let mut bob = native_player(&server, &url, &endpoint, "lobby-b", "bob", true).await;

        alice
            .send(ClientMessage::Text(
                json!({"type":"challenge_create","format":"pet_crownrush"})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
        let created = until_message(&mut alice, "challenge_state active", |msg| {
            msg["type"] == "challenge_state" && msg["active"] == true
        })
        .await;
        let code = created["code"].as_str().unwrap().to_string();
        assert_eq!(code.len(), 4);
        assert_eq!(created["format"], "pet_crownrush");

        bob.send(ClientMessage::Text(
            json!({"type":"challenge_join","code":code.to_ascii_lowercase()})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();

        let alice_welcome = until_message(&mut alice, "alice vs welcome", |msg| {
            msg["type"] == "welcome"
                && msg["match_id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("vs-"))
        })
        .await;
        let bob_welcome = until_message(&mut bob, "bob vs welcome", |msg| {
            msg["type"] == "welcome"
                && msg["match_id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("vs-"))
        })
        .await;
        let vs_id = alice_welcome["match_id"].as_str().unwrap().to_string();
        assert_eq!(bob_welcome["match_id"], vs_id);

        let alice_room = until_message(&mut alice, "shared vs room for alice", |msg| {
            msg["type"] == "room"
                && msg["room"]["match_id"] == vs_id
                && msg["room"]["cross_lobby"] == true
                && msg["room"]["members"].as_array().is_some_and(|m| m.len() == 2)
        })
        .await;
        let bob_room = until_message(&mut bob, "shared vs room for bob", |msg| {
            msg["type"] == "room"
                && msg["room"]["match_id"] == vs_id
                && msg["room"]["cross_lobby"] == true
                && msg["room"]["members"].as_array().is_some_and(|m| m.len() == 2)
        })
        .await;
        assert_eq!(alice_room["room"]["minigame"], "pet_crownrush");
        assert_eq!(bob_room["room"]["minigame"], "pet_crownrush");

        let members = alice_room["room"]["members"].as_array().unwrap();
        let alice_member = members.iter().find(|m| m["user_id"] == "alice").unwrap();
        let bob_member = members.iter().find(|m| m["user_id"] == "bob").unwrap();
        assert_eq!(alice_member["team_lock"], 0);
        assert_eq!(bob_member["team_lock"], 1);

        let snap = until_message(&mut alice, "shared vs snap", |msg| {
            msg["type"] == "snap"
                && msg["game"]["game"] == "pet_crownrush"
                && msg["game"]["draft"] == true
        })
        .await;
        assert!(snap["game"]["draft_flow"]["last_call"].as_f64().is_some());

        // Late joiner to lobby-a gets routed straight into vs_id on team 0!
        let mut carol = native_player(&server, &url, &endpoint, "lobby-a", "carol", false).await;
        let carol_room = until_message(&mut carol, "carol routed to vs room", |msg| {
            msg["type"] == "room" && msg["room"]["match_id"] == vs_id
        })
        .await;
        let carol_member = carol_room["room"]["members"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["user_id"] == "carol")
            .unwrap();
        assert_eq!(carol_member["team_lock"], 0);

        // ReturnHome moves Alice back to lobby-a and Bob back to lobby-b cleanly.
        alice
            .send(ClientMessage::Text(json!({"type":"return_home"}).to_string().into()))
            .await
            .unwrap();
        bob.send(ClientMessage::Text(json!({"type":"return_home"}).to_string().into()))
            .await
            .unwrap();

        let alice_home = until_message(&mut alice, "alice back in lobby-a", |msg| {
            msg["type"] == "room"
                && msg["room"]["match_id"] == "lobby-a"
                && msg["room"]["cross_lobby"] == false
        })
        .await;
        let bob_home = until_message(&mut bob, "bob back in lobby-b", |msg| {
            msg["type"] == "room"
                && msg["room"]["match_id"] == "lobby-b"
                && msg["room"]["cross_lobby"] == false
        })
        .await;
        assert_eq!(alice_home["room"]["phase"]["name"], "lobby");
        assert_eq!(bob_home["room"]["phase"]["name"], "lobby");
    }

    #[tokio::test]
    async fn quick_matchmaking_pairs_two_lobbies_into_shared_mm_room() {
        let reserve = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = reserve.local_addr().unwrap().port();
        drop(reserve);
        let url = format!("ws://127.0.0.1:{port}/party/ws");
        let server = PartyServer::start(PartyConfig {
            bind: format!("127.0.0.1:{port}").parse().unwrap(),
            public_url: url.clone(),
        })
        .await
        .unwrap();
        server.set_queue_fill_timeout(Duration::from_millis(100));
        let endpoint = format!("http://127.0.0.1:{port}/party/native-pass");

        let mut p1 = native_player(&server, &url, &endpoint, "mm-lobby-1", "p1", true).await;
        let mut p2 = native_player(&server, &url, &endpoint, "mm-lobby-2", "p2", true).await;

        p1.send(ClientMessage::Text(
            json!({"type":"queue_join","format":"pet_crownduel","ranked":true})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        until_message(&mut p1, "p1 queue_state", |msg| {
            msg["type"] == "queue_state" && msg["active"] == true && msg["ranked"] == true
        })
        .await;

        p2.send(ClientMessage::Text(
            json!({"type":"queue_join","format":"pet_crownduel","ranked":true})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();

        let w1 = until_message(&mut p1, "p1 mm welcome", |msg| {
            msg["type"] == "welcome"
                && msg["match_id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("mm-"))
        })
        .await;
        let w2 = until_message(&mut p2, "p2 mm welcome", |msg| {
            msg["type"] == "welcome"
                && msg["match_id"]
                    .as_str()
                    .is_some_and(|id| id.starts_with("mm-"))
        })
        .await;
        let mm_id = w1["match_id"].as_str().unwrap().to_string();
        assert_eq!(w2["match_id"], mm_id);

        let r1 = until_message(&mut p1, "shared mm room", |msg| {
            msg["type"] == "room"
                && msg["room"]["match_id"] == mm_id
                && msg["room"]["cross_lobby"] == true
                && msg["room"]["ranked"] == true
                && msg["room"]["members"].as_array().is_some_and(|m| m.len() == 2)
        })
        .await;
        let members = r1["room"]["members"].as_array().unwrap();
        let m1 = members.iter().find(|m| m["user_id"] == "p1").unwrap();
        let m2 = members.iter().find(|m| m["user_id"] == "p2").unwrap();
        assert_ne!(m1["team_lock"], m2["team_lock"]);
    }

    #[tokio::test]
    async fn ranked_query_and_record_match_updates_profile_and_leaderboard() {
        let reserve = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = reserve.local_addr().unwrap().port();
        drop(reserve);
        let url = format!("ws://127.0.0.1:{port}/party/ws");
        let server = PartyServer::start(PartyConfig {
            bind: format!("127.0.0.1:{port}").parse().unwrap(),
            public_url: url.clone(),
        })
        .await
        .unwrap();
        let endpoint = format!("http://127.0.0.1:{port}/party/native-pass");

        let mut alice = native_player(&server, &url, &endpoint, "ranked-q-room", "alice", true).await;
        let mut bob = native_player(&server, &url, &endpoint, "ranked-q-room", "bob", false).await;

        // Initial connect automatically delivers default snowdrift ranked_profile.
        let init_profile = until_message(&mut alice, "alice initial ranked_profile", |msg| {
            msg["type"] == "ranked_profile" && msg["queue"] == "snowdrift"
        })
        .await;
        assert_eq!(init_profile["profile"]["mmr"], 1200);
        assert_eq!(init_profile["profile"]["label"], "Unranked");

        alice
            .send(ClientMessage::Text(
                json!({"type":"ranked_query","queue":""}).to_string().into(),
            ))
            .await
            .unwrap();
        let qp = until_message(&mut alice, "alice ranked_profile query", |msg| {
            msg["type"] == "ranked_profile" && msg["queue"] == "snowdrift"
        })
        .await;
        assert_eq!(qp["profile"]["games"], 0);
        let ql = until_message(&mut alice, "alice empty ranked_leaderboard", |msg| {
            msg["type"] == "ranked_leaderboard" && msg["queue"] == "snowdrift"
        })
        .await;
        assert!(ql["entries"].as_array().unwrap().is_empty());

        // Record a ranked match -> ratings & leaderboard update.
        let deltas = server
            .record_ranked_match(
                "mm-ranked-1",
                1,
                "snowdrift",
                0,
                &[("alice".to_string(), 0), ("bob".to_string(), 1)],
            )
            .await;
        assert_eq!(deltas.len(), 2);
        assert!(deltas[0].won);
        assert_eq!(deltas[0].mmr_after, 1224);
        assert!(!deltas[1].won);
        assert_eq!(deltas[1].mmr_after, 1176);

        bob.send(ClientMessage::Text(
            json!({"type":"ranked_query","queue":"snowdrift"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        let bp = until_message(&mut bob, "bob updated ranked_profile", |msg| {
            msg["type"] == "ranked_profile" && msg["profile"]["games"] == 1
        })
        .await;
        assert_eq!(bp["profile"]["mmr"], 1176);
        assert_eq!(bp["profile"]["losses"], 1);
        let bl = until_message(&mut bob, "bob updated ranked_leaderboard", |msg| {
            msg["type"] == "ranked_leaderboard"
                && msg["entries"].as_array().is_some_and(|e| e.len() == 2)
        })
        .await;
        let entries = bl["entries"].as_array().unwrap();
        assert_eq!(entries[0]["user_id"], "alice");
        assert_eq!(entries[0]["rank"], 1);
        assert_eq!(entries[1]["user_id"], "bob");
        assert_eq!(entries[1]["rank"], 2);
        assert_eq!(bl["me"]["user_id"], "bob");
        assert_eq!(bl["me"]["rank"], 2);
        assert_eq!(bl["scope"], "global");

        // Scoped queries: lobby & friends
        server
            .record_ranked_match(
                "mm-ranked-stranger",
                1,
                "snowdrift",
                0,
                &[("stranger".to_string(), 0), ("other".to_string(), 1)],
            )
            .await;
        server.inner.local_ranked.add_friend("bob", "stranger");

        bob.send(ClientMessage::Text(
            json!({"type":"ranked_query","queue":"snowdrift","scope":"lobby"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        let lobby_board = until_message(&mut bob, "bob lobby leaderboard", |msg| {
            msg["type"] == "ranked_leaderboard" && msg["scope"] == "lobby"
        })
        .await;
        let lobby_ids: Vec<&str> = lobby_board["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["user_id"].as_str())
            .collect();
        assert_eq!(lobby_ids, vec!["alice", "bob"]);

        bob.send(ClientMessage::Text(
            json!({"type":"ranked_query","queue":"snowdrift","scope":"friends"})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        let friends_board = until_message(&mut bob, "bob friends leaderboard", |msg| {
            msg["type"] == "ranked_leaderboard" && msg["scope"] == "friends"
        })
        .await;
        let friend_ids: Vec<&str> = friends_board["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["user_id"].as_str())
            .collect();
        assert_eq!(friend_ids, vec!["stranger", "bob"]);
    }

    #[tokio::test]
    async fn give_props_broadcasts_props_update_and_persists_lifetime_totals() {
        let reserve = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = reserve.local_addr().unwrap().port();
        drop(reserve);
        let url = format!("ws://127.0.0.1:{port}/party/ws");
        let server = PartyServer::start(PartyConfig {
            bind: format!("127.0.0.1:{port}").parse().unwrap(),
            public_url: url.clone(),
        })
        .await
        .unwrap();
        let endpoint = format!("http://127.0.0.1:{port}/party/native-pass");

        let mut alice = native_player(&server, &url, &endpoint, "props-ws-room", "alice", true).await;
        let mut bob = native_player(&server, &url, &endpoint, "props-ws-room", "bob", false).await;

        let bob_room = until_message(&mut bob, "bob room with two humans", |msg| {
            msg["type"] == "room"
                && msg["room"]["members"]
                    .as_array()
                    .is_some_and(|m| m.len() == 2)
        })
        .await;
        let bob_seat = bob_room["room"]["members"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["user_id"] == "bob")
            .unwrap()["seat"]
            .as_u64()
            .unwrap();

        alice
            .send(ClientMessage::Text(
                json!({"type":"give_props","seat":bob_seat,"kind":"clutch"})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();

        let update_bob = until_message(&mut bob, "bob receives props_update", |msg| {
            msg["type"] == "props_update" && msg["last_kind"] == "clutch"
        })
        .await;
        assert_eq!(update_bob["last_target_seat"], bob_seat);
        let bob_counts = update_bob["counts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["seat"] == bob_seat)
            .unwrap();
        assert_eq!(bob_counts["clutch"], 1);
        assert_eq!(bob_counts["total"], 1);
        assert_eq!(bob_counts["lifetime_total"], 1);

        // Self-vote returns error
        let alice_seat = bob_room["room"]["members"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["user_id"] == "alice")
            .unwrap()["seat"]
            .as_u64()
            .unwrap();
        alice
            .send(ClientMessage::Text(
                json!({"type":"give_props","seat":alice_seat,"kind":"gg"})
                    .to_string()
                    .into(),
            ))
            .await
            .unwrap();
        let err = tokio::time::timeout(Duration::from_secs(5), async {
            loop {
                let frame = alice.next().await.expect("socket closed").expect("socket error");
                let ClientMessage::Text(text) = frame else { continue };
                let msg: Value = serde_json::from_str(&text).expect("server JSON");
                if msg["type"] == "error" {
                    return msg;
                }
            }
        })
        .await
        .expect("timed out waiting for self-vote error");
        assert!(err["message"].as_str().unwrap().contains("yourself"));
        assert_eq!(server.props_summary("bob").await.total_props, 1);
    }

    #[tokio::test]
    async fn ranked_matchmaking_pairs_close_mmr_without_bot_backfill() {
        let reserve = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = reserve.local_addr().unwrap().port();
        drop(reserve);
        let url = format!("ws://127.0.0.1:{port}/party/ws");
        let server = PartyServer::start(PartyConfig {
            bind: format!("127.0.0.1:{port}").parse().unwrap(),
            public_url: url.clone(),
        })
        .await
        .unwrap();
        server.set_queue_fill_timeout(Duration::from_millis(100));
        let endpoint = format!("http://127.0.0.1:{port}/party/native-pass");

        // Boost `high-player` MMR well above 1200+150 in `snowdrift-duel`.
        for bout in 1..=10 {
            server
                .record_ranked_match(
                    "seed-high",
                    bout,
                    "snowdrift-duel",
                    0,
                    &[
                        ("high-player".to_string(), 0),
                        (format!("dummy-{bout}"), 1),
                    ],
                )
                .await;
        }
        let high_prof = server
            .ranked_profile("high-player", "High", "snowdrift-duel")
            .await;
        assert!(high_prof.mmr > 1360, "expected boosted MMR, got {}", high_prof.mmr);

        let mut high = native_player(&server, &url, &endpoint, "mm-high", "high-player", true).await;
        let mut mid1 = native_player(&server, &url, &endpoint, "mm-mid-1", "mid-1", true).await;
        let mut mid2 = native_player(&server, &url, &endpoint, "mm-mid-2", "mid-2", true).await;

        high.send(ClientMessage::Text(
            json!({"type":"queue_join","format":"pet_crownduel","ranked":true})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        until_message(&mut high, "high queued", |msg| {
            msg["type"] == "queue_state" && msg["active"] == true && msg["ranked"] == true
        })
        .await;

        // Wait past fill_timeout (100ms): ranked MUST NOT bot-backfill solo lobby.
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert!(
            server
                .inner
                .matchmaker
                .lock()
                .unwrap()
                .status_for("mm-high")
                .is_some(),
            "ranked solo lobby must stay queued without bot backfill"
        );

        // `mid-1` (1200 MMR) is >150 MMR from `high-player`, so they stay apart;
        // `mid-2` (1200 MMR) pairs immediately with `mid-1`.
        mid1.send(ClientMessage::Text(
            json!({"type":"queue_join","format":"pet_crownduel","ranked":true})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();
        until_message(&mut mid1, "mid1 queued", |msg| {
            msg["type"] == "queue_state" && msg["active"] == true
        })
        .await;

        mid2.send(ClientMessage::Text(
            json!({"type":"queue_join","format":"pet_crownduel","ranked":true})
                .to_string()
                .into(),
        ))
        .await
        .unwrap();

        let w1 = until_message(&mut mid1, "mid1 matched", |msg| {
            msg["type"] == "welcome"
                && msg["match_id"].as_str().is_some_and(|id| id.starts_with("mm-"))
        })
        .await;
        let w2 = until_message(&mut mid2, "mid2 matched", |msg| {
            msg["type"] == "welcome"
                && msg["match_id"].as_str().is_some_and(|id| id.starts_with("mm-"))
        })
        .await;
        assert_eq!(w1["match_id"], w2["match_id"]);
        assert!(
            server
                .inner
                .matchmaker
                .lock()
                .unwrap()
                .status_for("mm-high")
                .is_some(),
            "high-MMR lobby must remain queued after close-MMR pair matched"
        );
    }
}