//! The NIP-89 `client` tag: events Nevermore publishes say they came from
//! Nevermore (`["client", "Nevermore"]`), unless the user turns it off.
//!
//! Never added where it would reveal which app someone uses in a private or
//! machine-to-machine context: NIP-17/59 DMs (rumor, seal, gift wrap),
//! NIP-46 signer traffic, NIP-42/98 auth, NIP-47 wallet requests, and
//! ephemeral events.

use nostr_sdk::prelude::*;

pub const CLIENT_NAME: &str = "Nevermore";

/// Nevermore's NIP-89 handler event (kind 31990), once it's published:
/// (author pubkey hex, `d`, relay hint). The client tag then points at it.
/// Set this after signing and publishing `nevermore --handler-event`.
pub const HANDLER: Option<(&str, &str, &str)> =
    Some(("6e479b7a5671f58a7a5d04ecedb00c1345b8918a8f8e270dc807ddb2818dba28", HANDLER_D, ""));
/// The handler's `d`.
pub const HANDLER_D: &str = "nevermore";

/// Kinds Nevermore can open and show, for its handler event.
pub const HANDLED_KINDS: [u16; 22] = [
    0, 1, 6, 16, 20, 21, 22, 1068, 1111, 1222, 9802, 30023, 30311, 30312, 30402, 30617, 31922, 31923, 34235, 34236,
    39089, 30777,
];

/// The unsigned handler event (NIP-89 kind 31990) announcing Nevermore:
/// which kinds it shows, and how to open them. Signed by whoever
/// publishes Nevermore.
pub fn handler_event(author: PublicKey) -> UnsignedEvent {
    handler_builder().finalize_unsigned(author)
}

/// The handler event's builder (see [`handler_event`]).
pub fn handler_builder() -> EventBuilder {
    let meta = serde_json::json!({
        "name": CLIENT_NAME,
        "display_name": CLIENT_NAME,
        "about": "An assistant powered Nostr desktop client with columns and web of trust.",
    });
    let mut tags = vec![Tag::identifier(HANDLER_D), Tag::parse(["alt", "Nostr app: Nevermore"]).expect("tag")];
    for k in HANDLED_KINDS {
        tags.push(Tag::parse(["k", &k.to_string()]).expect("tag"));
    }
    // Desktop app: links open through the nostr: scheme it registers.
    for (kind, path) in [
        ("npub", "nostr:<bech32>"),
        ("nevent", "nostr:<bech32>"),
        ("naddr", "nostr:<bech32>"),
        ("note", "nostr:<bech32>"),
        ("nprofile", "nostr:<bech32>"),
    ] {
        tags.push(Tag::parse(["desktop", path, kind]).expect("tag"));
    }
    EventBuilder::new(Kind::from(31990), meta.to_string()).tags(tags)
}

fn client_tag() -> Tag {
    match HANDLER {
        Some((pk, d, "")) => Tag::parse(["client", CLIENT_NAME, &format!("31990:{pk}:{d}")]).expect("valid tag"),
        Some((pk, d, relay)) => {
            Tag::parse(["client", CLIENT_NAME, &format!("31990:{pk}:{d}"), relay]).expect("valid tag")
        }
        None => Tag::parse(["client", CLIENT_NAME]).expect("valid tag"),
    }
}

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
    // The handler event itself doesn't name a client.
    if !enabled
        || private_kind(unsigned.kind)
        || unsigned.kind.as_u16() == 31990
        || unsigned.tags.iter().any(|t| t.kind() == "client")
    {
        return unsigned;
    }
    let tag = client_tag();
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
        e.tags
            .iter()
            .any(|t| t.as_slice().first().map(String::as_str) == Some("client") && t.as_slice()[1] == "Nevermore")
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
    fn the_handler_event_lists_what_nevermore_shows() {
        let e = handler_event(Keys::generate().public_key());
        assert_eq!(e.kind.as_u16(), 31990);
        assert!(e.tags.iter().any(|t| t.as_slice() == ["d", HANDLER_D]));
        assert!(e.tags.iter().any(|t| t.as_slice() == ["k", "1"]));
        assert!(!has_client(&add_client_tag(e.clone(), false)));
        assert!(serde_json::from_str::<serde_json::Value>(&e.content).is_ok());
    }

    #[test]
    fn client_tags_point_at_the_handler() {
        let e = add_client_tag(unsigned(1), true);
        let tag = e.tags.iter().find(|t| t.kind() == "client").unwrap();
        if let Some((pk, d, _)) = HANDLER {
            assert_eq!(tag.as_slice().get(2).map(String::as_str), Some(format!("31990:{pk}:{d}").as_str()));
            assert!(PublicKey::from_hex(pk).is_ok());
        }
    }

    #[test]
    fn the_setting_turns_it_off() {
        assert!(!has_client(&add_client_tag(unsigned(1), false)));
    }
}
