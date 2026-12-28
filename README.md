# Nevermore

A Nostr desktop client built around columns. It has a web of trust that
decides what gets through, and an assistant that organizes what you see.
Rust and Qt 6, native on Linux (and at home on Omarchy), written to stay
portable to macOS and Windows.

![Columns in the Gothic skin](docs/screenshots/deck-gothic.png)

## What it does

- **Columns and decks.** Notes, conversations, notifications, articles,
  search, profiles, hashtags, relays, lists, or any custom column you build.
  Decks group columns and sync between your devices, encrypted to you.
- **Tell it what you want to see.** Ask for "a feed of Rust devs talking about
  relays, no memes" and the assistant (Claude Code, or OpenCode with a local
  model) compiles it into an ordinary column form you can read and edit. After
  that, the column runs without the assistant.
- **An assistant that organizes.** Ask it to summarize your network, explain a
  thread, find people, or search Nostr (your store plus NIP-50 search relays).
  Ask for a column and it proposes one with a live preview; you add it to your
  deck, and optionally share it, with one click. Its answers stream in, and
  anything it proposes waits for your approval.
- **Web of trust.** Spam from strangers is collapsed, never deleted, with the
  reason shown. Scores come from your own follow graph. For strangers, TrustR
  can rank people from your point of view (you sign a public request, and can let it refresh on a schedule), and
  other NIP-85 trust providers work too.
- **Compromised and migrated keys.** When people you follow vouch that an
  account was compromised and its owner moved to a new key, you see a warning
  on the profile and on its posts, with a link to the new account.
- **Posting.** Notes, articles, polls, pictures, video and voice notes from
  one composer, with mentions, custom emoji, uploads to your Blossom servers,
  and optional proof of work. Reactions with any emoji, reposts and quotes.
- **Messages.** Private messages (NIP-17), with files and voice messages,
  a Requests inbox for strangers, and a notifications bell.
- **Rich content.** Articles with highlights and drafts, pictures, video,
  polls, calendar events, listings, git, apps, nsites, badges, and Ditto
  profile themes and avatar shapes.
- **Live.** zap.stream streams with chat and zaps, and Nests audio rooms:
  listen, raise your hand, speak, or start your own room.
- **Three skins.** Gothic, Neon, and Omarchy, which follows your live Omarchy
  theme. `Ctrl+Shift+S` cycles them.
- **Fast on a big store.** Columns paint from the local store first, decks
  switch without reloading, and reads never wait behind relay writes
  (numbers in [docs/PERFORMANCE.md](docs/PERFORMANCE.md)).
- **Relays you can see into.** Settings › Relays shows each relay's NIP-11
  details (name, software, supported NIPs, limits, paid or auth-only), and
  Settings › About shows the version and build.

<table>
<tr>
<td><img src="docs/screenshots/profile-neon.png" alt="A profile in the Neon skin"></td>
<td><img src="docs/screenshots/nests-room-neon.png" alt="A Nests audio room"></td>
</tr>
<tr>
<td><img src="docs/screenshots/article-omarchy.png" alt="An article in the Omarchy skin"></td>
<td><img src="docs/screenshots/palette-omarchy.png" alt="The command palette"></td>
</tr>
</table>

## Security

- **Your key never enters the app.** There is no nsec login. Nevermore signs
  through a remote signer (NIP-46) such as Opal, and every signature is logged.
- **Secrets stay in the system keyring.** Signer secrets, the wallet
  connection and the database key never go in files, logs or command lines.
- **Everything stored is encrypted.** The local database is SQLCipher.
- **The assistant can't act on its own.** It reads and organizes. Anything that
  would be signed (a post, a follow, a zap) waits in an approval tray for you.
- **Lists are edited, never replaced.** Follows, mutes and bookmarks are
  changed one entry at a time, and nothing is written if the current list
  can't be read.
- **Untrusted content is plain text.** Links show where they really go, and
  media from people you don't follow loads only when you click it.
- **Wallet limits.** Zaps have a per-zap cap, a daily budget, and a
  confirmation threshold.

## Keys

| Key | Does |
|---|---|
| `h` / `l` | previous / next column |
| `j` / `k` | next / previous note |
| `r` / `f` / `b` / `z` | reply / like / repost / zap |
| `n` | new note |
| `a` / `e` | add / edit a column |
| `/` | search |
| `Ctrl+K` | command palette and assistant |
| `Ctrl+Tab` | next deck |
| `Ctrl+,` | settings |

## Installing

Download from [Releases](https://github.com/derekross/nevermore/releases):

- **Arch and Omarchy:** `sudo pacman -U nevermore-*.pkg.tar.zst`
- **Other Linux:** the AppImage. `chmod +x Nevermore-*-x86_64.AppImage`, then
  run it. Secrets go in your desktop's keyring (GNOME Keyring or KWallet);
  without one, Nevermore asks for a passphrase instead.
- **macOS (Apple silicon):** the `.dmg`. It isn't notarized yet: the first
  time, right-click the app and choose Open.
- **Windows:** unzip and run `nevermore.exe`. It isn't signed yet, so
  SmartScreen asks first.

## Building

Needs Rust (stable), Qt 6 (tested with 6.12: base, declarative, multimedia, svg,
shadertools), Opus and ALSA. A Secret Service keyring (GNOME Keyring or
KWallet) must be running.

```sh
# Arch
sudo pacman -S --needed rustup qt6-base qt6-declarative qt6-multimedia qt6-svg \
  qt6-shadertools opus alsa-lib openssl perl
cargo run --release -p nevermore
```

Arch package: `cd packaging/arch && makepkg -si`.

After an update, the first launch may upgrade the local store once (new
indexes, a counts table). On a large store that takes a little longer than a
normal start; your data stays where it is.

macOS and Windows builds run in CI weekly and for every release tag; the AppImage is
built by `packaging/appimage/build.sh` (see `.github/workflows/release.yml`).

## Testing

```sh
cargo test --workspace              # unit tests
cargo test --workspace -- --ignored # end-to-end, needs `nak` for a local relay
```

- `packaging/dev/audio-device-test.sh` runs speakers, microphone and voice
  notes through PipeWire on a silent virtual device.
- `packaging/dev/nests-web-interop/run.sh` checks Nests audio both ways against
  the Nests web client, on Nests' servers, using throwaway keys.

## Layout

| Crate | What |
|---|---|
| `nevermore` | the app: Qt Quick UI (QML) and its Rust bridge (cxx-qt) |
| `nm-core` | relays, feeds, publishing, messages, zaps, media, sync |
| `nm-store` | the encrypted local database (SQLCipher, full-text search) |
| `nm-signer` | remote signing (NIP-46, Opal) with an audit log |
| `nm-keyring` | secrets in the OS keyring |
| `nm-trust` | web of trust, attestations, spam filters |
| `nm-nests` | Nests audio rooms over MoQ, Opus and system audio |

## Licence

MIT. See [LICENSE](LICENSE). Deck icons are from [Lucide](https://lucide.dev)
(ISC, some MIT: `crates/nm-core/assets/LICENSE-lucide.txt`). The spam model in `crates/nm-trust/nspam` is
Barry Deen's, also MIT.
