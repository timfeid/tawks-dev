# Native emulator & netplay

`tawks-emu` (`forma/crates/tawks-emu`) is a native 60 FPS retro console emulator and rollback-netplay engine embedded directly in the Forma desktop client. It supports solo play, zero-config WebRTC multiplayer, zero-video spectating, peer ROM sharing, shared friend-group save drives, retro trophies and tiny deterministic replays.

## Supported cores & built-in 2P game

- **Built-in deterministic core (*Hyper Puck '94*):** Ships compiled directly into `tawks-emu` with zero external ROMs or cores required—ideal for instant 2-player rollback netplay tests, spectating and replay verification.
- **Dynamic `libretro` cores (`libloading`):** Loads standard native `.dylib` (macOS), `.dll` (Windows) or `.so` (Linux) `libretro` cores from `~/.tawks/emu/cores/` (or `TAWKS_EMU_CORES_DIR`):

| Console | Extensions | Recommended core |
| --- | --- | --- |
| NES | `.nes`, `.fds` | `fceumm` |
| SNES | `.sfc`, `.smc` | `snes9x` |
| Game Boy / Color | `.gb`, `.gbc` | `gambatte` |
| Game Boy Advance | `.gba` | `mgba` |
| Sega Genesis / Mega Drive | `.md`, `.gen`, `.smd` | `genesis_plus_gx` |
| PlayStation 1 | `.cue`, `.chd`, `.pbp`, `.bin` | `pcsx_rearmed` |
| Nintendo 64 | `.z64`, `.n64`, `.v64` | `mupen64plus_next` |
| GameCube | `.gcm`, `.rvz`, `.gcz`, `.ciso`, `.iso` | `dolphin` |
| Arcade | `.zip` | `fbneo` |

Zipped ROMs (`.zip`) are inspected by their archive entry table without decompressing, so a zipped `.sfc`, `.z64` or `.gba` ROM is accurately classified and matched to its real console core instead of being treated as Arcade.

## Permissions & host-to-peer ROM sharing

The emulator is designed so **anyone with a Tawks account can play solo or together**, even without access to a private server ROM library:

1. **Open-source play for everyone:** Signing in grants access to open-source `libretro` core downloads, WebRTC signaling (`/party/emu/ws`), room hosting/joining, save drives, trophies and replays—no special TV/library permission is required.
2. **Load your own ROMs:** Click **Load ROM...** in the Emulator sidebar to pick any supported ROM from your computer. Forma detects the console, fetches the matching open-source core if needed, and launches at 60 FPS.
3. **One person has the ROM, everyone plays:** When a host goes online with a ROM (whether loaded from their own disk or a library), the client ephemerally uploads it to the room's relay (`PUT /party/emu/rooms/:id/rom`, up to 64 MB, SHA-256 hashed). Joining peers automatically check:
   1. Their local cache by SHA-256,
   2. The host's shared room ROM (`GET /party/emu/rooms/:id/rom`, verified against `X-Rom-Sha256`),
   3. The private server catalog (only if the user has server library permission).
   When the host leaves or deletes the room, the ephemeral shared ROM is immediately purged from memory.

## Rollback netplay & zero-video spectating

```text
  Host (P1) ◀── WebRTC DataChannel (UDP/ICE) ──▶ Peer (P2) / Spectators
     │                                                │
     ├─ Sends 2-byte input bitmasks every frame       ├─ Runs exact same libretro core + ROM (SHA-256)
     ├─ Sends zstd savestate on hot-join & desync     ├─ Applies deterministic rollback on late input
     └─ Never encodes or streams video                └─ Spectators promote to P2 with one click
```

- **Zero port forwarding:** Uses WebRTC DataChannels negotiated over `/party/emu/ws`, plus optional direct LAN UDP hosting (`FORMA_EMU_HOST` / `FORMA_EMU_JOIN`).
- **Mid-game hot-join & auto-resync:** When P2 or a spectator joins a running game, the host serializes the core state, compresses it with `zstd`, and streams it over the DataChannel so the peer snaps directly into the live frame. Periodic state hashes detect and heal any divergence automatically.
- **0-video spectating & controller swap:** Spectators receive only tiny input frames and render locally at full 60 FPS with crisp pixels and near-zero bandwidth. The host can swap P1/P2 ports live, and spectators can click **Take P2** to jump straight into control.

## Shared save drives, trophies & tiny replays

- **Shared Friend-Group Save Drives (`.srm`) & Cloud Slots:** Switch between Public or friend-group save drives to sync battery SRAM and 8 zstd-compressed cloud savestate bookmarks (`GET/PUT /party/emu/saves/*` and `/party/emu/states/*`).
- **Retro Trophies:** `TrophyWatcher` inspects core WRAM addresses each frame against declarative rules and reports first-time milestone unlocks back to Tawks.
- **Deterministic `.temu` Replays:** Records the initial compressed savestate plus per-frame input bitmasks into a `.temu` file—typically **under 50 KB** for an entire highlight clip—and plays it back locally with pause, ±5s scrubbing and playback speed controls.

## Auto-boot & netplay CLI environment variables

For scripted local testing or instant 2-window rollback sessions:

```sh
# Terminal 1 — Host P1 on local UDP
FORMA_EMU_CORE=~/.tawks/emu/cores/snes9x_libretro.dylib \
FORMA_EMU_ROM=/path/to/game.sfc \
FORMA_EMU_HOST=127.0.0.1:47794 \
cargo run --release -p forma-tawks-preview

# Terminal 2 — Hot-join as P2
FORMA_EMU_CORE=~/.tawks/emu/cores/snes9x_libretro.dylib \
FORMA_EMU_ROM=/path/to/game.sfc \
FORMA_EMU_JOIN=127.0.0.1:47794 \
cargo run --release -p forma-tawks-preview
```

## Testing `tawks-emu`

```sh
cd tawks-dev/forma
cargo test -p tawks-emu
```

The crate test suite verifies `.zip` platform inspection, deterministic `snes9x` state serialization, forced-misprediction rollback and desync self-healing, mid-game hot-join, 0-video spectating + live port swaps, RAM trophy triggers, and `<4 KB` `.temu` replay round-trips.
