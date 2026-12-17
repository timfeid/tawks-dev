# Tawks desktop client

The **Forma desktop client** (`forma-tawks-preview`, in `forma/examples/tawks_preview`) is the open-source, pure-Rust native Tawks desktop application built on Forma. It connects directly to `https://tawks.app` or any local/self-hosted Tawks stack.

## Downloading prebuilt binaries

Prebuilt desktop releases for **macOS (Apple Silicon & Intel)**, **Windows (x86_64 installer & portable `.zip`)**, and **Linux (x86_64 `.tar.gz`)** are built and published via GitHub Actions on [timfeid/tawks-dev Releases](https://github.com/timfeid/tawks-dev/releases):

| Platform | Artifacts |
| --- | --- |
| macOS (Apple Silicon) | `tawks-forma-<ver>-macos-aarch64.dmg`, `tawks-forma-<ver>-macos-aarch64.app.tar.gz` |
| macOS (Intel) | `tawks-forma-<ver>-macos-x86_64.dmg`, `tawks-forma-<ver>-macos-x86_64.app.tar.gz` |
| Windows (x86_64) | `tawks-forma-<ver>-windows-x86_64-setup.exe`, `tawks-forma-<ver>-windows-x86_64.zip` |
| Linux (x86_64) | `tawks-forma-<ver>-linux-x86_64.tar.gz` (includes `.desktop` entry and icon) |

Every release also publishes `SHA256SUMS.txt` and `latest.json`. Maintainers can cut a new release by pushing a `forma-v*` tag or running the **Forma Desktop Release** workflow manually on `timfeid/tawks-dev`.

## Running from source

```sh
cd tawks-dev/forma

# Connect to production https://tawks.app (release build recommended)
cargo run --release -p forma-tawks-preview

# Connect to a local development Tawks stack
TAWKS_ENV=local cargo run -p forma-tawks-preview

# Point at a custom API URL
TAWKS_API_URL=https://staging.example.com cargo run --release -p forma-tawks-preview
```

### Environment variables

| Variable | Default | Description |
| --- | --- | --- |
| `TAWKS_API_URL` | `https://tawks.app` | Base URL for the Tawks rSPC/HTTP API |
| `TAWKS_ENV` | `prod` | Set to `local` to target local development ports on `127.0.0.1` |
| `TAWKS_EMU_API_URL` | `<api>/party/emu` | Override the emulator signaling, room directory and save-drive API |
| `TAWKS_EMU_DIR` | `~/.tawks/emu` | Local cache for libretro cores, ROMs, shared room ROMs, saves and replays |
| `TAWKS_EMU_ROMS_DIR` | *(unset)* | Optional extra local directory scanned for ROM files |
| `TAWKS_EMU_CORES_DIR` | *(unset)* | Optional extra local directory scanned for `.dylib`/`.dll`/`.so` libretro cores |
| `FORMA_SCREENSHOT` | *(unset)* | Headless screenshot capture mode for visual parity runs |

## Client subsystems

### Networking, auth & live sync (`tawks-net`)

- **rSPC & HTTP:** Typed client for Tawks API procedures (hubs, channels, chat, workflows, lobbies, store, profiles, moderation, schedules, requests and builder).
- **Live `/events` stream:** Subscribes to real-time channel messages, reactions, typing indicators, notifications, lobby presence and workflow updates, marshaling updates directly to Forma signals via `post_ui_task`.
- **Deep-link login (`tawks://`):** Registers the `tawks://` custom protocol handler and single-instance local IPC socket so browser passkey/OAuth login hands session tokens straight back to the running desktop window.

### Chat, hubs, workflows & shell

- **Hubs, friend groups & DMs:** Full sidebar with drag-and-drop hub/channel/DM ordering, unread badges, collapsible hover-edge userlist, dynamic team/channel accent theming, and `Cmd+K` / `Ctrl+K` quick switcher.
- **Rich chat composer:** Multiline input with drag/double-click/triple-click text selection, clipboard image/file paste (`Cmd+V` / `Ctrl+V`), native OS file picker attachments, slash commands, emoji/mention autocomplete, message pinning, reactions, replies, inline video/Reddit embeds and Up-arrow edit-last.
- **Native workflows (`forma-workflow`):** Channel pages, daily puzzles, NHL/sports dashboards, Store, Requests, Notifications inbox and Lobby activities render natively on the GPU.
- **Top bar ticker:** Live sports & lobby status bar featuring GPU-rendered Solari split-flap animations and quick-join lobby controls.

### Voice, video & lobbies

- **Soundhouse + LiveKit WebRTC:** Connects to Soundhouse for lobby state/signaling and `livekit` / `libwebrtc` for low-latency voice, camera and screen sharing.
- **Native voice DSP:**
  - Low-latency audio capture & mixing via `cpal`
  - Acoustic echo cancellation (macOS `VoiceProcessingIO` + software AEC)
  - Neural noise suppression (`nnnoiseless` RNNoise and optional ONNX DPDFNet)
  - Voice activity detection, push-to-talk (global key hooks), per-user volume controls, auto-ducking and spatialized UI sound effects
- **Go Live stream studio:** OBS-style multi-scene compositor (screen capture, window capture, camera overlay, BRB scenes, audio source routing, resolution/FPS/bitrate presets) plus detached secondary popout video windows.
- **Server-driven media workflows:** Shared lobby media pickers and remote controls are hosted generically from private server workflows (`wf-lobby.tv-`, `wf-lobby.tv.remote-`) via `TvWorkflowBox`—no provider catalogs, stream URLs or access rules exist in the open-source client.

### Games, game detection & rich presence

- **`tawks-games`:** Native lobby game launcher, auto-updater and party client for companion games such as Snowdrift / Tawkathon.
- **`tawks-game-detect` (`sdk/game-detect`):** Cross-platform process scanner (macOS `.app` bundles, Windows `.exe`, Linux native & Wine processes) that detects running games automatically.
- **`tawks-rich-presence` (`sdk/rich-presence`):** Local IPC socket server implementing the Discord Rich Presence wire protocol so games can publish live status, party counts and artwork straight into Tawks.

### Desktop integration & mobile notes

- **System tray & notifications:** Native tray icon (`tray-icon`), window minimize/restore, unread badges and Sonner-style stacked GPU toast notifications.
- **Mobile builds:** Forma's core and renderer target mobile platforms as well—see `forma/MOBILE_BUILD.md` in `tawks-dev` for iOS and Android build notes.

Next: read [Native emulator & netplay](08-emulator.md) for the architecture of `tawks-emu`.
