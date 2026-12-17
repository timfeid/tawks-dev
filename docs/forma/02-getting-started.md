# Getting started

This guide gets you from a fresh clone of `tawks-dev` to running the starter app, creating your own `.forma` component, checking it with `forma-check`, and running the full Tawks desktop client.

## Prerequisites

- **Rust stable** (`rustup` / `cargo`)
- **macOS:** Xcode Command Line Tools (`xcode-select --install`)
- **Windows:** Visual Studio Build Tools with the C++ desktop workload
- **Linux (Ubuntu/Debian):** native windowing, audio, input and tray development libraries:

```sh
sudo apt-get install -y \
  pkg-config libssl-dev libasound2-dev libudev-dev libxdo-dev \
  libx11-dev libxi-dev libxrandr-dev libxcursor-dev \
  libxkbcommon-dev libxkbcommon-x11-dev \
  libgtk-3-dev libayatana-appindicator3-dev
```

## Run the starter app

```sh
git clone https://github.com/timfeid/tawks-dev.git
cd tawks-dev/forma

cargo run -p forma-counter
```

`forma-counter` compiles `examples/counter/src/Counter.forma` during `build.rs`, links it into a native Rust binary and opens a GPU-rendered window.

## Create a project with `.forma` components

### 1. Dependencies (`Cargo.toml`)

Add `forma-core` and `forma-render` as normal dependencies and `forma-compiler` as a build dependency:

```toml
[package]
name = "my-forma-app"
version = "0.1.0"
edition = "2021"

[dependencies]
forma-core = { path = "../crates/forma-core" }
forma-render = { path = "../crates/forma-render" }

[build-dependencies]
forma-compiler = { path = "../crates/forma-compiler" }
```

### 2. Write a component (`src/Hello.forma`)

```rust
props {
    heading: String,
}

state {
    clicks: i32 = 0,
}

derived {
    excited: bool = clicks >= 5,
}

fn bump() {
    clicks += 1;
}

view {
    Col .shell {
        Col .card {
            Text(heading) .title
            Text("Clicked {clicks} times") .subtitle [hot: excited]
            Row .bar {
                Button("Click me", on_press: bump) .primary
                if clicks > 0 {
                    Button("Reset", on_press: || clicks = 0) .ghost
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
        w: 360
        pad: 24
        gap: 14
        bg: @surface.1
        radius: 14
        border: 1 @border.subtle
    }
    .title {
        size: 20
        weight: 700
        color: @text.primary
    }
    .subtitle {
        size: 14
        color: @text.muted
        [hot] {
            color: @tawks.primary
            weight: 600
        }
    }
    .bar { gap: 10 }
    .primary {
        pad: (9, 16)
        radius: 8
        size: 14
        weight: 600
        bg: @accent.blue
        color: #ffffff
        animate: 120ms
        :hover { bg: @accent.blue_hover }
        :pressed { scale: 0.97 }
    }
    .ghost {
        pad: (9, 14)
        radius: 8
        size: 14
        bg: transparent
        border: 1 @border.default
        color: @text.primary
        :hover { bg: @surface.2 }
    }
}
```

### 3. Compile `.forma` files in `build.rs`

```rust
use std::env;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=src/Hello.forma");
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let src = PathBuf::from("src/Hello.forma");
    let dst = out_dir.join("hello.rs");

    if let Err(err) = forma_compiler::compile_file("Hello", &src, &dst) {
        eprintln!("\n{err}");
        panic!("forma compilation failed");
    }
}
```

For multi-component apps, loop over `src/components/*.forma`, compile each file to `OUT_DIR`, and emit `cargo:rerun-if-changed` for every file—that is exactly how `examples/tawks_preview/build.rs` handles dozens of components.

### 4. Mount and launch (`src/main.rs`)

```rust
mod hello {
    include!(concat!(env!("OUT_DIR"), "/hello.rs"));
}

use forma_core::Prop;
use hello::{Hello, HelloProps};

fn main() {
    forma_render::run_app("My Forma App", 960.0, 640.0, || {
        Hello::mount(HelloProps {
            heading: Prop::from("Hello, Forma".to_string()),
        });
    });
}
```

## Lint and inspect codegen with `forma-check`

Run `forma-check` on any `.forma` file to validate syntax, classes, variants, theme tokens and read-only mutations without waiting for a full Rust build:

```sh
# Check one or more .forma files
cargo run -p forma-check -- examples/counter/src/Counter.forma

# Also print the generated Rust module to stdout
cargo run -p forma-check -- examples/counter/src/Counter.forma --emit-rs
```

## Editor support (VS Code)

The `forma/editors/vscode-forma` directory ships a TextMate grammar and language configuration for `.forma` files (comment toggling, bracket matching, highlighting for `props`, `state`, `derived`, `effect`, `view`, `style`, `@tokens`, `[variants]`, and embedded Rust expressions).

Install it locally by symlinking or copying `forma/editors/vscode-forma` into `~/.vscode/extensions/vscode-forma` and reloading VS Code.

## Run the Tawks desktop client

```sh
cd tawks-dev/forma
cargo run --release -p forma-tawks-preview
```

Use `--release` for smooth 60 FPS video decoding, live audio DSP and emulator playback. See [Tawks desktop client](07-desktop-client.md) for all environment flags and subsystems.
