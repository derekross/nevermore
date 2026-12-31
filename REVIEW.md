# Reviewing Nevermore

A checklist for going through every milestone. Each section says what to
try and what is known to be missing. Note anything that's wrong, missing or
needs polish as you go; one combined list afterwards is all that's needed.

## Running it

- Build and run: `cargo run --release -p nevermore`
- Arch package: `cd packaging/arch && makepkg -si`
- Sign in with Opal (bunker URI or the QR code). There is no nsec login, by design.
- Safe to try things: none of the test hooks work outside `--ephemeral`, and
  every signed action goes through your signer.

### Keys

| Key | Does |
|---|---|
| `h` / `l` | previous / next column |
| `j` / `k` | next / previous note in the column |
| `r` | reply to the selected note |
| `f` | like |
| `b` | repost |
| `z` | zap |
| `n` | new note |
| `a` | add a column (builder) |
| `e` | edit the current column |
| `/` | search |
| `Ctrl+K` | command palette and assistant |
| `Ctrl+Tab` | next deck |
| `Ctrl+,` | settings |
| `Ctrl+Shift+S` | cycle skin (Gothic, Neon, Omarchy) |
| `Esc` | close the detail column |

## M1 Foundation

- [ ] Sending in the background: press Post (try 21 bits of proof of work) and the composer closes at once;
  a turning ring under the pen on the rail (or "sending…" in the Omarchy bar) shows it's going; hover for
  progress, click to reopen it (Stop is there). If it fails, the ring turns red with "!": click it for your
  draft and the error, then Post again or Discard. Writing a new note while one is pending reopens that one.
- [ ] Uploads: adding photos/video/audio shows a tile with a ring that fills (percent, file name); the stage
  reads "Waiting for your signer" / "Uploading 45%" / "Copying to your other servers". Close the composer
  mid-upload and the rail ring fills instead; Post waits ("Uploading…") until it's done.
- [ ] Messages › "Mark all read" (shown when anything is unread in the Inbox).
- [ ] Back to top: scroll a column more than a screen down and a ↑ button appears bottom-right; `g` or Home
  does the same for the active column.
- [ ] DMs: new messages now arrive live (the subscription reaches back past NIP-59's randomized times), and
  your signer is asked once per message (it was sometimes asked twice). A dropped signer connection no
  longer marks a message unreadable for good; it retries.
- [ ] NIP-89 handler: client tags on public posts now read `["client","Nevermore","31990:<your hex>:nevermore"]`.
  Publish the handler event itself with `~/Projects/nak-scripts/publish-nevermore-handler.sh <relays>` (asks for your
  bunker URL, signs, refuses unless it's your key, then publishes). Check it on a relay with `nak req -k 31990 -a <you>`.
- [ ] mpv for live streams: Settings › Media › "Play live streams with mpv" (shown when this build
  has libmpv and no proxy is set; mpv can't use a SOCKS proxy, so it stays off then). Live view then
  plays through libmpv (hardware decoding, reconnects, 64 MiB cache) with the same Pause/Unmute
  controls; "Buffering…" or the error shows over the video. Built when pkg-config finds mpv
  (`NEVERMORE_NO_MPV=1` builds without it); the Arch package now depends on mpv.
- [ ] CI: `scripts/qml-check.sh` runs qmllint over all QML (against the generated module) and an
  offscreen launch that fails on any QML error. (A standalone qmltestrunner suite doesn't fit: nearly
  every component needs the Rust module.)
- [ ] NIP-77 rank cards: with a trust provider set, cards for people two or more of your follows
  follow sync into the local store by negentropy (only missing/changed ones download); later
  launches read ranks from the store before asking relays. Relays without NIP-77 fall back to the
  batch fetch.
- [ ] NIP-89 handler: `nevermore --handler-event <npub>` prints the unsigned kind 31990 event (kinds
  Nevermore shows, nostr: links). Sign and publish it with the key that represents Nevermore, then
  set `client_tag::HANDLER` so client tags point at it (`31990:<pubkey>:nevermore` + relay).
- [ ] Pin a column to an account: with two or more saved accounts, a column's ⋯ menu has "Show as
  <account>". The column then shows that account's follows / notifications / `$me` (header reads
  "As <name>"); replies and reactions from it still come from the active account. Messages and
  bookmarks can't be pinned (private). Needs a second account signed in once to try.
- [ ] Discovery services (NIP-90 DVMs) as a column source: column builder › Source › "A discovery
  service (DVM)" lists 5300 handlers (ones people you follow know first) or takes an npub. Requests
  are signed with a throwaway key; answers are reused for 10 minutes; a slow or paid DVM leaves the
  column empty rather than broken. The assistant has `query_dvm` and can propose who=dvm columns.
- [ ] Column rules for a local LLM: Settings › Assistant (new tab: assistant program + model, and a
  local OpenAI-compatible model: address must be on this computer or your network, Test button).
  Builder › "Rule for your local model" ("no memes"). Notes show until judged, then non-fitting ones
  leave; verdicts kept for the session; if the model is down, rules pause for a minute (everything
  shows). Needs Ollama/llama.cpp/LM Studio running to try for real.
- [ ] Note ⋯ menu: "Copy event" (was Copy link), "Show JSON" (the signed event, selectable, Copy),
  "Broadcast to my relays" (the same signed event to your outbox, inbox and broadcast relays; DMs and
  gift wraps refused; says how many relays took it).
- [ ] Quieter toasts: successful posts, replies, quotes, reactions and reposts show nothing; failures,
  "no relay accepted it yet" and "Reported" still do.
- [ ] Trust providers behind one interface (your network first; then TrustR, then NIP-85
  ranks, only outside your follows); the profile trust chip says when a score came from a trust provider; people-to-follow
  uses every provider's recommendations.
- [ ] More assistant tools: summarize_window, discover_lists (follow packs/sets), discover_relays;
  proposals for one mute/bookmark change (mutes private), a vouch (only if the new key posted a claim;
  the tray warns to check with them first), a new deck of columns and widgets, and a widget column.
- [ ] Audio rooms you start use the first server in your kind 10112 list (Nests' audio-server list;
  auth must be on the same site), else Nests' own.
- [ ] Starting an audio room: add a cover image (upload or address, with a preview), hashtags, and
  Now or Schedule for later (a time already past is refused). The room shows its cover across the
  top; a planned room says when it starts, and its host can Go live now (joins on stage) or cancel
  it. Planned rooms, Nests' too, no longer show as ended. The Live now widget has an Upcoming
  section: streams and rooms starting in the next week, soonest first.
- [ ] Attestor proficiency (kind 11871): profiles' About tab shows what someone says they can verify;
  Settings › Compromised key › "I check key migrations for people I know" publishes yours; the
  compromised-key wizard marks friends who verify key moves.
- [ ] Live streams: a zap goal (NIP-75) shows as a bar under the title (raised of target, genuine
  receipts only); raids (1312) and clips (1313) appear in the chat as links.
- [ ] Flooding relays: a relay (not one of yours) whose notes are mostly duplicate floods (20+, a
  third of what it sent) is dropped for the session; listed under Safety › Filtered this session
  with "Use again". The same post seen from two relays no longer counts twice.
- [ ] Saved searches widget (Add column › widgets, or "dashboard with my searches"): each search you
  kept as a column, with how many matches arrived today and the newest; click to open the search.
- [ ] ✦ Refine (column ⋯ menu): say a change in plain words ("less memes"); the assistant rewrites
  the column and you see each change (Order: recent → top, + new source, − removed source) before
  Apply. "Undo refine" in the same menu puts the previous version back (this session).
- [ ] Assistant tools: trust_status, explain_item ("why is this collapsed?"), get_feed (your columns
  and what one shows), sample_feed (try a column first), discover_hashtags, discover_authors, and
  propose_zap (in the approval tray with any warning; limits apply; a failed zap is never retried).
- [ ] TrustR (Settings › Web of trust): Use TrustR asks first, then your signer; progress shows while
  you do other things; then "N people ranked on <date>". Strangers it ranks 5 or more aren't collapsed,
  and their profile chip says "from TrustR". Refresh keeps the old ranking until the new one is
  complete; a ranking over a week old is mentioned once. Closing Nevermore meanwhile loses nothing;
  Cancel stops a refresh and keeps the ranking; Turn off forgets it here; each account has its own. A new
  ranking less than half the size of the one you have is refused.
- [ ] TrustR, Refresh automatically (off by default; every week, 2 weeks or month): when one is due, at
  launch or while Nevermore is open, a request goes to your signer without Nevermore's own question. A
  failed one is tried again a day later and keeps the ranking you have. A second device that's due uses
  the request the first one sent. Safety › signing log says "automatic refresh".
- [ ] What changed: after a second TrustR ranking, "See my web of trust" › What changed lists who joined, who
  left and whose score moved 5 or more, best known first. Click someone to see where they stand. The first
  ranking has nothing to compare; Turn off forgets both.
- [ ] Trust providers: "See what people you follow use" lists the NIP-85 rank providers in your
  follows' 10040 lists (most used first) with Use, which copies one into yours (their view of trust).
  They speak for strangers TrustR hasn't ranked. Remove works on private entries too, and leaves the
  rest of the list alone.
- [ ] Proof of work as a trust signal (Settings › Safety & spam, off by default): strangers' replies
  with at least your ⛏ badge bits skip the out-of-network collapse; spam checks still apply.
- [ ] Trust chip under a profile's name: "You follow them", "In your network: followed by N people
  you follow (trust R)", "Outside your network", or in red "Muted or reported by N people you follow".
- [ ] Accent colour (Settings › Appearance): eight swatches plus Default, kept per skin (Omarchy's
  Default follows the desktop theme). Text on accent buttons picks black or white by contrast.
- [ ] Zap splits: zapping a note with zap tags (NIP-57 appendix G) pays each listed person their
  share by weight, one zap each; the zap dialog shows "Split as the note asks: …". The compromised
  warning checks every recipient. Limits and budget apply to the total.
- [ ] First run: skin picker, then sign-in (bunker URI and QR code).
- [ ] Several accounts: add a second, switch, and check columns follow the active one.
- [ ] Settings › Relays: outbox/inbox (10002), DM inbox (10050), search (10007),
      broadcast and indexer relays, connected-relay status. Publishing shows a preview first.
- [ ] The Omarchy skin follows a live theme change (`omarchy-theme-next`).
- [ ] Quit and relaunch: the first column paints from the local DB at once.

## M2 Social core

- [ ] Home, Notes and Conversations columns (replies by follows show what they reply to).
- [ ] Threads open with the conversation that led to the note.
- [ ] Compose: mentions, emoji, photo and video upload (Blossom), GIFs, content
      warning, proof of work (Settings › Posting), client tag toggle.
- [ ] Replies are always kind 1111.
- [ ] Reposts look like retweets; quotes render as embedded cards.
- [ ] Avatars, GIF autoplay, videos from follows start muted (Settings › Media).
- [ ] Profiles: banner, Ditto avatar shape and profile theme, badges, edit your own.
- [ ] Mute and report from the ⋯ menu. **Check your existing mute list,
      follow list and bookmarks keep every entry after an edit.**
- [ ] Zaps and wallet (NWC): per-zap cap, daily budget, confirm-above.
- [ ] Notifications: All and Web of Trust tabs.
- [ ] Spam: collapsed replies with the reason; Settings › Safety (not-spam list,
      who was filtered this session); NIP-85 trust providers.
- [ ] Attestations: the compromised/migrated banner on profiles, warning chips
      in feeds, attest and revoke from a profile.

## M3 Decks & feeds

- [ ] Ctrl+K: commands, and anything else goes to the assistant.
- [ ] "Make me a feed of …": the assistant compiles a column form; preview, save, refine.
- [ ] Column builder by hand (`a`), edit (`e`), ⋯ share / delete / import.
- [ ] Shared columns (kind 30777): import one from a post or a profile's Curation tab.
- [ ] Shared columns use the draft NIP-A8 format now (columns you shared before don't import any
  more): share each of yours again from its ⋯ menu, then import one on another account and check
  sources, filters (languages, content warnings), sort, discovery services and the rule came along.
- [ ] Semantic filter on a column (downloads a ~30 MB model on first use).
- [ ] Decks: create, switch (`Ctrl+Tab`), and they sync to a second device (NIP-78).
- [ ] Deck icons: ⋯ (or right-click a deck) › Change icon… picks a line icon, an emoji, initials or automatic (a house
  for Home); it shows on the rail, the Omarchy bar and the phone, and syncs.
- [ ] Search: local first, then search relays; keep results as a column.
- [ ] Profile tabs, including the optional ones (Curation, Live & video, Builder, Market & events).

## M4 Long-form & media

- [ ] Article reader with highlights; write an article, save a draft (NIP-37), publish.
- [ ] Cards: pictures, video, highlights, polls (vote), calendar events (RSVP),
      listings, git, Zapstore apps, nsites (open in the browser).
- [ ] Widgets and dashboards: "build me a morning dashboard".
- [ ] Relay sign-in (Settings › Relays › Relay sign-in): "Only relays I allow" (default), "Also my
  own relays" (your 10002/10050/10007 lists and Settings' relays) or "Any relay that asks" (warns).
  Relays that asked earlier and are now covered reconnect and sign in; the rest stay as requests.
- [ ] Spell check everywhere you write (notes and replies, DMs, article title and body in both
  modes, profile About, live chat, Lenore's box): misspelled words get a wavy underline a moment
  after you stop typing; links, nostr: references, @mentions, #hashtags, :emoji:, code, acronyms and
  MixedCase words are left alone. Right-click one: suggestions replace it, "Add to dictionary"
  clears it (and syncs with your settings); Cut/Copy/Paste/Select all are always there, and Paste
  in the composer and article editor still attaches a copied picture. Settings › Posting › Spell
  check: System language, any installed dictionary, or Off.
- [x] Lightning invoices in notes and DMs show as a card instead of the long string: amount (or
  "Any amount"), the invoice's note, "Expires in …" (or "Expired", greyed, no buttons) and a QR
  code your phone wallet can scan. Click the QR: "Invoice copied". ↗ opens it in a wallet app on
  this computer (or says no app handles it). Pay (wallet connected, amount set, not expired) asks
  first with the amount and who sent it, then pays from your wallet and says "Paid N sats".
- [ ] Quote a note with your own text above it: it posts (it used to fail silently).
- [ ] Links to live streams and audio rooms inside a note ("↗ a live stream") open the live view.
  Links to kinds Nevermore can't show yet say so instead of doing nothing.
- [x] People to follow widget: hover someone and an ✕ appears on the right; click it and they leave
  the list and are never suggested again (kept in your settings, synced if you sync them).
- [x] Your week widget: under the totals, a chart of the seven days ending today (your local days),
  a line per count with a dot per day. Hover a day for its numbers (sats too); tap a total to hide or
  show its line (the chart rescales, handy when reactions dwarf the rest).
- [ ] Trending needs posts with `t` tags among your network; it may look empty.

## M5 Messages

- [ ] Conversation list, Requests inbox for strangers, unread badge.
- [ ] Opal asks the first time Nevermore decrypts. Answering "remember" saves an
      Opal rule for Nevermore only; delete it in Opal to revoke.
- [ ] Send a message, a file and a voice message; check they arrive in another client.

## M6 Live

- [ ] A zap.stream stream: play, chat, zap (expect a 6–15 s delay).
- [ ] Nests: join a live room and listen; raise a hand; get brought up and speak.
- [ ] Start your own room (palette › "Start an audio room"), invite someone on
      nostrnests.com, end the room.
- [ ] Voice notes: record, check the waveform and length in another client.

## M7 Assistant

- [ ] Ask it to follow someone, post or zap: each lands in the approval tray, and
      nothing is signed until you approve it.
- [ ] Summaries of a thread, an article and "overnight".
- [ ] Find people.
- [ ] "My key was compromised" wizard (try it with a throwaway account).

## M8 Hardening & packaging

- [ ] A long column scrolls smoothly back through thousands of notes.
- [ ] The Arch package installs and shows up in the launcher.
- [ ] macOS and Windows: built and tested in CI on every push (passed in run 48878071917); try the
      interface on a real Mac or Windows machine.

## Next up (from your review, 2026-12-11)

- [ ] **Performance** (results in `docs/PERFORMANCE.md`): switch decks (no reload, scroll kept,
  well under 100 ms); scroll and open columns while relays sync; counts on a busy note. The first
  launch after updating runs one-time store upgrades (new indexes, a counts table): it can take a
  little longer on a big store.
- [ ] Settings › Relays: each relay shows its NIP-11 name, icon and badges (Paid, Auth, Restricted, Search,
  Sync, PoW). Click it for the description, software, NIPs, limits, contact, the operator's profile and
  membership links. Fetched when the tab opens and cached for a day; "Check again" refreshes.
- [ ] Settings › About: version, build (git commit), platform, data folder, GitHub and issue links,
  copy version info.
- [ ] Assistant builds columns: ask "build me a column of beer photos". It searches (`search_nostr`:
  this computer plus NIP-50 search relays), then proposes a column. The approval card shows its sources
  and what it shows right now; "Add to deck" adds it to the current deck, and "Also share it publicly"
  (on by default) publishes it too, signed by your signer.
- [ ] Quote posts: the repost button opens a menu with "Repost" and "Quote…". Quote opens the composer
  with the note shown under the text box (× removes it); "Post quote" adds its `nostr:nevent` link,
  a `q` tag and a `p` tag for its author. `q` quotes the selected note from the keyboard; `b` still reposts.
- [ ] Spam you chose to show: a strip says why it was hidden, with "Hide" and "Not spam".
- [ ] Emoji picker stays on screen (opens above the button when there's no room below).
- [ ] Your custom emoji load instantly: cached, refreshed in the background every 10 minutes or when
  your emoji list changes.
- [ ] Custom emoji reactions show as pictures in reaction counts and notifications (pictures from
  strangers follow "Load pictures from people I don't follow").
- [ ] Profiles: long bios clamp to 3 lines with "Show more"; scrolling the notes collapses the header
  to a slim bar, and scrolling back to the top expands it.
- [ ] Notes with several pictures or videos: the viewer has arrows, ←/→ keys, dots and "2 / 3".
  Videos have "View large".
- [ ] Settings › Media › Picture cache: pictures are kept on disk (up to 512 MB) so they load fast
  after a restart; shows the size and has Clear.
- [ ] Profiles of people you don't follow: tap their picture's initial to load it (hover says which
  server it contacts). Only that picture loads; the setting stays off.
- [ ] Signing safeguards: nothing dated more than 10 minutes ahead or 3 days back is sent to your
  signer; a follow or mute list that would drop more than a fifth of its entries (and more than 5)
  is refused instead of published.
- [ ] Compromised keys: the banner adds "View claim" and, if you follow the old key, "Follow new,
  unfollow old" (one change to your follow list). Replying to or messaging a key people you trust
  say is compromised shows a warning above the text box.
- [ ] First run: after signing in with an account for the first time on this computer, "What do you
  want to see?" offers hashtags your follows use, pictures, videos and the best of the week, plus a
  box to describe a column for the assistant (or search, without one). Skip keeps the starter deck.
  Shown once per account; not shown if your decks arrived by sync.
- [ ] Confirm before signing: changes to your profile's name, display name, NIP-05 or lightning
  address (or removing any field), follow/mute/relay lists changing more than one entry, a list
  built from scratch, or deleting several events, show what changes in plain words ("Unfollow
  Mara Quill", "Lightning address: a → b") with Sign / Cancel before anything reaches your signer.
  Single follows, mutes and relay edits sign straight away. Try: edit your profile name.
- [ ] Signed by Nevermore (Settings › Safety & spam): the audit log of everything sent to your
  signer for this account, described, with cancelled and declined ones marked.
- [ ] Focus mode: Shift+F (or Ctrl+K › Focus on this column) shows just the active column, centred
  at a reading width; h / l move to the next column, Shift+F again shows them all.
- [ ] Column order and filters (column ⋯ › Edit): order by Newest first, Most engagement (each note
  once, ranked by reactions, reposts, replies and zaps this computer has seen) or Most trusted;
  leave out content-warned posts or compromised keys; only certain languages (eng, spa…; posts
  too short to tell stay); a minimum of sats zapped. The assistant can set these too ("the best
  Spanish posts about bitcoin this week").
- [ ] Relay sign-in (NIP-42): relays that ask who you are are listed in Settings › Relays › Relay
  sign-in; Nevermore signs in (through your signer) only where you press Allow. Stop takes it back.
- [ ] Proxy (Tor): Settings › Relays › Proxy. "Everything" sends relays, pictures, link previews,
  uploads, GIF search and wallet lookups through a SOCKS5 proxy (names resolved by the proxy);
  ".onion relays only" just those. Applies after a restart. Audio rooms and video connect directly.
- [ ] No system keyring: on first run Nevermore asks for a passphrase and keeps its secrets in an
  encrypted vault (scrypt + ChaCha20-Poly1305) in the data folder; later launches ask to unlock.
  If a database already exists (its key is in a keyring that isn't running), it says to start the
  keyring instead of making a vault. Try it: run with no Secret Service and a fresh data folder.
- [ ] Rows reused while scrolling no longer keep an empty avatar or a "Show preview" link
  for people you follow.


## Tested without you

- Workspace tests (165), clippy and fmt; end-to-end tests against a local relay
  for lists, mutes, follows, DMs, files, publishing, sync, threads, articles,
  live, widgets, attestations and performance; fuzzing of the note renderer,
  markdown and trust parser.
- Nests against Nests' real servers, both ways with the web client's own audio
  libraries: `packaging/dev/nests-web-interop/run.sh`.
- Speakers, microphone, mute and voice-note recording through real PipeWire on a
  silent virtual device: `packaging/dev/audio-device-test.sh`.

## Not tested yet

- A Nests room with real people, and your own speakers and mic.
