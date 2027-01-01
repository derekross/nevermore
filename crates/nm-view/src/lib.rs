//! What Nevermore shows for an event, worked out once for every app:
//! column rows ([`rows`]), parsed note text ([`content`]) and typed cards
//! for kinds beyond notes ([`kinds`]). Pure functions over events; the
//! desktop (Qt) and Android (Compose) apps only draw the results.

pub mod alerts;
pub mod column;
pub mod constellation;
pub mod content;
pub mod emoji;
pub mod kinds;
pub mod markdown;
pub mod notices;
pub mod published;
pub mod rows;
pub mod state;
pub mod widgets;
