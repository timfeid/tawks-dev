//! Rich presence: the status a game reports while someone plays it, how it is
//! checked, and the local receivers the desktop app runs to collect it from
//! our own games and from games that speak Discord's RPC protocol.

pub mod codec;
pub mod first_party;
pub mod mapping;
pub mod nhl;
pub mod schema;

#[cfg(feature = "receiver")]
pub mod arrpc;
#[cfg(feature = "receiver")]
pub mod hub;
#[cfg(feature = "receiver")]
pub mod ipc;
#[cfg(feature = "receiver")]
pub mod run;
#[cfg(feature = "receiver")]
pub mod session;

pub use schema::*;
