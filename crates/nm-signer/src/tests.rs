use super::*;

// Throwaway keys stand in for a signer here; they are never a real identity.
fn unsigned(keys: &Keys, content: &str) -> UnsignedEvent {
    EventBuilder::new(Kind::TextNote, content)
        .tags([Tag::hashtag("nostr")])
        .custom_created_at(Timestamp::from_secs(1_765_000_000))
        .finalize_unsigned(keys.public_key())
}

#[test]
fn accepts_the_event_that_was_asked_for() {
    let k = Keys::generate();
    let req = unsigned(&k, "hello");
    let signed = req.clone().finalize(&k).unwrap();
    assert!(check_signed(&req, &signed).is_ok());
}

#[test]
fn refuses_altered_content_or_timestamp() {
    let k = Keys::generate();
    let req = unsigned(&k, "hello");

    let other = unsigned(&k, "goodbye").finalize(&k).unwrap();
    assert!(matches!(check_signed(&req, &other), Err(SignerError::Tampered("different content"))));

    let later = EventBuilder::new(Kind::TextNote, "hello")
        .tags([Tag::hashtag("nostr")])
        .custom_created_at(Timestamp::from_secs(1_765_000_999))
        .finalize_unsigned(k.public_key())
        .finalize(&k)
        .unwrap();
    assert!(matches!(check_signed(&req, &later), Err(SignerError::Tampered("different timestamp"))));
}

#[test]
fn refuses_a_different_author() {
    let (me, them) = (Keys::generate(), Keys::generate());
    let req = unsigned(&me, "hello");
    let signed = unsigned(&them, "hello").finalize(&them).unwrap();
    assert!(matches!(check_signed(&req, &signed), Err(SignerError::Tampered("different author"))));
}

#[test]
fn nostrconnect_link_has_relay_secret_and_name() {
    let p = request_connection(&["wss://relay.example.com"], "Nevermore", DEFAULT_TIMEOUT).unwrap();
    let link = p.link();
    assert!(link.starts_with("nostrconnect://"));
    assert!(link.contains("secret="));
    assert!(link.contains("relay.example.com"));
    assert!(link.contains("Nevermore"));
}

#[test]
fn rejects_links_that_are_not_bunker_links() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let kr = Keyring::in_memory();
    let r = rt.block_on(connect_bunker("https://example.com", &kr, Duration::from_secs(1)));
    assert!(matches!(r, Err(SignerError::InvalidLink)));
}

#[test]
fn refuses_events_dated_far_from_now() {
    let keys = Keys::generate();
    let ev = unsigned(&keys, "hi"); // dated 1_765_000_000
    let at = |secs: u64| Timestamp::from_secs(secs);
    assert!(check_time(&ev, at(1_765_000_000)).is_ok());
    // A list edit a second ahead, and a seal two days back, are fine.
    assert!(check_time(&ev, at(1_765_000_000 - 1)).is_ok());
    assert!(check_time(&ev, at(1_765_000_000 + 2 * 86_400)).is_ok());
    // Far ahead of the clock, or long ago: refused.
    assert!(check_time(&ev, at(1_765_000_000 - MAX_FUTURE_SECS - 1)).is_err());
    assert!(check_time(&ev, at(1_765_000_000 + MAX_PAST_SECS + 1)).is_err());
}
