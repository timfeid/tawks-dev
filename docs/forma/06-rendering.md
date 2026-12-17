# GPU rendering, 3D & testing

`forma-render` turns the laid-out `forma-core` tree into GPU draw calls via `wgpu`—targeting Metal on macOS, DirectX 12 / Vulkan on Windows, and Vulkan on Linux—while keeping idle CPU and GPU usage minimal.

## The `forma-render` pipeline

### Dirty-driven redraws

A Forma window does **not** spin at 60 FPS when nothing is changing. Frames are only rendered when:

- A reactive signal updates the `UiTree`,
- Pointer, keyboard, scroll or resize input arrives,
- A video plane (`YuvFrame`) or RGBA canvas (`update_canvas_rgba`) publishes a new frame, or
- An active GPU transition (`animate`), loop animation (`loop`), shader effect (`effect`), or particle burst (`confetti`/`fireworks`) is in flight.

When idle behind a game, CPU usage drops to near zero.

### Text, icons & images

- **Embedded variable fonts:** `forma-render` bundles `Inter`, `Noto Sans`, and `IBM Plex Mono` (`font: sans | mono | brand`) and rasterizes glyphs on demand into a GPU glyph atlas with crisp HiDPI scaling.
- **Lucide vector icons:** `Icon("name")` resolves against the compiled Lucide SVG path table (`lucide_data.rs`) and tessellates/rasterizes cleanly at any pixel density—no icon font glitches or bitmap blur.
- **Async GPU textures:** `Image(url)` decodes remote HTTP/HTTPS images, `data:` URIs, local files and embedded byte assets on background workers and uploads textures lazily to `wgpu`.

### Zero-copy planar YUV video & RGBA canvases

For high-framerate video (LiveKit streams, camera feeds, screen shares, shared media) and real-time graphics (the native emulator and 3D views), `forma-core` provides two dedicated canvas paths:

1. **Planar I420 `YuvFrame`:** Video decoders push pooled `Arc<Vec<u8>>` `Y`, `U`, and `V` planes directly to `forma-render`, which uploads them to `R8Unorm` textures and performs BT.709 YUV-to-RGB conversion inside the fragment shader. At 1080p60 this transfers **3.1 MB** per frame instead of 8.3 MB RGBA with **zero CPU color-conversion overhead**.
2. **RGBA canvases (`el_canvas` / `update_canvas_rgba`):** Used by the 60 FPS `tawks-emu` libretro core and custom 2D/3D renderers to stream pixel buffers into any laid-out Forma box.

### Multi-window popouts

`forma-render` supports opening native secondary OS windows (used by the Tawks client to detach live streams or watch-party video into a separate always-on-top or fullscreenable window while pausing playback in the main window).

## Embedded Bevy 3D (`forma-bevy`)

`forma-bevy` bridges headless **Bevy 0.18** (`wgpu 27` PBR rendering and WGSL shaders) directly into Forma canvases. It allows Forma apps to render full 3D scenes—skeletal models, PBR lighting, particle effects and interactive cameras—inside any Forma layout container without spawning a separate window or WebGL context.

## Native Tawks workflow rendering (`forma-workflow`)

Bots on Tawks describe channel pages and lobby games as JSON [Workflows](../04-workflows.md) composed of semantic [Displays](../05-displays.md).

`forma-workflow` renders `WorkflowResource` payloads natively into `forma-core` nodes:

- **Full display coverage:** Text, headings, badges, cards, tables, charts, progress meters, buttons, forms/inputs, timers, embeds, share cards, grids and dialogs.
- **Reactive updates:** `mount_workflow_reactive(parent, wf_sig, on_action)` diffs/re-mounts live workflow state pushed over `/events` and dispatches user clicks straight to `workflow_action`.
- **Custom display hooks:** Host apps can register custom renderers (`set_custom_display_renderer`, `set_chat_embed_renderer`) for specialized displays such as embedded chat, video players or game canvases.

Any bot written with the Rust or TypeScript Tawks SDK works automatically in the Forma desktop client with zero client-side code.

## Headless layout testing & `forma-parity`

Because `forma-core` has no windowing dependency, full screens, modals, popovers and state transitions can be tested headlessly in milliseconds:

```rust
use forma_core::{compute_layout, reset_runtime, reset_ui, with_ui, ApproxTextMeasurer};

#[test]
fn counter_increments_headlessly() {
    reset_runtime();
    reset_ui();

    Counter::mount(CounterProps {
        title: forma_core::Prop::from("Test".to_string()),
    });

    with_ui(|ui| {
        compute_layout(ui, 1280.0, 800.0, &ApproxTextMeasurer);
    });
}
```

### Visual diffing & parity automation

- **`forma-parity`:** Renders screens offscreen via headless `wgpu`, compares pixel buffers against reference screenshots, and generates HTML visual-diff reports highlighting layout or color regressions.
- **`FORMA_PARITY_PORT` / `set_parity_navigator`:** Exposes a local automation bridge inside a running Forma app that navigates routes, runs UI steps, waits for `active_bg_count() == 0` (true async readiness), and captures exact PNG frames.

### Running the framework test suite

```sh
cd forma

# Fast crate unit & integration tests
cargo test -p forma-core -p forma-compiler -p forma-check -p forma-workflow -p forma-parity

# Desktop client end-to-end UI tests (single-threaded due to shared thread-local UI arena)
cargo test -p forma-tawks-preview -- --test-threads=1
```
