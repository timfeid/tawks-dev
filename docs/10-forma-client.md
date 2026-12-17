# Forma desktop client

The **Forma desktop client** (`forma-tawks-preview`) is the open-source native Tawks desktop app built on the [Forma UI framework](09-forma.md). It connects directly to `https://tawks.app` (or any self-hosted/local Tawks stack) and implements hubs, chat, server-driven workflows, voice and video lobbies, native games, rich presence, and a rollback-netplay retro emulator in pure Rust.

Its source lives in `forma/examples/tawks_preview` and its supporting crates in `forma/crates/` and `sdk/` inside [tawks-dev](https://github.com/timfeid/tawks-dev).

## Crate architecture

| Crate | Path | Responsibility |
| --- | --- | --- |
| `forma-tawks-preview` | `forma/examples/tawks_preview` | Main desktop application binary: shell, sidebar, chat, lobbies, voice/video, stream studio, workflows, settings, store, notifications, system tray |
| `tawks-net` | `forma/crates/tawks-net` | HTTP/rSPC client, `/events` live stream, Soundhouse lobby/voice WebSocket, session storage and `tawks://` deep-link IPC |
| `tawks-games` | `forma/crates/tawks-games` | Lobby game integrations, Snowdrift/Tawkathon installer/launcher and party WebSocket client |
| `tawks-emu` | `forma/crates/tawks-emu` | Dynamic `libretro` core loader (`libloading`), built-in 2P rollback core, WebRTC DataChannel rollback netplay, SHA-256 ROM verification, save drives, retro trophies and `.temu` replays |
| `tawks-game-detect` | `sdk/game-detect` | Cross-platform process scanner that identifies running games on macOS, Windows and Linux |
| `tawks-rich-presence` | `sdk/rich-presence` | Local IPC rich-presence receiver (Discord RPC wire-compatible) for external games |

## Building & running locally

### Prerequisites

- Rust stable (`rustup` / `cargo`)
- **macOS:** Xcode Command Line Tools (`xcode-select --install`)
- **Windows:** Visual Studio Build Tools (C++ workload)
- **Linux (Ubuntu/Debian):** native windowing, audio, input and tray headers:

```sh
sudo apt-get install -y \
  pkg-config libssl-dev libasound2-dev libudev-dev libxdo-dev \
  libx11-dev libxi-dev libxrandr-dev libxcursor-dev \
  libxkbcommon-dev libxkbcommon-x11-dev \
  libgtk-3-dev libayatana-appindicator3-dev
```

### Run the client

```sh
git clone https://github.com/timfeid/tawks-dev.git
cd tawks-dev/forma

# Run the minimal .forma starter app
cargo run -p forma-counter

# Run the full native Tawks desktop client (release build recommended for smooth video/audio)
cargo run --release -p forma-tawks-preview
```

### Configuration environment variables

| Variable | Default | Purpose |
| --- | --- | --- |
| `TAWKS_API_URL` | `https://tawks.app` | Base URL for the Tawks web/rSPC backend |
| `TAWKS_ENV` | `prod` | Set to `local` to point at local development ports (`127.0.0.1`) |
| `TAWKS_EMU_API_URL` | `<api>/party/emu` | Override the emulator signaling, room directory and save-drive API base |
| `TAWKS_EMU_DIR` | `~/.tawks/emu` | Local directory for cached `libretro` cores, ROMs, shared room ROMs, saves and replays |
| `TAWKS_EMU_ROMS_DIR` | *(unset)* | Optional extra local folder scanned for ROM files |
| `TAWKS_EMU_CORES_DIR` | *(unset)* | Optional extra local folder scanned for `.dylib`/`.dll`/`.so` libretro cores |
| `FORMA_EMU_CORE` / `FORMA_EMU_ROM` | *(unset)* | Auto-boot a specific libretro core and ROM on launch |
| `FORMA_EMU_HOST` / `FORMA_EMU_JOIN` | *(unset)* | Auto-host or auto-join a direct UDP netplay session (`ip:port`) |

## Core subsystems

### Networking, auth & live events (`tawks-net`)

- **rSPC & REST:** Calls the same Tawks procedures documented in the [API explorer](/api).
- **Live events:** Maintains a background `/events` connection so new messages, reactions, notifications, lobby updates and workflow refreshes arrive immediately and update only the affected Forma signals.
- **Deep-link sign-in:** Registers the `tawks://` URL scheme (with single-instance IPC forwarding) so browser OAuth/passkey login hands tokens directly back to the running desktop window.

### Voice, video & lobbies

- **Soundhouse + LiveKit:** Joins lobby rooms over Soundhouse WebSocket signaling and streams low-latency voice and video via `livekit` / `libwebrtc`.
- **Native voice DSP:** Built-in microphone capture (`cpal`), echo cancellation (macOS `VoiceProcessingIO` / software AEC), noise suppression (`nnnoiseless` RNNoise and optional ONNX DPDFNet), push-to-talk, voice-activity detection, per-user volume controls and audio ducking.
- **Go Live stream studio:** Multi-scene screen/window/camera compositor with resolution, FPS and bitrate presets plus detached video popout windows.
- **Server-driven media workflows:** Media pickers and remote controls in lobbies are rendered generically from server workflows (`wf-lobby.tv-`, `wf-lobby.tv.remote-`) via `forma-workflow`, keeping provider catalogs and permissions strictly server-side.

### Native retro emulator (`tawks-emu`)

The client includes a native 60 FPS emulator and rollback netplay engine built in `tawks-emu`:

- **Instant built-in core:** Ships with *Hyper Puck '94*, a deterministic 2-player built-in core so solo play, rollback netplay, spectating and replays work with zero external files.
- **Dynamic `libretro` cores:** Loads standard `.dylib` / `.dll` / `.so` cores (`fceumm`, `snes9x`, `gambatte`, `mgba`, `genesis_plus_gx`, `pcsx_rearmed`, `mupen64plus_next`, `dolphin`, `fbneo`) via `libloading`.
- **Playable by everyone + peer ROM sharing:** Anyone with a Tawks account can open the Emulator, click **Load ROM...** to play their own local ROM files, and host an online room. When a host goes online with a ROM, the client shares it ephemerally with the room (`PUT/GET /party/emu/rooms/:id/rom`, SHA-256 verified) so friends in the room download the exact ROM automatically and play together without needing their own copy. Private server ROM catalogs remain gated behind server-side permissions.
- **Zero-config WebRTC rollback & 0-video spectating:** Uses WebRTC DataChannels for P2P input rollback and zstd-compressed savestate hot-joining. Spectators replay deterministic inputs locally at 60 FPS with zero video bandwidth and can promote to P2 mid-game.
- **Shared save drives, trophies & tiny replays:** Syncs battery SRAM (`.srm`) and compressed cloud savestate slots per friend group, watches RAM addresses for Retro Trophies, and records deterministic `.temu` input replays (typically under 50 KB).

### Games & rich presence (`tawks-games`, `sdk/game-detect`, `sdk/rich-presence`)

- **Native game integration:** Launches and updates native companion games (such as Snowdrift / Tawkathon) and embeds live workflow lobbies.
- **Automatic game detection:** `tawks-game-detect` scans running processes across macOS app bundles, Windows executables and Linux native/Wine processes to display what you are playing.
- **Rich presence IPC:** `tawks-rich-presence` listens on the standard local IPC socket so games using Discord Rich Presence can report live activity, party size and artwork directly into Tawks.

## Running the test suite

```sh
cd forma

# Fast crate unit & integration tests (compiler, reactive core, workflow renderer, networking, emulator rollback)
cargo test -p forma-core -p forma-compiler -p forma-check -p forma-workflow -p forma-parity -p tawks-net -p tawks-emu

# Check example apps & desktop client
cargo check -p forma-counter -p forma-tawks-preview

# Full headless desktop UI end-to-end tests (single-threaded due to thread-local UI tree)
cargo test -p forma-tawks-preview -- --test-threads=1
```

## Contributing

1. Run `cargo run -p forma-check -- examples/tawks_preview/src` after editing `.forma` files to verify styles, tokens and props.
2. Keep server-private catalogs, credentials and host-specific logic out of the public client—use server-driven workflows when UI needs private data.
3. Open a pull request against [timfeid/tawks-dev](https://github.com/timfeid/tawks-dev) — CI runs the full Rust workspace suite, TypeScript/docs build, and Forma crate tests + Linux client check on every commit.
