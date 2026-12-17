# Forma UI framework

**Forma** is the native Rust, GPU-accelerated UI framework that powers the Tawks desktop client. It replaces HTML, CSS, JavaScript and WebViews with a concise `.forma` component language that compiles at build time into pure Rust, fine-grained reactive signals, and a custom `wgpu` renderer.

Everything in Forma lives in `forma/` inside the [tawks-dev repository](https://github.com/timfeid/tawks-dev/tree/main/forma) under the MIT license.

## Why Forma

- **Zero WebView overhead.** No browser engine, no DOM serialization, no garbage collector pauses. A full chat, voice, video and workflow client idles at single-digit megabytes of GPU memory and runs smoothly behind games.
- **Fine-grained reactivity without a virtual DOM.** Component state compiles down to typed `Signal<T>` handles. When a signal changes, only the text node, class flag or branch that reads it updates.
- **Compile-time UI checking.** Unknown style classes, invalid tokens, misspelled variants, HTML tag traps and writes to read-only props or derived values fail at compile time with targeted diagnostics (`F000`–`F008`).
- **Native Tawks workflows.** `forma-workflow` renders the same server-driven `workflow-model` pages that bots already send to web and mobile, using native GPU primitives and zero client-side bot code.

## Workspace layout

| Crate | Purpose |
| --- | --- |
| `forma-core` | Fine-grained reactive signals (`Signal`, `create_memo`, `create_effect`), UI node tree, flexbox-like layout engine, design tokens, text selection/editing, focus and popover mechanics |
| `forma-compiler` | Parser, static checker (`F000`–`F008`) and Rust code generator for `.forma` component files |
| `forma-render` | Custom `wgpu` 2D/3D GPU renderer: glyph atlas, Lucide vector icons, YUV GPU video planes, spring/split-flap animations, multi-window popouts and offscreen headless capture |
| `forma-workflow` | Native Rust renderer for Tawks server-driven workflow pages (`workflow-model`) |
| `forma-bevy` | Bridge for embedding Bevy 3D GPU surfaces directly inside a Forma view |
| `forma-check` | Standalone CLI linter for `.forma` files |
| `forma-parity` | Headless visual diffing and HTML parity report generator |
| `editors/vscode-forma` | VS Code syntax highlighting extension for `.forma` files |

## Anatomy of a `.forma` component

A `.forma` file defines one strongly typed Rust component. Each top-level block is optional except `view`:

```rust
// Counter.forma — zero HTML, zero CSS, fine-grained Rust reactivity

props {
    title: String,
    bind open: bool,
}

state {
    count: i32 = 0,
    tags: Vec<String> = vec![
        "No HTML".into(),
        "No CSS".into(),
        "Pure Rust".into(),
    ],
}

derived {
    doubled: i32 = count * 2,
    is_high: bool = count >= 5,
}

effect {
    if count >= 10 {
        open = false;
    }
}

fn increment() {
    count += 1;
}

view {
    Col .shell {
        Col .card {
            Text(title) .heading
            Text("Count: {count}  (2x = {doubled})") .counter [high: is_high]

            Row .actions {
                Button("+1", on_press: increment) .btn
                Button("Reset", on_press: || count = 0) .btn .ghost
            }

            if count > 0 {
                Row .tags {
                    for tag in tags {
                        Text(tag) .badge
                    }
                }
            }
        }
    }
}

style {
    .shell {
        w: fill
        h: fill
        align: center
        justify: center
        bg: @surface.0
    }

    .card {
        w: 380
        pad: 24
        gap: 16
        bg: @surface.1
        radius: 14
        border: 1 @border.subtle
    }

    .heading {
        size: 22
        weight: 700
        color: @text.primary
    }

    .counter {
        size: 16
        color: @text.muted

        [high] {
            color: @amber.400
            weight: 700
        }
    }

    .actions { gap: 10 }

    .btn {
        pad: (9, 18)
        radius: 8
        size: 14
        weight: 600
        bg: @accent.blue
        color: #ffffff

        :hover { bg: @accent.blue_hover }
        :pressed { bg: @accent.green }
    }

    .ghost {
        bg: transparent
        border: 1 @border.default
        color: @text.primary

        :hover { bg: @surface.2 }
    }

    .tags { gap: 8 }
    .badge {
        pad: (4, 10)
        radius: 999
        size: 12
        bg: @surface.2
        color: @text.secondary
    }
}
```

### Blocks

| Block | Behavior |
| --- | --- |
| `props { ... }` | Inputs passed by the parent component. Plain props are read-only (`Prop<T>`); prefixing a prop with `bind` passes a mutable `Signal<T>` so parent and child share two-way state. |
| `state { ... }` | Local reactive state. Each entry becomes a `Signal<T>` created on mount; assignments like `count += 1` or `items.push(...)` automatically notify subscribers. |
| `derived { ... }` | Read-only computed values backed by reactive memos. Re-evaluate only when a signal read inside the expression changes. |
| `effect { ... }` | Side effects that run on mount and re-run whenever any signal read inside them updates. |
| `fn name(...) { ... }` | Helper functions with direct access to component props, state and derived values. |
| `view { ... }` | Declarative element tree with `if` / `else`, `for item in iter`, string interpolation (`"Count: {count}"`), classes (`.btn`), conditional variants (`[active: is_on]`) and event handlers (`on_press`, `on_change`, `on_submit`). |
| `style { ... }` | Component-scoped stylesheet compiled into static `StyleSheet` rules, pseudo-states (`:hover`, `:pressed`, `:focus`) and named variants (`[high]`). |

### Built-in view elements

Forma deliberately has no HTML tags (`div`, `span`, `p` are rejected with `F007`). Views are composed from 12 layout and UI primitives plus any PascalCase Rust/Forma component:

| Element | Role |
| --- | --- |
| `Col` | Vertical flex container |
| `Row` | Horizontal flex container (supports `wrap: true`) |
| `Stack` | Overlapping layered container (z-stacked children) |
| `Scroll` | Vertical/horizontal scrollable container with smooth wheel & trackpad physics |
| `Overlay` | Full-viewport modal/dialog layer rendered above the main scene |
| `Popover` | Anchor-positioned floating layer (`side: "top" \| "bottom" \| "left" \| "right"`, `on_dismiss`) |
| `Text` | Styled text leaf with `{expr}` interpolation, wrapping, ellipsis and selection |
| `Icon` | Vector Lucide icon rendered cleanly at any DPI (`Icon("gamepad-2")`) |
| `Image` | Async-decoded GPU texture (`http://`, `https://`, `data:`, embedded bytes or file path) |
| `Button` | Interactive pressable button (`Button("Save", on_press: ...)`) |
| `Input` | Single- or multi-line text input with native clipboard, drag selection, word/line selection and IME support |
| `Slot` | Placeholder for child content passed by a parent component |

### Styling & design tokens

Style rules are scoped to their component and compiled into compact Rust `StylePatch` structs—there is no runtime CSS parser or selector cascade.

- **Sizing & spacing:** `w` / `h` accept pixels (`380`), `fill`, `auto`, or percentages (`50%`); `pad` takes `all`, `(y, x)`, or `(top, right, bottom, left)`; `gap` sets spacing between children; `align` and `justify` control cross/main axis alignment.
- **Appearance:** `bg`, `color`, `radius`, `border: <width> <color>`, `opacity`, `size`, `weight`, `overflow: clip | scroll | visible`, `cursor`.
- **States & variants:** `:hover`, `:pressed`, `:focus` apply automatically on pointer/keyboard interaction; named variants like `[active]` toggle when `[active: expr]` is truthy in `view`.
- **Design tokens:** Prefix shared palette tokens with `@`:
  - Core tokens: `@surface.0`–`@surface.3`, `@backdrop`, `@border.subtle`, `@border.default`, `@border.focus`, `@text.primary`, `@text.secondary`, `@text.muted`, `@accent.blue`, `@accent.blue_hover`, `@accent.green`, `@accent.green_hover`, `@accent.red`, `@accent.red_hover`, `@amber.400`.
  - Tawks theme tokens: `@tawks.black`, `@tawks.bg`, `@tawks.sidebar`, `@tawks.card`, `@tawks.tile`, `@tawks.hover`, `@tawks.active`, `@tawks.border`, `@tawks.border_strong`, `@tawks.primary`, `@tawks.primary_fg`, `@tawks.fg`, `@tawks.muted`, `@tawks.dim`.

## Compiling `.forma` files

`forma-compiler` runs inside your crate's `build.rs` and writes standard Rust modules into `OUT_DIR`:

```rust
// build.rs
use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=src/Counter.forma");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let src = PathBuf::from("src/Counter.forma");
    let dst = out_dir.join("counter.rs");

    if let Err(err) = forma_compiler::compile_file("Counter", &src, &dst) {
        eprintln!("\n{err}");
        panic!("forma compilation failed");
    }
}
```

Include the generated module in `src/main.rs` and mount it with typed props:

```rust
mod counter {
    include!(concat!(env!("OUT_DIR"), "/counter.rs"));
}

use counter::{Counter, CounterProps};
use forma_core::Prop;

Counter::mount(CounterProps {
    title: Prop::from("Forma Counter".to_string()),
    open: forma_core::create_signal(true),
});
```

### Static checker diagnostics (`forma-check`)

Run `cargo run -p forma-check -- path/to/components` (or let `build.rs` check automatically) to catch mistakes before `rustc` even runs:

| Code | Severity | Meaning |
| --- | --- | --- |
| `F000` | Error | Syntax or parse error in a `.forma` file |
| `F001` | Error | Unknown style class referenced in `view` (includes closest-match suggestion) |
| `F002` | Warning | Style class declared in `style` is never used in `view` |
| `F003` | Error | Variant `[name]` used in `view` is not declared on any of that element's classes |
| `F004` | Error | Invalid style property name or value type |
| `F005` | Error | Unknown `@token` name |
| `F006` | Error | Attempt to mutate a read-only `derived` value or non-`bind` prop |
| `F007` | Error | Unknown view element (including HTML tags like `div` or `span`) |
| `F008` | Error | Invalid Rust expression or statement inside `state`, `derived`, `effect`, `fn`, or `view` |

## Reactive runtime & threading (`forma-core`)

Forma's reactive graph is single-threaded on the UI thread for zero lock contention, paired with an explicit background bridge for async/blocking work:

- `create_signal(initial)` / `.get()` / `.get_untracked()` / `.set(val)` / `.update(|v| ...)` — fine-grained reactive values.
- `create_memo(|| ...)` — cached derived computation.
- `create_effect(|| ...)` — re-runs automatically when tracked signals change; returns a cleanup handle.
- `on_cleanup(|| ...)` — runs when an owning component or branch unmounts (cancelling timers, WebRTC loops, or subscriptions).
- `spawn_bg(|| ...)` + `post_ui_task(|| ...)` — runs network, audio, decoding or file I/O off the UI thread and marshals results safely back onto the UI loop without stalling frames.

## GPU renderer (`forma-render`)

`forma-render` draws the laid-out `forma-core` tree directly on the GPU via `wgpu` (Metal on macOS, DX12/Vulkan on Windows, Vulkan on Linux):

- **Text & icons:** SDF/atlas glyph caching for embedded variable fonts (`Inter`, `Noto Sans`, `IBM Plex Mono`) plus crisp vector Lucide icons.
- **Media & canvases:** Direct GPU YUV video planes for LiveKit streams and media playback, plus arbitrary RGBA canvas buffers (`el_canvas` / `update_canvas_rgba`) used by the emulator and 3D views.
- **Secondary windows:** Native popout windows (such as detached video streams) sharing the same renderer architecture.
- **Dirty-driven redraw:** Frames only re-render when reactive state, input, video frames or active animations change—keeping idle CPU/GPU usage near zero.

## Rendering Tawks workflows natively (`forma-workflow`)

Bots on Tawks describe pages using [Workflows](04-workflows.md) and [Displays](05-displays.md). `forma-workflow` takes the exact `WorkflowResource` JSON returned by `workflow_start` and `/events` updates and mounts native Forma nodes for every display block—tables, charts, cards, buttons, forms, timers, embeds, share cards and modals—routing user actions straight back to `workflow_action`.

This means any bot you write with the Rust or TypeScript SDK automatically runs natively inside the Forma desktop client without writing a single line of client UI code.

## Headless testing & visual parity

Because layout and reactivity live in `forma-core` without requiring a windowing system, entire screens and interactions can be tested headlessly in milliseconds:

```rust
forma_core::reset_runtime();
forma_core::reset_ui();

Counter::mount(CounterProps {
    title: Prop::from("Test".to_string()),
    open: forma_core::create_signal(true),
});

forma_core::with_ui(|ui| {
    forma_core::compute_layout(ui, 1280.0, 800.0, &forma_core::ApproxTextMeasurer);
});
```

`forma-parity` extends this with headless `wgpu` offscreen screenshots and pixel-diff reports to compare Forma builds across platforms or against reference captures.

Next: see [Forma desktop client](10-forma-client.md) for how the native Tawks app is built on top of Forma.
