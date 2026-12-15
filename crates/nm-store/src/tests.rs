use super::*;
use nostr::prelude::{EventBuilder, FinalizeEvent, Keys, Tag};

// Throwaway keys generated per test; never a real identity.
fn note(keys: &Keys, kind: u16, content: &str, at: u64, tags: Vec<Tag>) -> Event {
    EventBuilder::new(Kind::from(kind), content)
        .tags(tags)
        .custom_created_at(Timestamp::from_secs(at))
        .finalize(keys)
        .unwrap()
}

fn store() -> Store {
    Store::open_in_memory(&[7u8; 32]).unwrap()
}

const T: u64 = 1_765_000_000;

#[tokio::test]
async fn saves_queries_and_rejects_duplicates() {
    let s = store();
    let k = Keys::generate();
    let a = note(&k, 1, "first", T, vec![]);
    let b = note(&k, 1, "second", T + 10, vec![]);
    assert!(s.save_event(&a).await.unwrap().is_success());
    assert!(s.save_event(&b).await.unwrap().is_success());
    assert_eq!(s.save_event(&a).await.unwrap(), SaveEventStatus::Rejected(RejectedReason::Duplicate));

    let found = query::run(&s.conn.lock().unwrap(), &Filter::new().kind(Kind::TextNote)).unwrap();
    assert_eq!(found.iter().map(|e| e.content.as_str()).collect::<Vec<_>>(), ["second", "first"], "newest first");

    let limited = query::run(&s.conn.lock().unwrap(), &Filter::new().kind(Kind::TextNote).limit(1)).unwrap();
    assert_eq!(limited.len(), 1);
    assert_eq!(s.event_by_id(&a.id).await.unwrap().unwrap().content, "first");
}

#[tokio::test]
async fn filters_by_author_and_tag_and_time() {
    let s = store();
    let (k1, k2) = (Keys::generate(), Keys::generate());
    let tagged = note(&k1, 1, "about nostr", T, vec![Tag::hashtag("nostr")]);
    let other = note(&k2, 1, "about bitcoin", T + 5, vec![Tag::hashtag("bitcoin")]);
    s.save_event(&tagged).await.unwrap();
    s.save_event(&other).await.unwrap();

    let by_author = s.query(Filter::new().author(k2.public_key())).await.unwrap();
    assert_eq!(by_author.len(), 1);
    let by_tag = s.query(Filter::new().hashtag("nostr")).await.unwrap();
    assert_eq!(by_tag.iter().next().unwrap().id, tagged.id);
    let since = s.query(Filter::new().since(Timestamp::from_secs(T + 1))).await.unwrap();
    assert_eq!(since.iter().next().unwrap().id, other.id);
}

#[tokio::test]
async fn replaceable_keeps_only_newest() {
    let s = store();
    let k = Keys::generate();
    let old = note(&k, 0, "{\"name\":\"old\"}", T, vec![]);
    let new = note(&k, 0, "{\"name\":\"new\"}", T + 60, vec![]);
    s.save_event(&old).await.unwrap();
    s.save_event(&new).await.unwrap();
    // The superseded version arriving again, or an even older one, is refused.
    assert_eq!(s.save_event(&old).await.unwrap(), SaveEventStatus::Rejected(RejectedReason::Replaced));
    let older = note(&k, 0, "{\"name\":\"older\"}", T - 60, vec![]);
    assert_eq!(s.save_event(&older).await.unwrap(), SaveEventStatus::Rejected(RejectedReason::Replaced));

    let profiles = s.query(Filter::new().author(k.public_key()).kind(Kind::Metadata)).await.unwrap();
    assert_eq!(profiles.len(), 1);
    assert_eq!(profiles.iter().next().unwrap().id, new.id);
}

#[tokio::test]
async fn addressable_is_keyed_by_d_tag() {
    let s = store();
    let k = Keys::generate();
    let a1 = note(&k, 30023, "draft", T, vec![Tag::identifier("post-a")]);
    let a2 = note(&k, 30023, "final", T + 10, vec![Tag::identifier("post-a")]);
    let b = note(&k, 30023, "other", T + 5, vec![Tag::identifier("post-b")]);
    for e in [&a1, &a2, &b] {
        s.save_event(e).await.unwrap();
    }
    let all = s.query(Filter::new().kind(Kind::from(30023u16))).await.unwrap();
    assert_eq!(all.len(), 2);
    assert!(all.iter().any(|e| e.content == "final"));
    assert!(!all.iter().any(|e| e.content == "draft"));
}

#[tokio::test]
async fn deletion_only_by_author_and_is_permanent() {
    let s = store();
    let (alice, mallory) = (Keys::generate(), Keys::generate());
    let post = note(&alice, 1, "oops", T, vec![]);
    s.save_event(&post).await.unwrap();

    // Someone else can't delete Alice's note.
    let forged = note(&mallory, 5, "", T + 1, vec![Tag::event(post.id)]);
    assert_eq!(s.save_event(&forged).await.unwrap(), SaveEventStatus::Rejected(RejectedReason::InvalidDelete));
    assert!(s.event_by_id(&post.id).await.unwrap().is_some());

    let delete = note(&alice, 5, "", T + 2, vec![Tag::event(post.id)]);
    assert!(s.save_event(&delete).await.unwrap().is_success());
    assert!(s.event_by_id(&post.id).await.unwrap().is_none());
    assert_eq!(s.verified_deleter(&post.id).await, Some(alice.public_key()));
    // A relay sending it again doesn't bring it back.
    assert_eq!(s.save_event(&post).await.unwrap(), SaveEventStatus::Rejected(RejectedReason::Deleted));
}

#[tokio::test]
async fn a_stranger_cant_delete_a_note_before_it_arrives() {
    let s = store();
    let (alice, mallory) = (Keys::generate(), Keys::generate());
    let post = note(&alice, 1, "hello", T, vec![]);
    // Mallory names Alice's note before we've seen it.
    let forged = note(&mallory, 5, "", T + 1, vec![Tag::event(post.id)]);
    assert!(s.save_event(&forged).await.unwrap().is_success());
    // Alice's note still arrives and is kept, and the claim isn't verified.
    assert!(s.save_event(&post).await.unwrap().is_success());
    assert!(s.event_by_id(&post.id).await.unwrap().is_some());
    assert_eq!(s.verified_deleter(&post.id).await, None);
    // Alice's own deletion still works after Mallory's claim.
    let delete = note(&alice, 5, "", T + 2, vec![Tag::event(post.id)]);
    assert!(s.save_event(&delete).await.unwrap().is_success());
    assert!(s.event_by_id(&post.id).await.unwrap().is_none());
    assert_eq!(s.verified_deleter(&post.id).await, Some(alice.public_key()));
    assert_eq!(s.save_event(&post).await.unwrap(), SaveEventStatus::Rejected(RejectedReason::Deleted));
}

#[tokio::test]
async fn the_author_can_delete_a_note_before_it_arrives() {
    let s = store();
    let alice = Keys::generate();
    let post = note(&alice, 1, "oops", T, vec![]);
    let delete = note(&alice, 5, "", T + 1, vec![Tag::event(post.id)]);
    assert!(s.save_event(&delete).await.unwrap().is_success());
    assert_eq!(s.save_event(&post).await.unwrap(), SaveEventStatus::Rejected(RejectedReason::Deleted));
}

#[tokio::test]
async fn deleting_an_address_blocks_older_versions() {
    let s = store();
    let k = Keys::generate();
    let article = note(&k, 30023, "text", T, vec![Tag::identifier("a")]);
    s.save_event(&article).await.unwrap();
    let coord = Coordinate::new(Kind::from(30023u16), k.public_key()).identifier("a");
    let delete = note(&k, 5, "", T + 5, vec![Tag::coordinate(coord, None)]);
    assert!(s.save_event(&delete).await.unwrap().is_success());
    assert!(s.query(Filter::new().kind(Kind::from(30023u16))).await.unwrap().is_empty());
    // A version from before the deletion is refused; a newer one is allowed.
    let stale = note(&k, 30023, "stale", T + 1, vec![Tag::identifier("a")]);
    assert_eq!(s.save_event(&stale).await.unwrap(), SaveEventStatus::Rejected(RejectedReason::Deleted));
    let fresh = note(&k, 30023, "fresh", T + 10, vec![Tag::identifier("a")]);
    assert!(s.save_event(&fresh).await.unwrap().is_success());
}

#[tokio::test]
async fn ephemeral_and_expired_are_not_stored() {
    let s = store();
    let k = Keys::generate();
    let eph = note(&k, 20001, "", T, vec![]);
    assert_eq!(s.save_event(&eph).await.unwrap(), SaveEventStatus::Rejected(RejectedReason::Ephemeral));
    let expired = note(&k, 1, "gone", T, vec![Tag::expiration(Timestamp::from_secs(T + 1))]);
    assert_eq!(s.save_event(&expired).await.unwrap(), SaveEventStatus::Rejected(RejectedReason::Expired));
}

#[test]
fn file_is_encrypted_and_needs_the_key() {
    let dir = std::env::temp_dir().join(format!("nm-store-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("events.db");
    let _ = std::fs::remove_file(&path);
    {
        let s = Store::open(&path, &[42u8; 32]).unwrap();
        let k = Keys::generate();
        let e = note(&k, 1, "a secret note body", T, vec![]);
        let rt = tokio::runtime::Runtime::new().unwrap();
        rt.block_on(s.save_event(&e)).unwrap();
    }
    let bytes = std::fs::read(&path).unwrap();
    assert!(!bytes.starts_with(b"SQLite format 3"), "header must not be plaintext");
    assert!(!bytes.windows(18).any(|w| w == b"a secret note body"), "content must not be plaintext");
    assert!(matches!(Store::open(&path, &[1u8; 32]), Err(OpenError::WrongKeyOrCorrupt)));
    assert!(Store::open(&path, &[42u8; 32]).is_ok());
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test]
async fn audit_log_records_newest_first() {
    let s = store();
    for (i, outcome) in ["signed", "declined"].iter().enumerate() {
        s.record_signature(AuditEntry {
            at: 100 + i as u64,
            account: [1; 32],
            kind: 1,
            event_id: None,
            outcome: outcome.to_string(),
            summary: format!("note {i}"),
        })
        .await
        .unwrap();
    }
    let log = s.audit_log(10).await.unwrap();
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].outcome, "declined");
}

#[tokio::test]
async fn full_text_search_over_notes_articles_and_profiles() {
    let s = store();
    let k = Keys::generate();
    let fun = note(&k, 1, "Running a relay for one is surprisingly fun", T, vec![]);
    let article = note_with(
        &k,
        30023,
        "body text",
        T + 1,
        vec![Tag::identifier("a"), Tag::parse(["title", "Outbox routing explained"]).unwrap()],
    );
    let profile = note(&k, 0, r#"{"name":"mara","display_name":"Mara Quill","about":"relay operator"}"#, T, vec![]);
    let other = note(&k, 7, "relay", T, vec![]); // reactions aren't indexed
    for e in [&fun, &article, &profile, &other] {
        s.save_event(e).await.unwrap();
    }
    let by = |q: &str| {
        let s = s.clone();
        let q = q.to_string();
        async move { s.query(Filter::new().search(q)).await.unwrap() }
    };
    assert_eq!(by("relay fun").await.len(), 1);
    assert_eq!(by("outbox").await.iter().next().unwrap().id, article.id, "titles are searched");
    assert_eq!(by("mara quill").await.iter().next().unwrap().kind, Kind::Metadata, "profiles are searched");
    assert_eq!(by("RUNN").await.len(), 1, "prefix and case-insensitive");
    assert!(by("relay").await.iter().all(|e| e.kind != Kind::Reaction));
    // Deleted events leave the index.
    let del = note(&k, 5, "", T + 9, vec![Tag::event(fun.id)]);
    s.save_event(&del).await.unwrap();
    assert!(by("surprisingly").await.is_empty());
    // Quotes and operators in user input are harmless.
    assert!(by("\"; DROP TABLE events; --").await.is_empty());
}

fn note_with(keys: &Keys, kind: u16, content: &str, at: u64, tags: Vec<Tag>) -> Event {
    note(keys, kind, content, at, tags)
}

#[tokio::test]
async fn private_messages_are_kept_once_and_grouped() {
    let store = Store::open_in_memory(&[7; 32]).unwrap();
    let me = [1u8; 32];
    let row = |wrap: u8, rumor: u8, sender: [u8; 32], conv: &str, at: u64| DmRow {
        wrap_id: [wrap; 32],
        account: me,
        conversation: conv.into(),
        rumor_id: [rumor; 32],
        sender,
        kind: 14,
        created_at: at,
        json: format!("{{\"n\":{rumor}}}"),
    };
    assert!(store.put_dm(row(1, 1, [2; 32], "bob", 10)).await.unwrap());
    // The same message in another wrap: kept once.
    assert!(!store.put_dm(row(9, 1, [2; 32], "bob", 10)).await.unwrap());
    store.put_dm(row(2, 2, me, "bob", 20)).await.unwrap();
    store.put_dm(row(3, 3, [3; 32], "carol", 15)).await.unwrap();
    store.mark_dm_unreadable([4; 32], me, "declined").await.unwrap();

    let convs = store.dm_conversations(me).await.unwrap();
    assert_eq!(convs.iter().map(|c| c.conversation.as_str()).collect::<Vec<_>>(), ["bob", "carol"]);
    assert_eq!((convs[0].count, convs[0].sent_by_me, convs[0].last_at), (2, 1, 20));
    assert_eq!(store.dm_messages(me, "bob", 10).await.unwrap(), ["{\"n\":1}", "{\"n\":2}"], "oldest first");
    let unopened = store.dm_unopened(vec![[1; 32], [4; 32], [5; 32]]).await.unwrap();
    assert_eq!(unopened, vec![[5u8; 32]], "opened and given-up wraps are skipped");
    assert!(store.dm_conversations([8; 32]).await.unwrap().is_empty(), "per account");
}

#[tokio::test]
async fn several_authors_kinds_and_since_together() {
    let s = store();
    let (a, b, c) = (Keys::generate(), Keys::generate(), Keys::generate());
    for (k, txt) in [(&a, "from a"), (&b, "from b")] {
        s.save_event(&note(k, 1, txt, T + 100, vec![])).await.unwrap();
    }
    s.save_event(&note(&c, 1, "too old", T - 100, vec![])).await.unwrap();
    let f = Filter::new()
        .authors([a.public_key(), b.public_key(), c.public_key()])
        .kinds([Kind::TextNote, Kind::LongFormTextNote])
        .since(Timestamp::from_secs(T))
        .limit(1000);
    let found = query::run(&s.conn.lock().unwrap(), &f).unwrap();
    assert_eq!(found.len(), 2);
}

/// A file-backed store: reads go to their own connections, saves are
/// batched by the writer thread, and every save is visible to reads as
/// soon as it's acknowledged. Tag queries keep working across a reopen.
#[tokio::test(flavor = "multi_thread")]
async fn file_store_readers_and_batched_saves() {
    let dir = std::env::temp_dir().join(format!("nm-store-file-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("events.db");
    let key = [9u8; 32];
    let s = Store::open(&path, &key).unwrap();
    assert_eq!(s.readers.len(), READERS);
    let k = Keys::generate();
    let target = note(&k, 1, "target", T, vec![]);
    s.save_event(&target).await.unwrap();
    // Many saves at once: batched, each answered, each readable at once.
    let mut set = tokio::task::JoinSet::new();
    for i in 0..300u64 {
        let (s, k) = (s.clone(), k.clone());
        let tags = vec![Tag::event(target.id)];
        set.spawn(async move {
            let e = note(&k, 7, "+", T + 1 + i, tags);
            assert!(s.save_event(&e).await.unwrap().is_success());
            assert!(s.event_by_id(&e.id).await.unwrap().is_some(), "readable once saved");
        });
    }
    while let Some(r) = set.join_next().await {
        r.unwrap();
    }
    let dup = s.save_event(&target).await.unwrap();
    assert_eq!(dup, SaveEventStatus::Rejected(RejectedReason::Duplicate), "a rejected event in a batch");
    let reactions = s.query(Filter::new().event(target.id).kind(Kind::Reaction)).await.unwrap();
    assert_eq!(reactions.len(), 300);
    let page = s.query(Filter::new().event(target.id).kind(Kind::Reaction).limit(10)).await.unwrap();
    assert_eq!(page.len(), 10);
    assert_eq!(page.iter().map(|e| e.created_at.as_secs()).max(), Some(T + 300), "newest first");
    drop(s);
    // Reopened (and with the wrong key, refused).
    assert!(matches!(Store::open(&path, &[1u8; 32]), Err(OpenError::WrongKeyOrCorrupt)));
    let s = Store::open(&path, &key).unwrap();
    assert_eq!(s.query(Filter::new().event(target.id).kind(Kind::Reaction)).await.unwrap().len(), 300);
    let _ = std::fs::remove_dir_all(&dir);
}
