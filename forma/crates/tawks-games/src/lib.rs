//! Isolated Tawks native games & controller crate:
//! - `game_controls`: `gilrs` hardware gamepad + remappable keyboard/controller bindings & Controls modal
//! - `arcade_3d` & `arcade_engines`: all 8 native arcade game engines
//! - `minigame_canvas`: live `PartyCanvas` (26 Tawkathon classics) & `MadeCanvas` (3D Builder games)
//! - `remote_play`: native `libwebrtc` Remote Play emulator streaming (PS1/PS2/PS3/N64/SNES/GB/PC/CS)

pub mod arcade_3d;
pub mod arcade_engines;
pub mod game_controls;
pub mod hid_instruments_macos;
pub mod minigame_canvas;
pub mod party_client;
pub mod remote_play;
pub mod tawkathon_native;
pub mod x360w_macos;
