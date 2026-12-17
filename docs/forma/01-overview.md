# Introduction to Forma

**Forma** is a native Rust, GPU-accelerated UI framework with a concise `.forma` component language, fine-grained reactive signals and a custom `wgpu` renderer. It powers the open-source native **Tawks** desktop client—no Electron, no WebView, no HTML, no CSS, and no JavaScript runtime.

All Forma framework crates, examples, tooling and the native Tawks desktop client live in `forma/` inside [timfeid/tawks-dev](https://github.com/timfeid/tawks-dev/tree/main/forma) under the MIT license.

## Why Forma exists

Desktop community and voice apps sit behind games all day. Running a full Chromium engine in the background costs hundreds of megabytes of memory, constant GC jitter and awkward IPC bridges for audio, video, gamepads and system APIs.

Forma takes a different path:

- **Compiled components, zero WebView.** `.forma` files compile inside `build.rs` into ordinary Rust modules. Layout, styling, event handling and rendering all run natively in one binary.
- **Fine-grained reactivity without a virtual DOM.** Component `state` compiles to typed `Signal<T>` handles (`forma-core`). Changing a signal updates only the exact text leaf, class variant or conditional branch that depends on it.
- **Static UI checking before `rustc`.** Unknown classes, misspelled theme tokens, invalid style values, HTML tag traps and writes to read-only props or derived values fail at compile time with targeted diagnostics (`F000`–`F008`).
- **Direct GPU rendering (`wgpu`).** `forma-render` draws directly on Metal, DirectX 12 and Vulkan—with SDF/atlas text, vector Lucide icons, planar YUV video frames (zero CPU RGB conversion), built-in GPU shader effects and dirty-driven redraw so idle CPU usage stays near zero.
- **Native Tawks workflows.** `forma-workflow` renders the same server-driven [Workflow](../04-workflows.md) pages bots already serve to web and mobile, natively on the GPU.

## Architecture at a glance

```text
  src/MyView.forma
         │
         ▼  (build.rs -> forma-compiler)
  Checked AST (F000–F008) ──▶ Generated Rust module
         │
         ▼  (runtime)
  forma-core ──▶ Signals, Memos, Effects, Scopes, UiTree, Layout Engine
         │
         ▼  (dirty-driven frame pass)
  forma-render (wgpu) ──▶ Metal / DX12 / Vulkan
         ├── Variable font glyph atlas (Inter, Noto Sans, IBM Plex Mono)
         ├── Vector Lucide icons & async GPU textures
         ├── Planar I420 YUV video planes & RGBA canvases (Emulator, Bevy 3D)
         └── Multi-window popouts & headless offscreen capture
```

## Workspace layout

### Framework crates (`forma/crates/`)

| Crate | Purpose |
| --- | --- |
| `forma-core` | Fine-grained reactive signals, scopes, context, UI node tree, flexbox-like layout engine, typed styles, theme tokens, text editing, focus and popover mechanics |
| `forma-compiler` | Lexer, parser, static checker (`F000`–`F008`) and Rust code generator for `.forma` files |
| `forma-render` | Custom `wgpu` renderer (text atlas, Lucide vector icons, YUV video planes, GPU animations & shader effects, multi-window popouts, headless screenshot capture) |
| `forma-workflow` | Native Rust renderer for Tawks server-driven `workflow-model` pages |
| `forma-bevy` | Embedded headless Bevy 0.18 PBR 3D rendering backend outputting directly into Forma GPU canvases |
| `forma-check` | Standalone CLI linter and Rust codegen inspector (`--emit-rs`) for `.forma` files |
| `forma-parity` | Headless visual diffing, automation hooks and HTML parity report generator |

### Applications & supporting crates

| Crate | Path | Purpose |
| --- | --- | --- |
| `forma-counter` | `forma/examples/counter` | Minimal `.forma` starter application |
| `forma-tawks-preview` | `forma/examples/tawks_preview` | Full native Tawks desktop client (chat, lobbies, LiveKit voice/video, stream studio, workflows, store, emulator, tray) |
| `tawks-net` | `forma/crates/tawks-net` | Tawks HTTP/rSPC API, `/events` stream, Soundhouse WebSocket, session store and `tawks://` deep-link IPC |
| `tawks-games` | `forma/crates/tawks-games` | Lobby game integrations, Snowdrift/Tawkathon updater/launcher and party client |
| `tawks-emu` | `forma/crates/tawks-emu` | Dynamic `libretro` core loader, WebRTC DataChannel rollback netplay, peer ROM sharing, save drives, retro trophies and `.temu` replays |
| `tawks-game-detect` | `sdk/game-detect` | Cross-platform process scanner for running game detection |
| `tawks-rich-presence` | `sdk/rich-presence` | Local IPC receiver (Discord RPC wire-compatible) for live game rich presence |
| `vscode-forma` | `forma/editors/vscode-forma` | VS Code syntax highlighting extension for `.forma` files |

## Where to go next

- New to Forma? Follow [Getting started](02-getting-started.md) to build `forma-counter` and write your first component.
- Learning the DSL? Read [The `.forma` language](03-language.md) and [Styling, tokens & GPU effects](04-styling.md).
- Building complex apps or custom Rust widgets? Dive into [Reactivity & runtime](05-reactivity.md) and [GPU rendering, 3D & testing](06-rendering.md).
- Working on the Tawks app itself? See [Tawks desktop client](07-desktop-client.md) and [Native emulator & netplay](08-emulator.md).
