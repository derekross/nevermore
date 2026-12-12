//! Trust and safety for Nevermore. Pure functions over events; the core
//! feeds them what's in the store and the UI shows the results.
//!
//! - [`wot`]: web-of-trust scores from contact lists (you → follows → their follows).
//! - [`attest`]: attestations (kind 31871) that an account was compromised or
//!   moved to a new key, weighed by your web of trust (BitFest 2026 talk).
//! - [`spam`]: cheap heuristics (duplicates, hashtag stuffing, instant replies,
//!   reports from people you follow).
//! - [`verdict`]: combines them into one verdict per author for a context.
//! - [`provider`]: where scores come from (your graph, NIP-85 rank cards, …).

pub mod attest;
pub mod nspam;
pub mod provider;
pub mod spam;
pub mod verdict;
pub mod wot;
