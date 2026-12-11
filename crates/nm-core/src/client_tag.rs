//! The NIP-89 `client` tag: events Nevermore publishes say they came from
//! Nevermore (`["client", "Nevermore"]`), unless the user turns it off.
//!
//! Never added where it would reveal which app someone uses in a private or
//! machine-to-machine context: NIP-17/59 DMs (rumor, seal, gift wrap),
//! NIP-46 signer traffic, NIP-42/98 auth, NIP-47 wallet requests, and
//! ephemeral events.

use nostr_sdk::prelude::*;

pub const CLIENT_NAME: &str = "Nevermore";

/// Kinds that must never carry a client tag.
fn private_kind(kind: Kind) -> bool {
    matches!(
        kind.as_u16(),
        13 | 14 | 15 | 1059 | 10050   // NIP-17 / NIP-59 private messages
            | 24133                   // NIP-46 signer
            | 22242 | 27235           // NIP-42 relay auth, NIP-98 HTTP auth
            | 23194 | 23195 | 13194 // NIP-47 wallet
            | 31234 | 1234 | 10013 // NIP-37 drafts, private relay list
    ) || kind.is_ephemeral()
}

/// Add `["client", "Nevermore"]` to an outgoing event if appropriate and not
/// already present. Call before signing.
pub fn add_client_tag(mut unsigned: UnsignedEvent, enabled: bool) -> UnsignedEvent {
    if !enabled || private_kind(unsigned.kind) || unsigned.tags.iter().any(|t| t.kind() == "client") {
        return unsigned;
    }
    let tag = Tag::parse(["client", CLIENT_NAME]).expect("valid tag");
    let mut tags = unsigned.tags.to_vec();
    tags.push(tag);
    unsigned.tags = Tags::from_list(tags);
    unsigned.id = None; // the id covers the tags
    unsigned
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unsigned(kind: u16) -> UnsignedEvent {
        EventBuilder::new(Kind::from(kind), "hi").finalize_unsigned(Keys::generate().public_key())
    }

    fn has_client(e: &UnsignedEvent) -> bool {
        e.tags.iter().any(|t| t.as_slice() == ["client", "Nevermore"])
    }

    #[test]
    fn public_notes_get_the_tag_once() {
        let e = add_client_tag(unsigned(1), true);
        assert!(has_client(&e));
        let again = add_client_tag(e, true);
        assert_eq!(again.tags.iter().filter(|t| t.kind() == "client").count(), 1);
    }

    #[test]
    fn private_and_auth_kinds_never_get_it() {
        for kind in [14, 13, 1059, 24133, 27235, 22242, 23194] {
            assert!(!has_client(&add_client_tag(unsigned(kind), true)), "kind {kind}");
        }
    }

    #[test]
    fn the_setting_turns_it_off() {
        assert!(!has_client(&add_client_tag(unsigned(1), false)));
    }
}
