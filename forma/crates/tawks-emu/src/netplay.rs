//! GGPO-style Rollback Netplay + Mid-Game Hot-Join (`zstd` Savestates) + Desync Self-Healing.
//!
//! Works over unreliable UDP (`UdpNetTransport`) OR WebRTC DataChannels (`ChannelNetTransport`):
//! - Local play runs solo at 60fps with zero server/network overhead.
//! - Calling `enable_online()` flips the running game into Online Mode live without restarting!
//! - When Player 2 connects mid-game, Host sends a `zstd`-compressed `core.serialize()` snapshot
//!   plus `(frame, core_sha256, rom_sha256)` so Player 2 snaps straight to the exact live frame.
//! - Every frame exchanges a compact redundant binary input packet containing the last 8 frames of
//!   local pad bitmasks (`u16`), recovering from dropped packets on the very next frame (16ms).
//! - Every 60 frames exchanges an 8-byte `blake3` state checksum; if a desync is ever detected,
//!   Host automatically pushes a fresh `zstd` snapshot to heal Player 2 seamlessly.

use crate::{EmuCore, PadState};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::net::{SocketAddr, UdpSocket};
use std::sync::mpsc;

pub const ROLLBACK_WINDOW: usize = 8;
pub const REDUNDANT_INPUTS: usize = 8;
const SYNC_CHECK_INTERVAL: u64 = 60;

const PKT_INPUT: u8 = 1;
const PKT_JOIN_REQ: u8 = 2;
const PKT_SNAPSHOT_CHUNK: u8 = 3;
const PKT_CHECKSUM: u8 = 4;
const PKT_PING: u8 = 5;
const PKT_PONG: u8 = 6;
const PKT_SPECTATOR_JOIN: u8 = 7;
const PKT_SPECTATOR_FRAME: u8 = 8;
const PKT_SWAP_PORTS: u8 = 9;
const PKT_CLAIM_P2: u8 = 10;
const PKT_SNAPSHOT_NACK: u8 = 11;
const PKT_INPUT_MULTI: u8 = 12;

const CHUNK_PAYLOAD_BYTES: usize = 1200;
const MAX_SNAPSHOT_CHUNKS_PER_TICK: usize = 16;

/// Metadata shared on a Tawks Lobby when Player 1 flips on "Online Mode" so friends can auto-fetch
/// the matching core + ROM SHA-256 and hot-join directly into P2..P4.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OnlineRoomDescriptor {
    pub core_id: String,
    pub core_sha256: String,
    pub rom_title: String,
    pub rom_sha256: String,
    pub host_addr: String,
    pub current_frame: u64,
    pub input_delay: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetRole {
    Solo,
    HostOnline,
    ClientOnline,
    SpectatorOnline,
}

#[derive(Debug, Clone, Default)]
pub struct NetplayStats {
    pub frame: u64,
    pub rollbacks: u64,
    pub desync_resyncs: u64,
    pub packets_sent: u64,
    pub packets_recv: u64,
    pub bytes_sent: u64,
    pub bytes_recv: u64,
    pub last_snapshot_raw_bytes: usize,
    pub last_snapshot_zstd_bytes: usize,
    pub peer_connected: bool,
    pub local_port: usize,
    pub local_ports: Vec<usize>,
    pub spectator_frames_rx: u64,
    pub rtt_ms: Option<f32>,
    pub state_hash_hex: String,
}

/// Abstract packet transport so the exact same rollback engine runs over:
/// - `UdpNetTransport` (direct P2P UDP / localhost 2-instance testing)
/// - `ChannelNetTransport` (in-memory or `libwebrtc` DataChannel bridge!)
pub trait NetTransport: Send {
    fn send_packet(&mut self, bytes: &[u8]);
    fn poll_packets(&mut self) -> Vec<Vec<u8>>;
    fn local_addr_label(&self) -> String;
}

/// Non-blocking direct UDP transport (supports auto-learning the joining peer's `SocketAddr`).
pub struct UdpNetTransport {
    socket: UdpSocket,
    local_addr: SocketAddr,
    peer_addr: Option<SocketAddr>,
}

impl UdpNetTransport {
    pub fn bind_host(bind_addr: &str) -> Result<Self, String> {
        let socket = UdpSocket::bind(bind_addr).map_err(|e| format!("bind udp {bind_addr}: {e}"))?;
        socket.set_nonblocking(true).map_err(|e| e.to_string())?;
        let local_addr = socket.local_addr().map_err(|e| e.to_string())?;
        Ok(Self {
            socket,
            local_addr,
            peer_addr: None,
        })
    }

    pub fn connect_client(host_addr: &str) -> Result<Self, String> {
        let peer: SocketAddr = host_addr
            .parse()
            .map_err(|e| format!("invalid host addr {host_addr}: {e}"))?;
        let bind = if peer.is_ipv6() {
            if peer.ip().is_loopback() { "[::1]:0" } else { "[::]:0" }
        } else if peer.ip().is_loopback() {
            "127.0.0.1:0"
        } else {
            "0.0.0.0:0"
        };
        let socket = UdpSocket::bind(bind).map_err(|e| format!("bind udp client: {e}"))?;
        socket.set_nonblocking(true).map_err(|e| e.to_string())?;
        let local_addr = socket.local_addr().map_err(|e| e.to_string())?;
        Ok(Self {
            socket,
            local_addr,
            peer_addr: Some(peer),
        })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }
}

impl NetTransport for UdpNetTransport {
    fn send_packet(&mut self, bytes: &[u8]) {
        if let Some(peer) = self.peer_addr {
            let _ = self.socket.send_to(bytes, peer);
        }
    }

    fn poll_packets(&mut self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let mut buf = [0u8; 2048];
        while let Ok((n, from)) = self.socket.recv_from(&mut buf) {
            if self.peer_addr.is_none() || (n > 0 && buf[0] == PKT_JOIN_REQ) {
                self.peer_addr = Some(from);
            }
            if n > 0 {
                out.push(buf[..n].to_vec());
            }
        }
        out
    }

    fn local_addr_label(&self) -> String {
        self.local_addr.to_string()
    }
}

/// Channel-backed transport — connects `RollbackSession` straight to `libwebrtc` DataChannels
/// OR pairs two local instances in memory with optional simulated latency / packet drop!
pub struct ChannelNetTransport {
    tx: mpsc::Sender<Vec<u8>>,
    rx: mpsc::Receiver<Vec<u8>>,
    label: String,
}

impl ChannelNetTransport {
    pub fn pair(label_a: &str, label_b: &str) -> (Self, Self) {
        let (tx_a, rx_b) = mpsc::channel();
        let (tx_b, rx_a) = mpsc::channel();
        (
            Self {
                tx: tx_a,
                rx: rx_a,
                label: label_a.into(),
            },
            Self {
                tx: tx_b,
                rx: rx_b,
                label: label_b.into(),
            },
        )
    }

    pub fn from_channels(
        tx: mpsc::Sender<Vec<u8>>,
        rx: mpsc::Receiver<Vec<u8>>,
        label: impl Into<String>,
    ) -> Self {
        Self {
            tx,
            rx,
            label: label.into(),
        }
    }
}

impl NetTransport for ChannelNetTransport {
    fn send_packet(&mut self, bytes: &[u8]) {
        let _ = self.tx.send(bytes.to_vec());
    }

    fn poll_packets(&mut self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        while let Ok(pkt) = self.rx.try_recv() {
            out.push(pkt);
        }
        out
    }

    fn local_addr_label(&self) -> String {
        self.label.clone()
    }
}

struct SnapshotAssembly {
    snap_id: u32,
    frame: u64,
    chunks: Vec<Option<Vec<u8>>>,
}

pub struct RollbackSession<C: EmuCore> {
    pub core: C,
    role: NetRole,
    local_port: usize,  // 0 for Host (P1), 1 for Client (P2)
    remote_port: usize, // 1 for Host, 0 for Client
    input_delay: u32,
    frame: u64,
    transport: Option<Box<dyn NetTransport>>,
    // Input histories indexed by frame
    local_inputs: HashMap<u64, PadState>,
    remote_inputs: HashMap<u64, PadState>,
    predicted_remote: HashMap<u64, PadState>,
    last_known_remote: PadState,
    // Multi-controller per-instance histories (up to 4 simultaneous ports P1..P4)
    local_multi_inputs: HashMap<u64, [PadState; 4]>,
    remote_multi_inputs: HashMap<u64, [PadState; 4]>,
    predicted_remote_multi: HashMap<u64, [PadState; 4]>,
    last_known_remote_multi: [PadState; 4],
    remote_port_mask: u8,
    active_local_ports: Vec<usize>,
    // Ringbuffer of serialized savestates BEFORE stepping `frame`
    state_ring: HashMap<u64, Vec<u8>>,
    // Hot-join snapshot chunk reassembly & paced sending
    next_snap_id: u32,
    hot_join_wait_ticks: u32,
    pending_snapshot_chunks: VecDeque<Vec<u8>>,
    last_snapshot_id: u32,
    last_snapshot_chunks: Vec<Vec<u8>>,
    spectator_stream_active: bool,
    spectator_queue: HashMap<u64, [PadState; 2]>,
    last_step_pads: [PadState; 4],
    assembling: Option<SnapshotAssembly>,
    awaiting_hot_join: bool,
    last_remote_frame: Option<u64>,
    // Desync check history: frame -> 8-byte blake3 prefix
    state_hashes: HashMap<u64, [u8; 8]>,
    pub stats: NetplayStats,
}

impl<C: EmuCore> RollbackSession<C> {
    pub fn new_solo(core: C) -> Self {
        Self {
            core,
            role: NetRole::Solo,
            local_port: 0,
            remote_port: 1,
            input_delay: 1,
            frame: 0,
            transport: None,
            local_inputs: HashMap::new(),
            remote_inputs: HashMap::new(),
            predicted_remote: HashMap::new(),
            last_known_remote: PadState::default(),
            local_multi_inputs: HashMap::new(),
            remote_multi_inputs: HashMap::new(),
            predicted_remote_multi: HashMap::new(),
            last_known_remote_multi: [PadState::default(); 4],
            remote_port_mask: 0,
            active_local_ports: vec![0],
            state_ring: HashMap::new(),
            next_snap_id: 1,
            hot_join_wait_ticks: 0,
            pending_snapshot_chunks: VecDeque::new(),
            last_snapshot_id: 0,
            last_snapshot_chunks: Vec::new(),
            spectator_stream_active: false,
            spectator_queue: HashMap::new(),
            last_step_pads: [PadState::default(); 4],
            assembling: None,
            awaiting_hot_join: false,
            last_remote_frame: None,
            state_hashes: HashMap::new(),
            stats: NetplayStats::default(),
        }
    }

    /// Positive means local simulation is ahead of the remote peer by this many frames.
    pub fn frame_advantage(&self) -> i64 {
        match self.last_remote_frame {
            Some(rf) => self.frame as i64 - rf as i64,
            None => 0,
        }
    }

    pub fn last_step_pads(&self) -> [PadState; 4] {
        self.last_step_pads
    }

    pub fn local_port(&self) -> usize {
        self.local_port
    }

    pub fn role(&self) -> NetRole {
        self.role
    }

    pub fn frame(&self) -> u64 {
        self.frame
    }

    pub fn is_waiting_for_hot_join(&self) -> bool {
        self.awaiting_hot_join
    }

    pub fn has_remote_input(&self) -> bool {
        self.last_remote_frame.is_some()
    }

    /// Flips an active solo game into Online Host Mode live (without restarting the ROM!).
    pub fn enable_online_with_transport(
        &mut self,
        transport: Box<dyn NetTransport>,
        input_delay: u32,
    ) -> OnlineRoomDescriptor {
        let host_addr = transport.local_addr_label();
        self.role = NetRole::HostOnline;
        self.local_port = 0;
        self.remote_port = 1;
        self.input_delay = input_delay.min(4);
        self.transport = Some(transport);
        self.awaiting_hot_join = false;
        self.pending_snapshot_chunks.clear();
        self.last_remote_frame = None;
        self.stats.peer_connected = false;
        OnlineRoomDescriptor {
            core_id: self.core.core_id().into(),
            core_sha256: self.core.core_sha256().into(),
            rom_title: self.core.rom_title().into(),
            rom_sha256: self.core.rom_sha256().into(),
            host_addr,
            current_frame: self.frame,
            input_delay: self.input_delay,
        }
    }

    /// Convenience helper: binds a real UDP socket and enables Online Host Mode live.
    pub fn enable_online_udp(
        &mut self,
        bind_addr: &str,
        input_delay: u32,
    ) -> Result<OnlineRoomDescriptor, String> {
        let tr = UdpNetTransport::bind_host(bind_addr)?;
        Ok(self.enable_online_with_transport(Box::new(tr), input_delay))
    }

    /// Joins an active Online Host mid-game as Player 2 (`local_port = 1`) and requests a
    /// `zstd`-compressed savestate snapshot for instant hot-join!
    pub fn join_online_with_transport(
        &mut self,
        transport: Box<dyn NetTransport>,
        input_delay: u32,
    ) {
        self.role = NetRole::ClientOnline;
        self.local_port = 1;
        self.remote_port = 0;
        self.input_delay = input_delay.min(4);
        self.transport = Some(transport);
        self.awaiting_hot_join = true;
        self.hot_join_wait_ticks = 0;
        self.pending_snapshot_chunks.clear();
        self.last_remote_frame = None;
        self.stats.peer_connected = false;
        self.local_inputs.clear();
        self.remote_inputs.clear();
        self.predicted_remote.clear();
        self.state_ring.clear();
        self.send_join_request();
    }

    pub fn join_online_udp(&mut self, host_addr: &str, input_delay: u32) -> Result<(), String> {
        let tr = UdpNetTransport::connect_client(host_addr)?;
        self.join_online_with_transport(Box::new(tr), input_delay);
        Ok(())
    }

    /// Joins an active Online Host as a zero-video Spectator (receives `zstd` savestate +
    /// ~780 B/s input-stream frames and renders natively at 60fps locally!).
    pub fn join_as_spectator_with_transport(&mut self, transport: Box<dyn NetTransport>) {
        self.role = NetRole::SpectatorOnline;
        self.local_port = 1;
        self.remote_port = 0;
        self.transport = Some(transport);
        self.awaiting_hot_join = true;
        self.spectator_queue.clear();
        self.stats.peer_connected = false;
        self.send_spectator_join_request();
    }

    pub fn join_as_spectator_udp(&mut self, host_addr: &str) -> Result<(), String> {
        let tr = UdpNetTransport::connect_client(host_addr)?;
        self.join_as_spectator_with_transport(Box::new(tr));
        Ok(())
    }

    /// Host-initiated live **Pass-the-Controller / Swap P1 <-> P2** without restarting!
    pub fn swap_ports(&mut self) {
        if self.role != NetRole::HostOnline {
            return;
        }
        std::mem::swap(&mut self.local_port, &mut self.remote_port);
        self.stats.local_port = self.local_port;
        let pkt = [PKT_SWAP_PORTS, self.local_port as u8, self.remote_port as u8];
        self.send_raw(&pkt);
    }

    /// Spectator-initiated live **Take P2 Controller** (promotes Spectator -> ClientOnline P2!).
    pub fn request_take_p2(&mut self) {
        if self.role != NetRole::SpectatorOnline {
            return;
        }
        self.send_raw(&[PKT_CLAIM_P2]);
        self.role = NetRole::ClientOnline;
        self.local_port = 1;
        self.remote_port = 0;
        self.stats.local_port = 1;
        self.spectator_queue.clear();
    }

    pub fn disable_online(&mut self) {
        self.role = NetRole::Solo;
        self.local_port = 0;
        self.remote_port = 1;
        self.stats.local_port = 0;
        self.transport = None;
        self.awaiting_hot_join = false;
        self.pending_snapshot_chunks.clear();
        self.last_remote_frame = None;
        self.spectator_stream_active = false;
        self.spectator_queue.clear();
        self.stats.peer_connected = false;
    }

    fn send_raw(&mut self, pkt: &[u8]) {
        if let Some(tr) = self.transport.as_mut() {
            tr.send_packet(pkt);
            self.stats.packets_sent += 1;
            self.stats.bytes_sent += pkt.len() as u64;
        }
    }

    fn send_join_request(&mut self) {
        // [PKT_JOIN_REQ, core_id_len, rom_sha_len, core_id..., rom_sha...]
        // Send normalized `core_id` (e.g. "snes9x_libretro") instead of OS-specific binary SHA-256
        // so macOS (.dylib), Windows (.dll), and Linux (.so) peers connect seamlessly!
        let cid = self.core.core_id().as_bytes();
        let rs = self.core.rom_sha256().as_bytes();
        let mut pkt = Vec::with_capacity(3 + cid.len() + rs.len());
        pkt.push(PKT_JOIN_REQ);
        pkt.push(cid.len().min(255) as u8);
        pkt.push(rs.len().min(255) as u8);
        pkt.extend_from_slice(&cid[..cid.len().min(255)]);
        pkt.extend_from_slice(&rs[..rs.len().min(255)]);
        self.send_raw(&pkt);
    }

    fn send_spectator_join_request(&mut self) {
        let cid = self.core.core_id().as_bytes();
        let rs = self.core.rom_sha256().as_bytes();
        let mut pkt = Vec::with_capacity(3 + cid.len() + rs.len());
        pkt.push(PKT_SPECTATOR_JOIN);
        pkt.push(cid.len().min(255) as u8);
        pkt.push(rs.len().min(255) as u8);
        pkt.extend_from_slice(&cid[..cid.len().min(255)]);
        pkt.extend_from_slice(&rs[..rs.len().min(255)]);
        self.send_raw(&pkt);
    }

    fn send_spectator_frame(&mut self, frame: u64, p1: PadState, p2: PadState) {
        // [PKT_SPECTATOR_FRAME, frame:u64, p1:u16, p2:u16] = 13 bytes!
        let mut pkt = [0u8; 13];
        pkt[0] = PKT_SPECTATOR_FRAME;
        pkt[1..9].copy_from_slice(&frame.to_le_bytes());
        pkt[9..11].copy_from_slice(&p1.0.to_le_bytes());
        pkt[11..13].copy_from_slice(&p2.0.to_le_bytes());
        self.send_raw(&pkt);
    }

    fn send_hot_join_snapshot(&mut self) {
        let raw = self.core.serialize();
        if raw.is_empty() {
            return;
        }
        let compressed = zstd::bulk::compress(&raw, 1).unwrap_or_else(|_| raw.clone());
        self.stats.last_snapshot_raw_bytes = raw.len();
        self.stats.last_snapshot_zstd_bytes = compressed.len();

        self.pending_snapshot_chunks.clear();
        let snap_id = self.next_snap_id;
        self.next_snap_id = self.next_snap_id.wrapping_add(1);
        let chunks: Vec<&[u8]> = compressed.chunks(CHUNK_PAYLOAD_BYTES).collect();
        let total = chunks.len().max(1) as u16;
        self.last_snapshot_id = snap_id;
        self.last_snapshot_chunks.clear();
        self.last_snapshot_chunks.reserve(chunks.len());
        for (idx, chunk) in chunks.iter().enumerate() {
            // [PKT_SNAPSHOT_CHUNK, snap_id:u32, frame:u64, total:u16, idx:u16, payload...]
            let mut pkt = Vec::with_capacity(17 + chunk.len());
            pkt.push(PKT_SNAPSHOT_CHUNK);
            pkt.extend_from_slice(&snap_id.to_le_bytes());
            pkt.extend_from_slice(&self.frame.to_le_bytes());
            pkt.extend_from_slice(&total.to_le_bytes());
            pkt.extend_from_slice(&(idx as u16).to_le_bytes());
            pkt.extend_from_slice(chunk);
            self.last_snapshot_chunks.push(pkt.clone());
            self.pending_snapshot_chunks.push_back(pkt);
        }
        self.drain_snapshot_chunks();
    }

    fn send_snapshot_nack(&mut self) {
        let Some(asm) = self.assembling.as_ref() else {
            return;
        };
        let missing: Vec<u16> = asm
            .chunks
            .iter()
            .enumerate()
            .filter_map(|(i, c)| if c.is_none() { Some(i as u16) } else { None })
            .take(64)
            .collect();
        if missing.is_empty() {
            return;
        }
        let mut pkt = Vec::with_capacity(6 + missing.len() * 2);
        pkt.push(PKT_SNAPSHOT_NACK);
        pkt.extend_from_slice(&asm.snap_id.to_le_bytes());
        pkt.push(missing.len() as u8);
        for idx in missing {
            pkt.extend_from_slice(&idx.to_le_bytes());
        }
        self.send_raw(&pkt);
    }

    fn drain_snapshot_chunks(&mut self) {
        for _ in 0..MAX_SNAPSHOT_CHUNKS_PER_TICK {
            let Some(pkt) = self.pending_snapshot_chunks.pop_front() else {
                break;
            };
            self.send_raw(&pkt);
        }
    }

    fn send_redundant_inputs(&mut self, latest_frame: u64) {
        // [PKT_INPUT, latest_frame:u64, count:u8, (pad_u16 * count)]
        let mut pkt = Vec::with_capacity(10 + REDUNDANT_INPUTS * 2);
        pkt.push(PKT_INPUT);
        pkt.extend_from_slice(&latest_frame.to_le_bytes());
        let count = REDUNDANT_INPUTS.min((latest_frame + 1) as usize);
        pkt.push(count as u8);
        for i in 0..count {
            let f = latest_frame - i as u64;
            let pad = self.local_inputs.get(&f).copied().unwrap_or_default();
            pkt.extend_from_slice(&pad.0.to_le_bytes());
        }
        self.send_raw(&pkt);

        if self.active_local_ports.len() > 1 {
            let mut port_mask = 0u8;
            for &p in &self.active_local_ports {
                if p < 4 {
                    port_mask |= 1u8 << p;
                }
            }
            let n_ports = port_mask.count_ones() as usize;
            let mut mpkt = Vec::with_capacity(11 + count * n_ports * 2);
            mpkt.push(PKT_INPUT_MULTI);
            mpkt.extend_from_slice(&latest_frame.to_le_bytes());
            mpkt.push(port_mask);
            mpkt.push(count as u8);
            for i in 0..count {
                let f = latest_frame - i as u64;
                let frame_pads = self
                    .local_multi_inputs
                    .get(&f)
                    .copied()
                    .unwrap_or_default();
                for p in 0..4 {
                    if (port_mask & (1u8 << p)) != 0 {
                        mpkt.extend_from_slice(&frame_pads[p].0.to_le_bytes());
                    }
                }
            }
            self.send_raw(&mpkt);
        }
    }

    fn compute_local_ports(&self, local_count: usize) -> Vec<usize> {
        let want = local_count.clamp(1, 4);
        if self.role == NetRole::Solo {
            return (0..want).collect();
        }
        let mut out = vec![self.local_port.min(3)];
        let remote_claimed = if self.stats.peer_connected {
            (1u8 << self.remote_port.min(3)) | self.remote_port_mask
        } else {
            0
        };
        for p in 0..4 {
            if out.len() >= want {
                break;
            }
            if !out.contains(&p) && (remote_claimed & (1u8 << p)) == 0 {
                out.push(p);
            }
        }
        out
    }

    pub fn local_ports(&self) -> &[usize] {
        &self.active_local_ports
    }

    fn send_checksum(&mut self, frame: u64, hash: [u8; 8]) {
        let mut pkt = [0u8; 17];
        pkt[0] = PKT_CHECKSUM;
        pkt[1..9].copy_from_slice(&frame.to_le_bytes());
        pkt[9..17].copy_from_slice(&hash);
        self.send_raw(&pkt);
    }

    fn compute_state_hash(&self) -> [u8; 8] {
        let ser = self.core.serialize();
        let digest = blake3::hash(&ser);
        let mut out = [0u8; 8];
        out.copy_from_slice(&digest.as_bytes()[..8]);
        out
    }

    /// Processes all pending network packets and returns the earliest frame needing rollback.
    fn poll_network(&mut self) -> Option<u64> {
        let packets = match self.transport.as_mut() {
            Some(tr) => tr.poll_packets(),
            None => return None,
        };
        let mut earliest_mispredict: Option<u64> = None;

        for pkt in packets {
            self.stats.packets_recv += 1;
            self.stats.bytes_recv += pkt.len() as u64;
            let Some(&kind) = pkt.first() else { continue; };

            match kind {
                PKT_JOIN_REQ if self.role == NetRole::HostOnline => {
                    // Verify matching core identity (cross-OS compatible!) & ROM SHA-256 before
                    // sending mid-game savestate. Don't abort an in-flight chunk stream.
                    if pkt.len() >= 3 {
                        let cl = pkt[1] as usize;
                        let rl = pkt[2] as usize;
                        if pkt.len() >= 3 + cl + rl {
                            let ctag = std::str::from_utf8(&pkt[3..3 + cl]).unwrap_or("");
                            let rsha = std::str::from_utf8(&pkt[3 + cl..3 + cl + rl]).unwrap_or("");
                            let core_ok =
                                ctag == self.core.core_id() || ctag == self.core.core_sha256();
                            if core_ok && rsha == self.core.rom_sha256() {
                                self.stats.peer_connected = true;
                                self.spectator_stream_active = false;
                                if self.pending_snapshot_chunks.is_empty() {
                                    self.send_hot_join_snapshot();
                                }
                            }
                        }
                    }
                }
                PKT_SPECTATOR_JOIN if self.role == NetRole::HostOnline => {
                    if pkt.len() >= 3 {
                        let cl = pkt[1] as usize;
                        let rl = pkt[2] as usize;
                        if pkt.len() >= 3 + cl + rl {
                            let ctag = std::str::from_utf8(&pkt[3..3 + cl]).unwrap_or("");
                            let rsha = std::str::from_utf8(&pkt[3 + cl..3 + cl + rl]).unwrap_or("");
                            let core_ok =
                                ctag == self.core.core_id() || ctag == self.core.core_sha256();
                            if core_ok && rsha == self.core.rom_sha256() {
                                self.stats.peer_connected = true;
                                self.spectator_stream_active = true;
                                if self.pending_snapshot_chunks.is_empty() {
                                    self.send_hot_join_snapshot();
                                }
                            }
                        }
                    }
                }
                PKT_CLAIM_P2 if self.role == NetRole::HostOnline => {
                    // Promote spectator -> active P2 rollback player & send fresh sync snapshot
                    self.spectator_stream_active = false;
                    self.stats.peer_connected = true;
                    self.send_hot_join_snapshot();
                }
                PKT_SNAPSHOT_NACK if self.role == NetRole::HostOnline && pkt.len() >= 6 => {
                    let snap_id = u32::from_le_bytes(pkt[1..5].try_into().unwrap());
                    let count = pkt[5] as usize;
                    if snap_id == self.last_snapshot_id {
                        for i in 0..count {
                            let off = 6 + i * 2;
                            if off + 2 > pkt.len() {
                                break;
                            }
                            let idx = u16::from_le_bytes([pkt[off], pkt[off + 1]]) as usize;
                            if let Some(chunk_pkt) = self.last_snapshot_chunks.get(idx) {
                                self.pending_snapshot_chunks.push_back(chunk_pkt.clone());
                            }
                        }
                        self.drain_snapshot_chunks();
                    }
                }
                PKT_SWAP_PORTS if self.role == NetRole::ClientOnline && pkt.len() >= 3 => {
                    let host_port = (pkt[1] as usize).min(1);
                    let peer_port = (pkt[2] as usize).min(1);
                    self.local_port = peer_port;
                    self.remote_port = host_port;
                    self.stats.local_port = self.local_port;
                }
                PKT_SPECTATOR_FRAME if self.role == NetRole::SpectatorOnline && pkt.len() >= 13 => {
                    let f = u64::from_le_bytes(pkt[1..9].try_into().unwrap());
                    let p1 = PadState(u16::from_le_bytes([pkt[9], pkt[10]]));
                    let p2 = PadState(u16::from_le_bytes([pkt[11], pkt[12]]));
                    self.spectator_queue.insert(f, [p1, p2]);
                    self.stats.spectator_frames_rx += 1;
                    self.stats.peer_connected = true;
                }
                PKT_SNAPSHOT_CHUNK
                    if matches!(self.role, NetRole::ClientOnline | NetRole::SpectatorOnline) =>
                {
                    if pkt.len() < 17 {
                        continue;
                    }
                    let snap_id = u32::from_le_bytes(pkt[1..5].try_into().unwrap());
                    let snap_frame = u64::from_le_bytes(pkt[5..13].try_into().unwrap());
                    let total = u16::from_le_bytes(pkt[13..15].try_into().unwrap()) as usize;
                    let idx = u16::from_le_bytes(pkt[15..17].try_into().unwrap()) as usize;
                    if total == 0 || idx >= total {
                        continue;
                    }
                    let replace = self
                        .assembling
                        .as_ref()
                        .is_none_or(|a| a.snap_id != snap_id);
                    if replace {
                        self.assembling = Some(SnapshotAssembly {
                            snap_id,
                            frame: snap_frame,
                            chunks: vec![None; total],
                        });
                    }
                    let ready = if let Some(asm) = self.assembling.as_mut() {
                        asm.chunks[idx] = Some(pkt[17..].to_vec());
                        self.hot_join_wait_ticks = 0;
                        asm.chunks.iter().all(|c| c.is_some())
                    } else {
                        false
                    };
                    if ready {
                        let asm = self.assembling.take().unwrap();
                        let mut compressed = Vec::new();
                        for c in asm.chunks.into_iter().flatten() {
                            compressed.extend_from_slice(&c);
                        }
                        let raw = zstd::bulk::decompress(&compressed, 32 * 1024 * 1024)
                            .unwrap_or(compressed.clone());
                        self.stats.last_snapshot_zstd_bytes = compressed.len();
                        self.stats.last_snapshot_raw_bytes = raw.len();
                        let mut unser_ok = self.core.unserialize(&raw);
                        if !unser_ok {
                            // Some libretro cores (e.g. mupen64plus_next) lazily start their
                            // internal EmuThread on the very first `retro_run()`; step 1 silent
                            // frame and retry `unserialize`!
                            self.core.step(&[PadState::default(); 4], false);
                            unser_ok = self.core.unserialize(&raw);
                        }
                        if unser_ok {
                            self.frame = asm.frame;
                            self.awaiting_hot_join = false;
                            self.hot_join_wait_ticks = 0;
                            self.last_remote_frame = Some(asm.frame);
                            self.stats.peer_connected = true;
                            self.last_known_remote = PadState::default();
                            self.last_known_remote_multi = [PadState::default(); 4];
                            self.remote_port_mask = 0;
                            self.state_ring.clear();
                            self.local_inputs.clear();
                            self.remote_inputs.clear();
                            self.predicted_remote.clear();
                            self.local_multi_inputs.clear();
                            self.remote_multi_inputs.clear();
                            self.predicted_remote_multi.clear();
                            self.state_hashes.clear();
                            // Re-render current frame image so framebuffer matches restored state
                            let mut pads = [PadState::default(); 4];
                            pads[self.local_port] = PadState::default();
                            self.core.step(&pads, true);
                            self.core.unserialize(&raw);
                        }
                    }
                }
                PKT_INPUT if self.role != NetRole::Solo && !self.awaiting_hot_join => {
                    if pkt.len() < 10 {
                        continue;
                    }
                    let latest = u64::from_le_bytes(pkt[1..9].try_into().unwrap());
                    let count = pkt[9] as usize;
                    self.stats.peer_connected = true;
                    let remote_now = latest.saturating_sub(self.input_delay as u64);
                    self.last_remote_frame = Some(
                        self.last_remote_frame
                            .map_or(remote_now, |prev| prev.max(remote_now)),
                    );
                    for i in 0..count {
                        let off = 10 + i * 2;
                        if off + 2 > pkt.len() || latest < i as u64 {
                            break;
                        }
                        let f = latest - i as u64;
                        let pad = PadState(u16::from_le_bytes([pkt[off], pkt[off + 1]]));
                        let is_new = self.remote_inputs.insert(f, pad).is_none();
                        if f >= self.frame.saturating_sub(1) {
                            self.last_known_remote = pad;
                        }
                        if is_new && f < self.frame {
                            if let Some(&pred) = self.predicted_remote.get(&f) {
                                if pred != pad {
                                    earliest_mispredict = Some(
                                        earliest_mispredict.map_or(f, |cur| cur.min(f)),
                                    );
                                }
                            }
                        }
                    }
                }
                PKT_INPUT_MULTI if self.role != NetRole::Solo && !self.awaiting_hot_join => {
                    if pkt.len() < 11 {
                        continue;
                    }
                    let latest = u64::from_le_bytes(pkt[1..9].try_into().unwrap());
                    let port_mask = pkt[9] & 0x0f;
                    let count = pkt[10] as usize;
                    let n_ports = port_mask.count_ones() as usize;
                    if n_ports == 0 {
                        continue;
                    }
                    self.stats.peer_connected = true;
                    self.remote_port_mask = port_mask;
                    let remote_now = latest.saturating_sub(self.input_delay as u64);
                    self.last_remote_frame = Some(
                        self.last_remote_frame
                            .map_or(remote_now, |prev| prev.max(remote_now)),
                    );
                    let stride = n_ports * 2;
                    for i in 0..count {
                        let base = 11 + i * stride;
                        if base + stride > pkt.len() || latest < i as u64 {
                            break;
                        }
                        let f = latest - i as u64;
                        let mut frame_pads = self
                            .remote_multi_inputs
                            .get(&f)
                            .copied()
                            .unwrap_or_default();
                        let had_prev = self.remote_multi_inputs.contains_key(&f);
                        let mut off = base;
                        for p in 0..4 {
                            if (port_mask & (1u8 << p)) != 0 {
                                let pad = PadState(u16::from_le_bytes([pkt[off], pkt[off + 1]]));
                                frame_pads[p] = pad;
                                if f >= self.frame.saturating_sub(1) {
                                    self.last_known_remote_multi[p] = pad;
                                }
                                if p == self.remote_port {
                                    self.remote_inputs.insert(f, pad);
                                    if f >= self.frame.saturating_sub(1) {
                                        self.last_known_remote = pad;
                                    }
                                }
                                off += 2;
                            }
                        }
                        self.remote_multi_inputs.insert(f, frame_pads);
                        if !had_prev && f < self.frame {
                            if let Some(&pred) = self.predicted_remote_multi.get(&f) {
                                let mut mismatch = false;
                                for p in 0..4 {
                                    if (port_mask & (1u8 << p)) != 0 && pred[p] != frame_pads[p] {
                                        mismatch = true;
                                        break;
                                    }
                                }
                                if mismatch {
                                    earliest_mispredict = Some(
                                        earliest_mispredict.map_or(f, |cur| cur.min(f)),
                                    );
                                }
                            }
                        }
                    }
                }
                PKT_CHECKSUM if self.role == NetRole::HostOnline && pkt.len() >= 17 => {
                    let f = u64::from_le_bytes(pkt[1..9].try_into().unwrap());
                    let remote_hash: [u8; 8] = pkt[9..17].try_into().unwrap();
                    if let Some(&local_hash) = self.state_hashes.get(&f) {
                        if local_hash != remote_hash {
                            self.stats.desync_resyncs += 1;
                            self.send_hot_join_snapshot();
                        }
                    }
                }
                PKT_PING if pkt.len() >= 9 => {
                    let mut pong = [0u8; 9];
                    pong[0] = PKT_PONG;
                    pong[1..9].copy_from_slice(&pkt[1..9]);
                    self.send_raw(&pong);
                }
                PKT_PONG if pkt.len() >= 9 => {
                    let sent_ms = u64::from_le_bytes(pkt[1..9].try_into().unwrap());
                    let now_ms = self.frame * 16;
                    self.stats.rtt_ms = Some(now_ms.saturating_sub(sent_ms) as f32);
                }
                _ => {}
            }
        }
        earliest_mispredict
    }

    fn rollback_and_resimulate(&mut self, from_frame: u64) {
        let Some(saved) = self.state_ring.get(&from_frame).cloned() else {
            return;
        };
        if !self.core.unserialize(&saved) {
            return;
        }
        self.stats.rollbacks += 1;
        let target = self.frame;
        for f in from_frame..target {
            // Re-save intermediate ring states with corrected inputs
            self.state_ring.insert(f, self.core.serialize());
            let mut pads = [PadState::default(); 4];
            let local_frame = self.local_multi_inputs.get(&f).copied();
            if let Some(lf) = local_frame {
                for &p in &self.active_local_ports {
                    if p < 4 {
                        pads[p] = lf[p];
                    }
                }
            } else {
                pads[self.local_port] = self.local_inputs.get(&f).copied().unwrap_or_default();
            }
            if self.remote_port_mask != 0 {
                let r_frame = match self.remote_multi_inputs.get(&f).copied() {
                    Some(rf) => rf,
                    None => {
                        self.predicted_remote_multi.insert(f, self.last_known_remote_multi);
                        self.last_known_remote_multi
                    }
                };
                for p in 0..4 {
                    if (self.remote_port_mask & (1u8 << p)) != 0 {
                        pads[p] = r_frame[p];
                    }
                }
            } else {
                let remote = match self.remote_inputs.get(&f).copied() {
                    Some(r) => r,
                    None => {
                        self.predicted_remote.insert(f, self.last_known_remote);
                        self.last_known_remote
                    }
                };
                pads[self.remote_port] = remote;
            }
            // Fast silent re-simulation (`render = false`) except on final catch-up frame
            let is_last = f + 1 == target;
            self.core.step(&pads, is_last);
        }
    }

    /// Drains pending packets and applies any rollback without advancing a new frame.
    pub fn poll_and_rollback(&mut self) {
        if let Some(rewind_to) = self.poll_network() {
            if self.frame.saturating_sub(rewind_to) <= ROLLBACK_WINDOW as u64 {
                self.rollback_and_resimulate(rewind_to);
            }
        }
    }

    /// Advances the emulator by 1 frame (60 Hz) with up to 2 local controllers.
    pub fn tick(&mut self, local_pad: PadState, second_local_pad: PadState) {
        let count = if self.role == NetRole::Solo { 2 } else { 1 };
        self.tick_pads(
            [local_pad, second_local_pad, PadState::default(), PadState::default()],
            count,
        );
    }

    /// Advances the emulator by 1 frame (60 Hz) with up to 4 simultaneous local controllers from
    /// the same instance — works in both local couch co-op (`Solo`) and Online GGPO Rollback!
    pub fn tick_pads(&mut self, local_pads: [PadState; 4], local_count: usize) {
        // Poll incoming network packets first
        let mispredict_frame = self.poll_network();

        if self.awaiting_hot_join {
            // If partially assembled snapshot stalled (e.g. dropped UDP chunk), NACK only the
            // missing chunks every ~12 ticks (~200ms); otherwise re-request join every ~120 ticks.
            self.hot_join_wait_ticks = self.hot_join_wait_ticks.wrapping_add(1);
            if self.assembling.is_some() && self.hot_join_wait_ticks % 12 == 0 {
                self.send_snapshot_nack();
            } else if self.assembling.is_none() && self.hot_join_wait_ticks % 60 == 0 {
                if self.role == NetRole::SpectatorOnline {
                    self.send_spectator_join_request();
                } else {
                    self.send_join_request();
                }
            } else if self.hot_join_wait_ticks >= 300 {
                self.assembling = None;
                self.hot_join_wait_ticks = 0;
                if self.role == NetRole::SpectatorOnline {
                    self.send_spectator_join_request();
                } else {
                    self.send_join_request();
                }
            }
            return;
        }

        // Spectator mode: replay Host's confirmed 13-byte input stream frames natively at 60fps!
        if self.role == NetRole::SpectatorOnline {
            let mut stepped = false;
            for _ in 0..4 {
                if let Some([p1, p2]) = self.spectator_queue.remove(&self.frame) {
                    let pads = [p1, p2, PadState::default(), PadState::default()];
                    self.last_step_pads = pads;
                    let is_last = !self.spectator_queue.contains_key(&(self.frame + 1));
                    self.core.step(&pads, is_last);
                    self.frame += 1;
                    self.stats.frame = self.frame;
                    stepped = true;
                } else {
                    break;
                }
            }
            if stepped && self.frame % SYNC_CHECK_INTERVAL == 0 {
                let h = self.compute_state_hash();
                self.stats.state_hash_hex = h.iter().map(|b| format!("{b:02x}")).collect();
            }
            return;
        }

        if !self.pending_snapshot_chunks.is_empty() {
            self.drain_snapshot_chunks();
        }

        if let Some(rewind_to) = mispredict_frame {
            if self.frame.saturating_sub(rewind_to) <= ROLLBACK_WINDOW as u64 {
                self.rollback_and_resimulate(rewind_to);
            }
        }

        // Resolve active local ports (1..=4 controllers on this instance)
        self.active_local_ports = self.compute_local_ports(local_count);

        // Schedule local inputs at `frame + input_delay`
        let target_frame = self.frame + self.input_delay as u64;
        self.local_inputs.insert(target_frame, local_pads[0]);
        let mut scheduled_multi = [PadState::default(); 4];
        for (slot_i, &port) in self.active_local_ports.iter().enumerate() {
            if port < 4 && slot_i < 4 {
                scheduled_multi[port] = local_pads[slot_i];
            }
        }
        self.local_multi_inputs.insert(target_frame, scheduled_multi);

        if self.role != NetRole::Solo {
            self.send_redundant_inputs(target_frame);
            // Save pre-step savestate into the 8-frame rollback ringbuffer when a peer is connected
            // (skip per-frame serialization for >4 MB cores like N64/PS1 so we don't copy 1 GB/s).
            if self.stats.peer_connected && self.stats.last_snapshot_raw_bytes <= 4 * 1024 * 1024 {
                let st = self.core.serialize();
                if st.len() <= 4 * 1024 * 1024 {
                    self.state_ring.insert(self.frame, st);
                }
            }
            if self.frame > (ROLLBACK_WINDOW as u64 + 4) {
                let prune = self.frame - (ROLLBACK_WINDOW as u64 + 4);
                self.state_ring.remove(&prune);
                self.local_inputs.remove(&prune);
                self.remote_inputs.remove(&prune);
                self.predicted_remote.remove(&prune);
                self.local_multi_inputs.remove(&prune);
                self.remote_multi_inputs.remove(&prune);
                self.predicted_remote_multi.remove(&prune);
            }
        }

        let mut pads = [PadState::default(); 4];
        match self.role {
            NetRole::Solo => {
                pads = local_pads;
            }
            NetRole::HostOnline | NetRole::ClientOnline => {
                if let Some(lf) = self.local_multi_inputs.get(&self.frame).copied() {
                    for &p in &self.active_local_ports {
                        if p < 4 {
                            pads[p] = lf[p];
                        }
                    }
                } else {
                    for (slot_i, &p) in self.active_local_ports.iter().enumerate() {
                        if p < 4 && slot_i < 4 {
                            pads[p] = local_pads[slot_i];
                        }
                    }
                }
                if self.remote_port_mask != 0 {
                    let r_frame = match self.remote_multi_inputs.get(&self.frame).copied() {
                        Some(rf) => rf,
                        None => {
                            self.predicted_remote_multi
                                .insert(self.frame, self.last_known_remote_multi);
                            self.last_known_remote_multi
                        }
                    };
                    for p in 0..4 {
                        if (self.remote_port_mask & (1u8 << p)) != 0 {
                            pads[p] = r_frame[p];
                        }
                    }
                } else if self.stats.peer_connected || !self.active_local_ports.contains(&self.remote_port) {
                    pads[self.remote_port] = match self.remote_inputs.get(&self.frame).copied() {
                        Some(r) => r,
                        None => {
                            self.predicted_remote.insert(self.frame, self.last_known_remote);
                            self.last_known_remote
                        }
                    };
                }
            }
            NetRole::SpectatorOnline => return,
        }

        self.last_step_pads = pads;
        if self.role == NetRole::HostOnline && self.spectator_stream_active {
            self.send_spectator_frame(self.frame, pads[0], pads[1]);
        }
        self.core.step(&pads, true);
        self.frame += 1;
        self.stats.frame = self.frame;
        self.stats.local_port = self.local_port;
        self.stats.local_ports = self.active_local_ports.clone();

        // Periodic desync checksum exchange every 60 frames (1s)
        if self.role != NetRole::Solo && self.stats.peer_connected && self.frame % SYNC_CHECK_INTERVAL == 0 {
            let h = self.compute_state_hash();
            self.stats.state_hash_hex = h.iter().map(|b| format!("{b:02x}")).collect();
            self.state_hashes.insert(self.frame, h);
            if self.role == NetRole::ClientOnline {
                self.send_checksum(self.frame, h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin_core::HyperPuckCore;

    #[test]
    fn hot_join_mid_game_and_rollback_netplay_stay_bit_identical() {
        // 1. Player 1 starts solo and plays 45 frames!
        let mut p1 = RollbackSession::new_solo(HyperPuckCore::new());
        let mut pad_p1 = PadState::default();
        pad_p1.set(PadState::UP, true);
        for _ in 0..45 {
            p1.tick(pad_p1, PadState::default());
        }
        assert_eq!(p1.frame(), 45);

        // 2. Player 1 enables Online Mode live (without restarting!) over real UDP
        let desc = p1.enable_online_udp("127.0.0.1:0", 1).unwrap();
        assert_eq!(desc.current_frame, 45);

        // 3. Player 2 boots the same ROM locally & hot-joins Player 1 mid-game!
        let mut p2 = RollbackSession::new_solo(HyperPuckCore::new());
        p2.join_online_udp(&desc.host_addr, 1).unwrap();
        assert!(p2.is_waiting_for_hot_join());

        // Pump a few frames so UDP JoinReq -> zstd HotJoinSnapshot -> Unserialize completes
        for _ in 0..10 {
            p1.tick(PadState::default(), PadState::default());
            p2.tick(PadState::default(), PadState::default());
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert!(!p2.is_waiting_for_hot_join(), "Player 2 should finish mid-game hot-join");
        assert!(p1.stats.peer_connected && p2.stats.peer_connected);
        assert!(p1.stats.last_snapshot_zstd_bytes > 0);

        // 4. Both players send live opposing inputs for 80 frames & verify rollback keeps states identical!
        let mut up = PadState::default();
        up.set(PadState::UP, true);
        up.set(PadState::A, true);
        let mut down = PadState::default();
        down.set(PadState::DOWN, true);
        for step in 0..80 {
            p1.tick(if step % 12 < 6 { up } else { down }, PadState::default());
            p2.tick(if step % 10 < 5 { down } else { up }, PadState::default());
            std::thread::sleep(std::time::Duration::from_millis(1));
        }

        // Flush final inputs for 4 frames with neutral pads so both catch up to the exact same frame
        for _ in 0..4 {
            p1.tick(PadState::default(), PadState::default());
            p2.tick(PadState::default(), PadState::default());
            std::thread::sleep(std::time::Duration::from_millis(2));
        }

        // Verify both emulators produced bit-identical state hashes (zero desync!)
        let hash1 = p1.compute_state_hash();
        let hash2 = p2.compute_state_hash();
        assert_eq!(hash1, hash2, "P1 and P2 must converge to bit-identical emulator state via rollback!");
        assert!(p1.stats.bytes_sent < 16_000, "rollback input traffic should stay tiny (no video!)");
    }

    #[test]
    fn rollback_recovers_from_forced_misprediction_and_desync_heals() {
        let (tr1, tr2) = ChannelNetTransport::pair("host", "client");
        let mut p1 = RollbackSession::new_solo(HyperPuckCore::new());
        let mut p2 = RollbackSession::new_solo(HyperPuckCore::new());
        p1.enable_online_with_transport(Box::new(tr1), 0);
        p2.join_online_with_transport(Box::new(tr2), 0);

        // Complete hot-join
        for _ in 0..4 {
            p1.tick(PadState::default(), PadState::default());
            p2.tick(PadState::default(), PadState::default());
        }
        assert!(!p2.is_waiting_for_hot_join());

        // Advance P1 2 frames ahead while P2 presses DOWN (triggers rollback when P1 receives P2's input!)
        let mut p2_down = PadState::default();
        p2_down.set(PadState::DOWN, true);
        p1.tick(PadState::default(), PadState::default());
        p1.tick(PadState::default(), PadState::default());
        p2.tick(p2_down, PadState::default());
        p2.tick(p2_down, PadState::default());
        p1.tick(PadState::default(), PadState::default());
        p2.tick(PadState::default(), PadState::default());
        // Deliver the final frame's input packet to both peers so rollback resolves frame 6 too
        p1.poll_and_rollback();
        p2.poll_and_rollback();
        assert!(p1.stats.rollbacks > 0, "P1 must roll back and re-simulate on remote input misprediction");
        assert_eq!(p1.core.serialize(), p2.core.serialize(), "rollback must yield exact bit-identical state");
    }

    #[test]
    fn snes9x_libretro_loads_and_serializes_deterministically() {
        let lib = crate::library::EmuLibrary::default();
        let Some(core_path) = lib.find_installed_core("snes9x") else {
            return;
        };
        let rom_path = lib.roms_dir.join("NHL '94 (USA).sfc");
        if !rom_path.exists() {
            return;
        }
        let mut core = crate::libretro::LibretroCore::load(&core_path, &rom_path, &lib.saves_dir)
            .expect("load snes9x + NHL '94");
        let pads = [PadState::default(); 4];
        for _ in 0..30 {
            core.step(&pads, true);
        }
        let snap = core.serialize();
        assert!(!snap.is_empty(), "snes9x must support savestate serialization");
        let zstd_snap = zstd::bulk::compress(&snap, 3).expect("zstd compress");
        eprintln!(
            "[snes9x-test] {}x{} @ {:.2}fps, {}Hz, raw={} B, zstd={} B ({} chunks)",
            core.width(),
            core.height(),
            core.fps(),
            core.sample_rate(),
            snap.len(),
            zstd_snap.len(),
            zstd_snap.len().div_ceil(CHUNK_PAYLOAD_BYTES),
        );
        // Step 15 frames with Start pressed, record hash, rewind to snap, replay 15 frames, verify bit-identical!
        let mut start_pads = [PadState::default(); 4];
        start_pads[0].set(PadState::START, true);
        for _ in 0..15 {
            core.step(&start_pads, false);
        }
        let h1 = blake3::hash(&core.serialize());
        assert!(core.unserialize(&snap), "snes9x must unserialize savestate");
        for _ in 0..15 {
            core.step(&start_pads, false);
        }
        let h2 = blake3::hash(&core.serialize());
        assert_eq!(h1, h2, "snes9x rollback replay must be 100% deterministic");
    }

    #[test]
    fn spectator_input_replay_and_live_controller_swap_stay_bit_identical() {
        // Part 1: Spectator joins Host mid-game and watches via 13-byte input frames
        let (tr_h, tr_s) = ChannelNetTransport::pair("host", "spectator");
        let mut host = RollbackSession::new_solo(HyperPuckCore::new());
        let mut up = PadState::default();
        up.set(PadState::UP, true);
        for _ in 0..30 {
            host.tick(up, PadState::default());
        }
        host.enable_online_with_transport(Box::new(tr_h), 0);

        let mut spec = RollbackSession::new_solo(HyperPuckCore::new());
        spec.join_as_spectator_with_transport(Box::new(tr_s));

        for _ in 0..4 {
            host.tick(PadState::default(), PadState::default());
            spec.tick(PadState::default(), PadState::default());
        }
        assert!(!spec.is_waiting_for_hot_join());
        for i in 0..40 {
            let mut pad = PadState::default();
            if i % 2 == 0 {
                pad.set(PadState::DOWN, true);
            }
            host.tick(pad, PadState::default());
            spec.tick(PadState::default(), PadState::default());
        }
        assert!(spec.stats.spectator_frames_rx >= 40);
        assert_eq!(
            host.core.serialize(),
            spec.core.serialize(),
            "Spectator local 60fps replay must stay bit-identical to Host"
        );

        // Part 2: Host & P2 swap P1/P2 controllers live mid-game with zero desync
        let (tr1, tr2) = ChannelNetTransport::pair("p1", "p2");
        let mut a = RollbackSession::new_solo(HyperPuckCore::new());
        let mut b = RollbackSession::new_solo(HyperPuckCore::new());
        a.enable_online_with_transport(Box::new(tr1), 0);
        b.join_online_with_transport(Box::new(tr2), 0);
        for _ in 0..4 {
            a.tick(PadState::default(), PadState::default());
            b.tick(PadState::default(), PadState::default());
        }
        a.swap_ports();
        assert_eq!(a.local_port(), 1);
        b.poll_and_rollback();
        assert_eq!(b.local_port(), 0, "Client must receive live Swap P1/P2 packet");
        for _ in 0..20 {
            a.tick(up, PadState::default());
            b.tick(PadState::default(), PadState::default());
        }
        a.poll_and_rollback();
        b.poll_and_rollback();
        assert_eq!(a.core.serialize(), b.core.serialize());
    }

    #[test]
    fn multi_controller_from_same_instance_works_solo_and_online() {
        let mut p1 = PadState::default();
        p1.set(PadState::UP, true);
        let mut p2 = PadState::default();
        p2.set(PadState::DOWN, true);
        let mut p3 = PadState::default();
        p3.set(PadState::LEFT, true);
        let mut p4 = PadState::default();
        p4.set(PadState::RIGHT, true);

        // 1. Solo mode: all 4 controllers from the same instance drive P1..P4 simultaneously
        let mut solo = RollbackSession::new_solo(HyperPuckCore::new());
        solo.tick_pads([p1, p2, p3, p4], 4);
        assert_eq!(solo.last_step_pads(), [p1, p2, p3, p4]);
        assert_eq!(solo.stats.local_ports, vec![0, 1, 2, 3]);

        // 2. Online mode: Host has 2 controllers (P1 + P3), Client has 2 controllers (P2 + P4)
        let (tr1, tr2) = ChannelNetTransport::pair("host2p", "client2p");
        let mut host = RollbackSession::new_solo(HyperPuckCore::new());
        let mut client = RollbackSession::new_solo(HyperPuckCore::new());
        host.enable_online_with_transport(Box::new(tr1), 0);
        client.join_online_with_transport(Box::new(tr2), 0);
        for _ in 0..24 {
            host.tick_pads([p1, p3, PadState::default(), PadState::default()], 2);
            client.tick_pads([p2, p4, PadState::default(), PadState::default()], 2);
        }
        host.poll_and_rollback();
        client.poll_and_rollback();
        assert_eq!(host.stats.local_ports, vec![0, 2]);
        assert_eq!(client.stats.local_ports, vec![1, 3]);
        assert_eq!(host.last_step_pads(), [p1, p2, p3, p4]);
        assert_eq!(client.last_step_pads(), [p1, p2, p3, p4]);
        assert_eq!(host.core.serialize(), client.core.serialize());
    }
}
