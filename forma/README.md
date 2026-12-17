# Forma & Forma Tawks Client

**Forma** is a native Rust, GPU-accelerated UI framework with a concise `.forma` component DSL, fine-grained reactive signals, and a custom `wgpu` renderer. This workspace contains both the Forma framework crates and the native **Tawks** desktop client built with it.

## Workspace Layout

### Forma Framework
| Crate | Purpose |
| --- | --- |
| `crates/forma-core` | Fine-grained reactive signals, UI tree, layout engine, design tokens, text editing & focus/popover mechanics |
| `crates/forma-compiler` | Parser, static checker (`F001`–`F005`), and Rust code generator for `.forma` component files |
| `crates/forma-render` | Custom `wgpu` 2D/3D GPU renderer (glyph atlas, Lucide vector icons, YUV video planes, GPU animations, offscreen headless capture) |
| `crates/forma-bevy` | Bevy integration bridge for embedding 3D GPU surfaces inside Forma views |
| `crates/forma-check` | CLI linter/checker for `.forma` component files |
| `crates/forma-parity` | Headless visual diffing & report generator |
| `crates/forma-workflow` | Native Rust renderer for Tawks server-driven workflow pages (`workflow_model`) |
| `editors/vscode-forma` | VS Code syntax highlighting extension for `.forma` files |

### Native Tawks Desktop Client
| Crate | Purpose |
| --- | --- |
| `crates/tawks-net` | Tawks HTTP/rSPC API, Events/Soundhouse WebSockets, deep-link IPC, and session management |
| `crates/tawks-games` | Native lobby game integrations, Snowdrift launcher/updater, and party client |
| `crates/tawks-emu` | Libretro dynamic core loader (`libloading`), netplay sync, and ROM verification |
| `examples/tawks_preview` | Full native Tawks desktop client (`forma-tawks-preview`): chat, voice/video lobbies (LiveKit), shared TV & music videos, workflows, store, emulator, rich presence, and system tray |
| `examples/counter` | Minimal `.forma` starter app |

## Prebuilt Releases

Prebuilt desktop installers and archives for **macOS** (Apple Silicon & Intel `.dmg`), **Windows** (`x86_64` NSIS installer & `.zip`), and **Linux** (`x86_64` `.tar.gz`) are built and published directly on [GitHub Releases](https://github.com/timfeid/tawks-dev/releases) via `.github/workflows/forma-release.yml`.

Full documentation is available at [docs.tawks.app/forma](https://docs.tawks.app/forma).

## Quick Start

### Linux system dependencies
On Ubuntu/Debian, install the native audio, windowing, and tray headers:
```sh
sudo apt-get install -y \
  pkg-config libssl-dev libasound2-dev libudev-dev libxdo-dev \
  libx11-dev libxi-dev libxrandr-dev libxcursor-dev \
  libxkbcommon-dev libxkbcommon-x11-dev \
  libgtk-3-dev libayatana-appindicator3-dev
```
macOS (Xcode Command Line Tools) and Windows (MSVC Build Tools) require no extra packages.

### Build & Run
```sh
cd forma

# Run the minimal .forma counter example
cargo run -p forma-counter

# Run the native Tawks desktop client (connects to https://tawks.app by default)
cargo run --release -p forma-tawks-preview

# Point the client at a custom or local Tawks server
TAWKS_API_URL=http://127.0.0.1:8787 cargo run -p forma-tawks-preview
```

### Tests
```sh
# Framework & library crates
cargo test -p forma-core -p forma-compiler -p forma-check -p forma-workflow -p forma-parity -p tawks-net -p tawks-emu

# Full client end-to-end UI tests (single-threaded due to shared thread-local UI state)
cargo test -p forma-tawks-preview -- --test-threads=1
```

## Mobile Builds
See [MOBILE_BUILD.md](MOBILE_BUILD.md) for iOS / Android notes.

## License
MIT — see [../LICENSE](../LICENSE).
