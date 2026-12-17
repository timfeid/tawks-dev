# Reactivity & runtime

`forma-core` is the platform-independent heart of Forma. It implements a fine-grained reactive graph, a retained UI node tree, a flexbox-like layout engine and a thread-safe background bridge—with zero windowing or GPU dependencies so it can be embedded or unit-tested anywhere.

## Fine-grained signals

Unlike virtual-DOM frameworks that re-run entire component trees and diff output, Forma tracks exact dependencies between signals and the effects that read them.

```rust
use forma_core::{batch, create_effect, create_memo, create_signal};

let count = create_signal(0i32);
let doubled = create_memo(move || count.get() * 2);

create_effect(move || {
    println!("count = {}, doubled = {}", count.get(), doubled.get());
});

count.set(1);                    // notifies only subscribers of `count`
count.update(|v| *v += 1);       // in-place mutation

// Coalesce multiple updates into a single reactive flush:
batch(|| {
    count.set(10);
    count.update(|v| *v += 5);
});
```

### Core reactive primitives

| API | Description |
| --- | --- |
| `create_signal(initial)` | Creates a `Copy` handle `Signal<T>` stored in the UI-thread reactive arena |
| `.get()` / `.get_untracked()` | Reads the current value (subscribing the active effect/memo, or reading without subscribing) |
| `.set(val)` / `.update(\|v\| ...)` | Updates the value and schedules dependent memos/effects |
| `create_memo(\|\| ...)` | Creates a cached derived `Memo<T>` that only recomputes when its dependencies change |
| `create_effect(\|\| ...)` | Runs immediately and re-runs whenever tracked signals update |
| `batch(\|\| ...)` | Defers effect flushes until the closure returns, preventing intermediate redraws |
| `Prop<T>` | Unified read-only prop wrapper accepting either a static `T` or a reactive `Signal<T>` |

## Scopes, cleanup & context

Every `if` branch, `for` item and mounted component runs inside a reactive `ScopeId`:

- **`create_scope` / `dispose_scope`:** Creates a child ownership scope. Disposing a scope automatically tears down every nested effect, child scope and cleanup callback inside it.
- **`on_cleanup(\|\| ...)`:** Registers a destructor on the current scope—ideal for cancelling background threads (`Arc<AtomicBool>`), disconnecting WebRTC handles, or unsubscribing from event streams when a view unmounts.
- **`provide_context(val)` / `use_context::<T>()`:** Passes shared state (themes, active session handles, router signals) down a subtree without prop drilling.

```rust
use forma_core::on_cleanup;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

let alive = Arc::new(AtomicBool::new(true));
let alive_drop = alive.clone();
on_cleanup(move || {
    alive_drop.store(false, Ordering::Relaxed);
});
```

## Background work & UI-thread marshaling

Forma's reactive arena and `UiTree` are single-threaded on the UI thread for zero lock contention during layout and painting. Blocking I/O, HTTP calls, WebSockets, audio DSP and video decoding run on background threads and post updates back onto the UI loop:

```rust
use forma_core::{create_signal, post_ui_task, spawn_bg};

let status = create_signal("Idle".to_string());

spawn_bg(move || {
    let result = fetch_from_server();
    post_ui_task(move || {
        status.set(result);
    });
});
```

- `spawn_bg` increments `active_bg_count()` while the task runs (which headless test harnesses use as a true readiness barrier) and automatically wakes the UI event loop when `post_ui_task` queues work.
- Never touch `Signal<T>` or `with_ui` directly from a background thread—always wrap UI mutations in `post_ui_task`.

## Building imperative Rust widgets (`with_ui`)

Most views are written in `.forma`, but specialized views—like the native emulator stage, 3D canvases, workflow renderer or custom virtualized lists—can construct nodes directly in Rust and still be mounted from `.forma` as a PascalCase component:

```rust
use forma_core::{
    el_button, el_col, el_text, with_ui, NodeId, Prop, StylePatch, StyleRule, StyleSheet, Size,
};

pub struct StatusBadge;
pub struct StatusBadgeProps {
    pub label: Prop<String>,
}

impl StatusBadge {
    pub fn mount(props: StatusBadgeProps) -> NodeId {
        let root = el_col();
        Self::mount_into(root, props)
    }

    pub fn mount_into(parent: NodeId, props: StatusBadgeProps) -> NodeId {
        let lbl = el_text(props.label.get());
        with_ui(|ui| {
            if !ui.has_rule("StatusBadge::lbl") {
                ui.register_sheet(StyleSheet {
                    rules: vec![StyleRule {
                        class: "StatusBadge::lbl",
                        base: StylePatch {
                            w: Some(Size::Fit),
                            font_size: Some(12.0),
                            ..Default::default()
                        },
                        hover: None,
                        pressed: None,
                        focus: None,
                        variants: vec![],
                    }],
                });
            }
            ui.add_class(lbl, "StatusBadge::lbl");
            ui.append_child(parent, lbl);
        });
        lbl
    }
}
```

### Node constructors & structural helpers

- Containers: `el_col()`, `el_row()`, `el_stack()`, `el_scroll()`, `el_overlay()`, `el_popover(side)`, `el_slot()`
- Leaves: `el_text(s)`, `el_button(s)`, `el_icon(name)`, `el_image(uri)`, `el_input()`, `el_canvas(key, w, h)`
- Dynamic regions: `mount_if(parent, cond, then_fn, else_fn)`, `mount_for(parent, items_fn, render_item)`

## Keyboard routing, focus & responsive hooks

Forma provides layered keyboard interception so global shortcuts (`Cmd+K` search, push-to-talk, modal Escape) never fight text inputs:

- `set_global_key_handler` — app-wide shortcuts
- `set_scoped_key_handler` / `clear_scoped_key_handler` — active view or game-specific keybinds
- `set_composer_key_handler` / `clear_composer_key_handler` — chat composer autocomplete, Up-arrow edit-last, Shift+Enter newline
- `set_key_capture_handler` / `clear_key_capture_handler` — keybind remapping modal capture
- `focus_first_input()` — moves focus into the first `Input` inside a newly opened dialog

For responsive layouts and native subview synchronization (such as embedding a platform `WKWebView` over a Forma slot), `forma-core` exposes `MOBILE_BREAKPOINT_PX` (`768.0`) and `register_frame_sync(|tree, logical_w, logical_h| ...)`.
