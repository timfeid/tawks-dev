# Publishing Tawks Forma Native to Android & iOS

Forma renders directly through Rust `winit` + `wgpu` (Vulkan on Android, Metal on iOS) with zero WebView overhead and full native touch, swipe, inertial scroll, and responsive `< 768px` phone layout parity.

## Testing Phone Mode Locally on Desktop

Run the exact `390x844` iPhone viewport interactively (or resize the desktop window below `768px` at any time):

```bash
FORMA_VIEWPORT=390x844 ./target/release/forma-tawks-preview
```

Run automated `390x844` mobile pixel-for-pixel visual diffs against `https://tawks.app`:

```bash
python3 tools/pixel_diff.py /tmp/mobile_diff Mobile-Linkup Mobile-Railyard Mobile-Store Mobile-Trophies Mobile-Skyline Mobile-Settings-Account
```

## Mobile Capabilities Built In

- **Responsive `< 768px` Shell (`App.forma`)**: Compact `44px` mobile header bar (`Menu` / Channel Quick Switcher / `Members` / `Settings`), slide-over Left Sidebar Drawer (`DmRail` + `ChannelSidebar` + `ProfileFooter`), slide-over Right Userlist Drawer, auto-close on navigation.
- **Native Touch Engine (`forma-render`)**: Full `WindowEvent::Touch` pipeline — tap press/cancel-on-scroll, 1:1 finger scroll with exponential inertial momentum, left/right edge-swipe gestures (`swipe-right` / `swipe-left`) matching `tawks.app`'s `swipeReveal`, and canvas drag isolation (`on_canvas`) so Snakebite, Railyard, Wordwheel, Dots, and 3D Arcade strokes never trigger accidental scrolling.
- **Mobile Settings Drill-Down (`settings.rs`)**: Exact `settings-dialog.svelte` mobile UX — full-width Settings list drilling into full-width panel pages with `← Back` navigation.
- **Adaptive Game & Store Stages**: Snakebite, Railyard, Dots, Arcade 3D stages, Store hero card, and 3D Trophy Studio adapt cleanly to `390px` viewports without horizontal clipping.
- **Sandbox-Safe Session Storage (`stack.rs`)**: `session.json` resolves `FORMA_DATA_DIR` → `HOME` → `XDG_DATA_HOME` → `std::env::temp_dir()`.

## Packaging Targets

### Android (Google Play — AAB / APK)
1. Install Android NDK (`r26+`), `rustup target add aarch64-linux-android armv7-linux-androideabi`, and `cargo install cargo-apk`.
2. Export a `cdylib` entry (`#[no_mangle] fn android_main(app: AndroidApp)`) calling `forma_render::run_app` with `winit::platform::android::EventLoopBuilderExtAndroid` and set `FORMA_DATA_DIR` to `app.internal_data_path()`.
3. Build signed bundle: `cargo apk build --release --target aarch64-linux-android` (or `bundletool` for Play Store `.aab`).

### iOS (Apple App Store — IPA)
1. On macOS with Xcode installed: `rustup target add aarch64-apple-ios`.
2. Set `FORMA_DATA_DIR` to `NSSearchPathForDirectoriesInDomains(.applicationSupportDirectory, .userDomainMask, true)` and bundle the compiled binary inside an Xcode iOS App target linking `Metal`, `QuartzCore`, `UIKit`, `AVFoundation`, and `CoreAudio`.
3. Archive and upload via Xcode Organizer / `xcrun altool` to TestFlight & App Store Connect.
