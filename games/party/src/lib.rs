//! Party: real-time minigames for lobbies. The roster, the room cycle and the
//! minigame trait are shared so the minigames and the party board can reuse
//! them: Bumper Balls on a shrinking platform and Paint Blasters in first
//! person.

pub mod auth;
pub mod balloon;
pub mod blueprints;
pub mod blueprints_catalog;
pub mod board;
mod buzzer;
pub mod coins;
pub mod city_arrest;
pub mod classic;
pub mod city_slip;
pub mod city_buildings;
pub mod city_heist;
pub mod city_life;
pub mod city_map;
pub mod coven;
pub mod design;
pub mod diner;
pub mod landlord;
pub mod lastfloor;
pub mod crumble;
pub mod dodgeball;
pub mod echo;
pub mod feedback;
pub mod fpmove;
pub mod fuse;
pub mod flux_skip;
pub mod gallery;
pub mod ghosts;
pub mod glass;
pub mod ground;
mod hill;
pub mod ledge;
pub mod lineup;
pub mod memory;
pub mod matchmaking;
pub mod awards;
pub mod milestones;
pub mod stakes;
pub mod minecart;
pub mod mugshot;
pub mod bout;
pub mod bridgecrew;
pub mod paint_variant;
pub mod potato;
pub mod protocol;
pub mod quic;
pub mod race;
pub mod ranked;
pub mod redlight;
pub mod rising;
pub mod relay;
pub mod room;
pub mod roster;
pub mod runtime;
pub mod server;
pub mod shooter;
pub mod snapdelta;
pub mod speedball;
pub mod stencil;
pub mod sumo;
pub mod table;
pub mod tank;
pub mod teeter;
pub mod rime;
pub mod powder;
pub mod pet_arena;
pub mod tug;
pub mod soccer;
pub mod hockey;
pub mod basketball;
pub mod football;
pub mod volleyball;
pub mod jetski;
pub mod kart;
pub mod tennis;
pub mod workflows;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod coven_socket_tests;
#[cfg(test)]
mod voice_socket_tests;
#[cfg(test)]
mod recording_socket_tests;
#[cfg(test)]
mod board_map_tests;
#[cfg(test)]
mod sandbox_costume_tests;

pub use server::{PartyConfig, PartyServer, RecorderStatus, SessionRecorder};

#[cfg(test)]
mod feedback_delivery_tests;
#[cfg(test)]
mod party_sim_tests;
