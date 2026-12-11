//! Nests audio rooms (NIP-53 kind 30312) over Media over QUIC.
//!
//! A room lives at `<streaming>/nests/30312:<host>:<d>` on a MoQ relay.
//! Each speaker publishes one broadcast named by their hex pubkey: a hang
//! catalog (`catalog.json`) and an Opus audio track. Listeners subscribe to
//! every announced speaker, decode, and mix.
//!
//! This crate knows nothing about Nostr signing: callers hand it a JWT
//! (from moq-auth, see [`auth`]) and PCM in or out.

pub mod auth;
pub mod codec;
#[cfg(feature = "device")]
pub mod device;
pub mod room;

pub use room::{Joined, RoomEvent, join};

/// 48 kHz mono, 20 ms frames: what Nests speaks.
pub const SAMPLE_RATE: u32 = 48_000;
pub const FRAME: usize = 960;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Auth(String),
    #[error("couldn't reach the room: {0}")]
    Connect(String),
    #[error("audio: {0}")]
    Audio(String),
    #[error("{0}")]
    Moq(String),
}

pub type Result<T> = std::result::Result<T, Error>;
