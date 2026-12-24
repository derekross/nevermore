# Performance plan

Started 2026-12-11, after Derek's report: startup is slow, comment and
reaction counts are slow, and switching decks reloads everything.
notedeck feels instant because it paints from nostrdb (LMDB, memory-mapped,
no parsing) and never waits on the network to show something. Nevermore
should feel the same: **paint from the local store at once, never block
paint on a relay, a signer or a lock held by a writer.**

## Where the time goes (found by reading the code and tracing a run)

| # | Problem | Where | Effect |
|---|---------|-------|--------|
| 1 | Switching decks deletes the old deck's columns and builds the new deck's from scratch: new models, new subscriptions, a fresh store query, every image decoded again. | `Main.qml` (`deckModel` rebuilt on `Decks.active`) | Every switch is a cold column load. |
| 2 | The store is **one SQLCipher connection behind one mutex**. Every read (feeds, counts, profiles, judging) queues behind every write, and relays write one event per transaction while syncing. | `nm-store/src/lib.rs` (`blocking`) | Reads stall during startup sync, which is exactly when columns paint. |
| 3 | The page cache is SQLite's default 2 MB, and SQLCipher decrypts every page read from disk. | `nm-store` `init` | Repeated decrypts of the same hot pages. |
| 4 | Every query returns the full JSON and re-parses each event. Nothing is cached in memory, so the same event is parsed again for feeds, counts, threads and quotes. | `nm-store/src/query.rs` | CPU per row on every query. |
| 5 | Counts are recomputed from raw events each time: all replies, reactions, reposts and zaps for the visible notes are loaded and parsed (no limit), and each reply is judged for spam. Then relays are asked in sequential chunks of 50 with a 6 s timeout, and counts update only after each chunk. | `nm-core/src/engagement.rs`, `timeline.rs` `stats_task` | Popular notes load thousands of events; counts trickle in seconds later. |
| 6 | A `TrustUpdated` event makes **every column** re-query and re-judge its 300 newest rows. During startup the trust graph updates many times. | `timeline.rs` loop | Repeated 300-row queries × columns, all fighting for the one lock (2). |
| 7 | The first paint builds 300 rows (tokenize, markdown, judge) before anything shows. | `timeline.rs` `open` | Time to first row grows with page size. |
| 8 | Live subscriptions wait ~2.5 s for gossip (outbox) relay-list sync before the REQ goes out. | `ReqTarget::auto`, `GossipConfig` | New events from relays start late. This doesn't block the store paint. |
| 9 | Names on fresh rows are looked up again on fixed timers (1 s, 3 s, 8 s), whatever has already arrived. | `timeline.rs` | Extra queries; names appear on a timer instead of when they land. |

## The plan, in order

Each step is measured against a fixed benchmark first (step 0), so we know
it helped.

0. **Benchmark harness.** A test that seeds an encrypted store with a
   realistic account: 1,000 follows, 200k notes, 500k reactions and replies,
   and profiles. It times:
   - first page of Following, Conversations and Notifications;
   - judging those rows;
   - counts for 20 visible notes, including a viral one;
   - profile lookup for 300 authors;
   - the same reads while a writer is ingesting 5,000 events.

   Results go in this file, before and after each step.
1. **Keep decks alive.** Each deck's columns are built the first time it's
   shown and kept, hidden, while you're on another deck. Switching only
   changes which deck is visible: no reload, scroll positions kept. Columns
   on hidden decks pause expensive work (counts, video) but keep their live
   subscription, so they're current when you come back. The cap is the 4
   most recent decks; older ones are released.
2. **Readers that don't wait for writers.** One writer connection plus a
   small pool of read connections (WAL allows concurrent readers). Relay
   events are saved in batches (one transaction every ~25 ms or 500
   events) instead of one transaction each. Raise `cache_size` to 64 MB.
3. **Counts as a table.** Keep an `engagement` table: replies, reposts,
   reactions per emoji, zap sats and your own reaction, updated as events
   are saved (and on NIP-09 deletes). Counts for a screen of notes become
   one indexed read. Spam judging moves to save time for replies, not every
   count. Relays are asked for counts of all visible notes at once, and
   results show as they arrive.
4. **Parsed-event cache.** A bounded in-memory LRU of `Arc<Event>` by id,
   shared by feeds, threads, quotes and counts. It's filled on save and on
   read.
5. **Fast first paint.** Paint the first 40 rows, then build the rest in
   the background. Rows are built once and shared between columns that
   show the same note.
6. **Cheaper trust updates.** Coalesce `TrustUpdated` (at most once per
   2 s) and re-judge only the rows a column has loaded, from memory, with
   no store query.
7. **Names when they land.** Drop the 1/3/8 s timers; rows update when a
   profile event is stored (the live loop already sees them).
8. **Start the REQ before gossip finishes.** Subscribe to the user's own
   relays and the bootstrap relays right away; add outbox-routed relays when
   gossip sync completes.

Later, if the numbers still call for it:
- store the hot fields (kind, author, created_at, content, tags) in columns,
  so feeds don't need full JSON parsing;
- a nostrdb-style memory-mapped read cache.

That last one is a big change. We'd only do it if steps 2–5 don't reach the
targets.

## Targets

- Cold start to the first rows painted: **under 1 s** with a warm store
  (plan target since M0).
- Deck switch: **under 100 ms**, no visible reload.
- Counts for visible notes: **under 50 ms from the store**. Relay updates
  merge in without blocking.
- No read waits more than 20 ms behind a write.

## Results

Benchmark: `cargo test --release -p nm-core --test bench_store_e2e -- --ignored --nocapture`
(1,000 follows, 100k notes, 150k reactions and replies, a viral note with
20k reactions and 2k replies: 273k events, encrypted, on this laptop).

| Measure | Before (2026-12-11) | After steps 0–3 |
|---|---|---|
| Following, first 300 rows | 4,283 ms | 92 ms |
| Conversations, first 300 rows | 4,205 ms (+700 ms judging) | 85 ms (+0.4 ms) |
| Notifications, first 300 rows | 9,076 ms | 19 ms |
| Counts, 20 notes incl. the viral one | 11,726 ms | 124 ms |
| Counts, 19 ordinary notes | 9,135 ms | 5.5 ms |
| 300 profiles | 15 ms | 18 ms |
| Page + counts while relays write | 14,623 ms (p50) | 23 ms (p50), 54 ms (max) |
| Saving events | 865/s | 2,500/s |
| Deck switch (demo store) | ~200 ms, columns reload | ~150 ms, no reload; **33–82 ms after steps 5–8** |

What made the difference:

- **Queries read indexes only, then the page.** Every query used to check
  expiry in the event row. That made SQLite read (and decrypt) every
  matching event before sorting. Now candidates come from indexes alone and
  only the final page's JSON is read (`nm-store/src/query.rs`, with a test
  that the query plans stay that way).
- **Tag rows carry kind and time** (migration 6). Notifications, replies and
  hashtags come from one covering index instead of scanning every event of a
  kind.
- **A newest-first index for many-author columns** (migration 7). Following
  walks back from now and stops when the page is full.
- **Reactions and reposts as their own small table** (migration 8, filled as
  events are saved). Counting 20k reactions doesn't parse 20k events.
- **Readers and the writer don't block each other.** Four read connections
  plus one writer, and relay events are saved in batches.
- **Spam scoring is in the background.** Judging a stranger's reply used to
  run the nspam model inline (and query the store on every judgement). Now
  it's queued, and columns re-judge when scores land.
- **Decks keep their timelines** (the 4 most recent). Switching back reuses
  the loaded rows and live subscriptions.

Still to do: steps 5–8 (first paint of 40 rows, coalesced trust updates,
names when they land, REQ before gossip). Also keeping whole deck views alive:
the remaining ~150 ms on a switch is Qt rebuilding the note cards.
The first launch after this update runs migrations 6–8 once. On a large
store that can take some seconds.

### Steps 5–8 (2026-12-11)

- **First paint:** a column shows its first 40 rows, then builds the other
  260 and adds them in one insert (`timeline.rs`, `FIRST_PAINT`).
- **Trust updates:** a burst of `TrustUpdated` is handled once, 2 s after
  the first (`TRUST_COALESCE`), instead of a 300-row re-query per update per
  column.
- **Names:** the 1/3/8 s re-lookups are gone. The column subscribes before
  it reads the store, so every profile stored afterwards reaches it and
  names fill in as they land.
- **Live REQ:** columns ask your own relays straight away, alongside the
  outbox-routed subscription that waits for relay lists to sync.
- **Step 4 (parsed-event cache):** not done. With index-only queries,
  parsing a page is no longer a measurable share of the time; revisit if a
  profile says otherwise.

## Notes inside notes (2026-12-22)

After Derek's report of "Loading…" all over a freshly opened app. Quoted
notes, reposted notes, what a reply answers and linked articles were looked
up only after the rows were on screen, and shown only once *all* of them
were answered for: one note nobody has held back the rest.

| `crates/nm-view/tests/from_store.rs` (debug build) | Before | After |
|---|---|---|
| Still "Loading…" when the first 40 rows show, everything stored | 40 of 40 | 0 |
| Stored ones filled in, with one lost note among them | 11 s | 6 ms |
| A stored thread whose root is lost | 8.2 s | 6 ms |
| A missing note, on a relay that never says it's done | never (15 s limit) | 3.2 s |

- Rows are filled from the store (one read) before they're first sent.
- What's missing shows as each lands, and a lookup ends once it has
  everything instead of waiting for the slowest relay.
- Three note lookups can be out at once, so a lost note doesn't hold up others.
- Threads paint what's stored before looking for the rest.

Read for comparison: Wisp (MIT, Android). It feels fast for the same
reasons: at launch it loads its newest 2,000 stored posts and their profiles
into memory before asking a relay, quoted notes come from memory or the
store first, and each fills in by itself when it arrives.

**Still slow, in the SDK (0.45.7):** `RelayPool::sync` holds the relay list's
read lock while it waits for relays, so once anything calls `add_relay`,
every other request waits too. At launch that's the relay-list (gossip) sync:
up to `sync_initial_timeout` (3 s) if one relay doesn't answer. It's most of
the 3.2 s above. Lowering it to 1 s isn't the fix: a relay that misses it is
asked again in chunks of 10 people, one after another.

The fix is one line in the SDK's `RelayPool::sync` (`sdk/src/pool/mod.rs`):
`self.relays.read().await.clone()`, a copy of the list instead of holding its
lock. Measured 2026-12-24 with a patched copy of 0.45.7: a note on a relay
that never says it's done shows after 0.31 s instead of 3.21 s
(`a_note_shows_when_it_lands`). Not in Nevermore yet: it needs to go upstream,
or Nevermore has to build against its own copy of the SDK.
