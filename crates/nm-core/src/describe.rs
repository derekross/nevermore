//! Plain-language descriptions of sensitive changes, shown before signing
//! and kept in the audit log: what a new profile, follow list, mute list,
//! relay list, deletion or attestation changes compared with the current
//! version.
//!
//! Single adds and removes (the one-click follow, mute, relay edits) sign
//! straight away; anything bigger, any change to who you are or where your
//! zaps go, and any list built from scratch asks first.

use std::collections::BTreeSet;

use nostr_sdk::prelude::*;
use serde_json::{Map, Value};

/// What a change does, line by line.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Change {
    /// "Your follow list", "Your profile"…
    pub title: String,
    /// One line per change ("Unfollow npub1…", "Name: Old → New").
    pub lines: Vec<String>,
    /// Ask before signing.
    pub confirm: bool,
}

/// Kinds whose changes are described (and may need confirming).
pub fn is_sensitive(kind: Kind) -> bool {
    matches!(kind.as_u16(), 0 | 3 | 5 | 10000 | 10002 | 10006 | 10007 | 10050 | 10063 | 31871)
}

/// Profile fields that say who you are or where money goes: changing or
/// removing one always asks.
const IDENTITY_FIELDS: [&str; 5] = ["name", "display_name", "nip05", "lud16", "lud06"];

fn field_label(key: &str) -> String {
    match key {
        "name" => "Name".into(),
        "display_name" => "Display name".into(),
        "nip05" => "Verified address (NIP-05)".into(),
        "lud16" | "lud06" => "Lightning address".into(),
        "about" => "Bio".into(),
        "picture" => "Picture".into(),
        "banner" => "Banner".into(),
        "website" => "Website".into(),
        other => other.to_string(),
    }
}

fn short(v: &Value) -> String {
    let s = match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };
    let s: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > 60 { format!("{}…", s.chars().take(59).collect::<String>()) } else { s }
}

fn profile(current: Option<&Event>, next: &UnsignedEvent) -> Change {
    let parse = |s: &str| serde_json::from_str::<Map<String, Value>>(s).unwrap_or_default();
    let old = current.map(|e| parse(&e.content)).unwrap_or_default();
    let new = parse(&next.content);
    let mut lines = Vec::new();
    let mut confirm = false;
    let keys: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    for key in keys {
        let (a, b) = (old.get(key), new.get(key));
        if a == b {
            continue;
        }
        let identity = IDENTITY_FIELDS.contains(&key.as_str());
        let label = field_label(key);
        match (a, b) {
            (None, Some(b)) => lines.push(format!("{label}: set to “{}”", short(b))),
            (Some(a), None) => {
                confirm = true;
                lines.push(format!("{label}: removed (was “{}”)", short(a)));
            }
            (Some(_), Some(_)) if key == "about" => lines.push(format!("{label}: changed")),
            (Some(a), Some(b)) => {
                confirm |= identity;
                lines.push(format!("{label}: “{}” → “{}”", short(a), short(b)));
            }
            (None, None) => {}
        }
    }
    Change { title: "Your profile".into(), lines, confirm }
}

/// The comparable part of a list entry: tag name and value (relay markers
/// like "read"/"write" included for relay lists).
fn entries(tags: &Tags, kind: Kind) -> BTreeSet<Vec<String>> {
    tags.iter()
        .filter_map(|t| {
            let s = t.as_slice();
            let name = s.first()?;
            if matches!(name.as_str(), "client" | "alt" | "d") {
                return None;
            }
            let mut entry = vec![name.clone(), s.get(1).cloned().unwrap_or_default()];
            if kind == Kind::RelayList
                && let Some(marker) = s.get(2)
            {
                entry.push(marker.clone());
            }
            Some(entry)
        })
        .collect()
}

/// `names` turns a hex pubkey into how to show it (a name, or a short npub).
fn describe_entry(entry: &[String], kind: Kind, adding: bool, names: &dyn Fn(&str) -> String) -> String {
    let value = entry.get(1).map(String::as_str).unwrap_or_default();
    match (kind.as_u16(), entry[0].as_str()) {
        (3, "p") => format!("{} {}", if adding { "Follow" } else { "Unfollow" }, names(value)),
        (10000, "p") => format!("{} {}", if adding { "Mute" } else { "Unmute" }, names(value)),
        (10000, "t") => format!("{} #{value}", if adding { "Mute" } else { "Unmute" }),
        (10000, "word") => format!("{} the word “{value}”", if adding { "Mute" } else { "Unmute" }),
        (10000, "e") => format!("{} a thread", if adding { "Mute" } else { "Unmute" }),
        (10002, "r") => {
            let how = match entry.get(2).map(String::as_str) {
                Some("read") => " (inbox)",
                Some("write") => " (outbox)",
                _ => "",
            };
            format!("{} {value}{how}", if adding { "Add" } else { "Remove" })
        }
        (_, "relay") | (_, "server") | (_, "r") => format!("{} {value}", if adding { "Add" } else { "Remove" }),
        (_, name) => format!("{} {name} {value}", if adding { "Add" } else { "Remove" }),
    }
}

fn list(current: Option<&Event>, next: &UnsignedEvent, names: &dyn Fn(&str) -> String) -> Change {
    let kind = next.kind;
    let title = match kind.as_u16() {
        3 => "Your follow list",
        10000 => "Your mute list",
        10002 => "Your relays (inbox and outbox)",
        10006 => "Your blocked relays",
        10007 => "Your search relays",
        10050 => "Your direct message relays",
        10063 => "Your media servers",
        _ => "Your list",
    }
    .to_string();
    let old = current.map(|e| entries(&e.tags, kind)).unwrap_or_default();
    let new = entries(&next.tags, kind);
    let added: Vec<_> = new.difference(&old).collect();
    let removed: Vec<_> = old.difference(&new).collect();
    let mut lines: Vec<String> = Vec::new();
    // Long lists: the first few, then a count.
    const SHOW: usize = 12;
    for (set, adding) in [(&added, true), (&removed, false)] {
        for e in set.iter().take(SHOW) {
            lines.push(describe_entry(e, kind, adding, names));
        }
        if set.len() > SHOW {
            lines.push(format!("…and {} more {}", set.len() - SHOW, if adding { "added" } else { "removed" }));
        }
    }
    // The private part (NIP-44, only readable by you) changed.
    let private_changed = current.map(|c| c.content != next.content).unwrap_or(!next.content.is_empty());
    if private_changed && matches!(kind.as_u16(), 10000) {
        lines.push("Private entries changed".into());
    }
    if kind == Kind::ContactList {
        lines.push(format!("Following {} after this", new.iter().filter(|e| e[0] == "p").count()));
    }
    let changes = added.len() + removed.len() + usize::from(private_changed && kind.as_u16() == 10000);
    // A brand-new list replaces whatever relays might have: always ask,
    // unless it's a first list with one entry.
    let confirm = changes > 1 || (current.is_none() && new.len() > 1);
    Change { title, lines, confirm }
}

fn deletion(next: &UnsignedEvent) -> Change {
    // An addressable event is named twice (its id and its address): count
    // ids, or addresses when there are no ids.
    let count = |k: &str| next.tags.iter().filter(|t| t.as_slice().first().map(String::as_str) == Some(k)).count();
    let events = match count("e") {
        0 => count("a"),
        n => n,
    };
    let line = format!("Ask relays to delete {events} of your events");
    Change { title: "Delete".into(), lines: vec![line], confirm: events > 1 }
}

fn attestation(next: &UnsignedEvent, names: &dyn Fn(&str) -> String) -> Change {
    let get = |n: &str| {
        next.tags
            .iter()
            .find(|t| t.as_slice().first().map(String::as_str) == Some(n))
            .and_then(|t| t.content())
            .map(str::to_string)
    };
    let status = get("s").unwrap_or_default();
    let people: Vec<String> = next.tags.public_keys().map(|p| names(&p.to_hex())).collect();
    let what = match status.as_str() {
        "valid" => "Vouch that the key change is genuine",
        "invalid" => "Say that the key was compromised",
        "revoked" => "Take back your earlier vouch",
        _ => "Attestation",
    };
    let mut lines = vec![what.to_string()];
    if !people.is_empty() {
        lines.push(format!("About {}", people.join(" and ")));
    }
    Change { title: "Your attestation".into(), lines, confirm: false }
}

/// Describe signing `next` over `current` (the version it replaces, if any).
/// `None` for kinds that aren't sensitive.
pub fn describe(current: Option<&Event>, next: &UnsignedEvent, names: &dyn Fn(&str) -> String) -> Option<Change> {
    if !is_sensitive(next.kind) {
        return None;
    }
    Some(match next.kind.as_u16() {
        0 => profile(current, next),
        5 => deletion(next),
        31871 => attestation(next, names),
        _ => list(current, next, names),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn short_name(hex: &str) -> String {
        format!("@{}", &hex[..6])
    }

    fn contacts(keys: &Keys, follows: &[PublicKey]) -> Event {
        EventBuilder::new(Kind::ContactList, "")
            .tags(follows.iter().map(|p| Tag::public_key(*p)))
            .finalize(keys)
            .unwrap()
    }

    #[test]
    fn one_follow_signs_straight_away_more_asks() {
        let me = Keys::generate();
        let (a, b, c) = (Keys::generate().public_key(), Keys::generate().public_key(), Keys::generate().public_key());
        let current = contacts(&me, &[a, b]);
        let one = EventBuilder::new(Kind::ContactList, "")
            .tags([a, b, c].iter().map(|p| Tag::public_key(*p)))
            .finalize_unsigned(me.public_key());
        let ch = describe(Some(&current), &one, &short_name).unwrap();
        assert!(!ch.confirm, "{ch:?}");
        assert_eq!(ch.lines[0], format!("Follow @{}", &c.to_hex()[..6]));
        assert_eq!(ch.lines.last().unwrap(), "Following 3 after this");

        // Switching keys: one out, one in, so it asks.
        let switch = EventBuilder::new(Kind::ContactList, "")
            .tags([a, c].iter().map(|p| Tag::public_key(*p)))
            .finalize_unsigned(me.public_key());
        let ch = describe(Some(&current), &switch, &short_name).unwrap();
        assert!(ch.confirm);
        assert!(ch.lines.iter().any(|l| l.starts_with("Unfollow")));
    }

    #[test]
    fn profile_changes_to_identity_or_payments_ask() {
        let me = Keys::generate();
        let current = EventBuilder::new(Kind::Metadata, r#"{"name":"raven","lud16":"raven@getalby.com","about":"hi"}"#)
            .finalize(&me)
            .unwrap();
        let bio = EventBuilder::new(Kind::Metadata, r#"{"name":"raven","lud16":"raven@getalby.com","about":"hello"}"#)
            .finalize_unsigned(me.public_key());
        let ch = describe(Some(&current), &bio, &short_name).unwrap();
        assert!(!ch.confirm);
        assert_eq!(ch.lines, vec!["Bio: changed"]);

        let wallet = EventBuilder::new(Kind::Metadata, r#"{"name":"raven","lud16":"thief@evil.example","about":"hi"}"#)
            .finalize_unsigned(me.public_key());
        let ch = describe(Some(&current), &wallet, &short_name).unwrap();
        assert!(ch.confirm);
        assert_eq!(ch.lines, vec!["Lightning address: “raven@getalby.com” → “thief@evil.example”"]);

        let dropped = EventBuilder::new(Kind::Metadata, r#"{"name":"raven"}"#).finalize_unsigned(me.public_key());
        assert!(describe(Some(&current), &dropped, &short_name).unwrap().confirm, "removing fields asks");
    }

    #[test]
    fn relay_lists_say_which_side() {
        let me = Keys::generate();
        let current = EventBuilder::new(Kind::RelayList, "")
            .tags([Tag::parse(["r", "wss://a.example", "write"]).unwrap()])
            .finalize(&me)
            .unwrap();
        let next = EventBuilder::new(Kind::RelayList, "")
            .tags([
                Tag::parse(["r", "wss://a.example", "write"]).unwrap(),
                Tag::parse(["r", "wss://b.example", "read"]).unwrap(),
            ])
            .finalize_unsigned(me.public_key());
        let ch = describe(Some(&current), &next, &short_name).unwrap();
        assert_eq!(ch.lines, vec!["Add wss://b.example (inbox)"]);
        assert!(!ch.confirm);
        // A whole new list, out of nowhere, asks.
        assert!(describe(None, &next, &short_name).unwrap().confirm);
    }

    #[test]
    fn notes_are_not_described() {
        let me = Keys::generate();
        assert!(
            describe(None, &EventBuilder::new(Kind::TextNote, "gm").finalize_unsigned(me.public_key()), &short_name)
                .is_none()
        );
    }
}
