//! Fuzzing (stable Rust, seeded and repeatable): hostile note text, markdown
//! and events through the tokenizer and renderers. Each must never panic,
//! and nothing from the input may become markup or a non-web link.
//! `NEVERMORE_FUZZ_ITERS` raises the iteration count for longer runs.

use nm_core::nostr_sdk::prelude::*;

/// xorshift64*: small, fast, and the same sequence every run.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.max(1))
    }
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub fn pick<'a, T>(&mut self, xs: &'a [T]) -> &'a T {
        &xs[self.below(xs.len())]
    }
}

pub fn iters(default: usize) -> usize {
    std::env::var("NEVERMORE_FUZZ_ITERS").ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// Pieces that tend to break parsers: markup, schemes, nostr URIs, odd
/// unicode, separators.
pub fn pieces() -> Vec<String> {
    let k = Keys::parse("0000000000000000000000000000000000000000000000000000000000000001").unwrap();
    let npub = k.public_key().to_bech32().unwrap();
    let note = EventId::from_byte_array([7; 32]).to_bech32().unwrap();
    let nevent = Nip19Event::new(EventId::from_byte_array([7; 32])).to_bech32().unwrap();
    let naddr = Coordinate::new(Kind::LongFormTextNote, k.public_key()).identifier("x").to_bech32().unwrap();
    [
        "<script>alert(1)</script>",
        "<img src=x onerror=alert(1)>",
        "\"",
        "'",
        "&amp;",
        "&",
        "<",
        ">",
        "</a>",
        "<a href=\"file:///etc/passwd\">",
        "javascript:alert(1)",
        "file:///etc/passwd",
        "data:text/html,<b>x</b>",
        "https://example.com/a.png",
        "https://example.com/v.mp4",
        "http://x.y/\"onmouseover=\"x",
        "https://ex.com/?q=<b>",
        "https://",
        "nostr:",
        "nostr:npub1",
        ":",
        "::",
        ":emoji:",
        ":wave:",
        "#",
        "#tag",
        "#<b>",
        "@",
        "\n",
        "\r\n",
        "\t",
        " ",
        "  ",
        "*",
        "**",
        "_",
        "`",
        "```",
        "> ",
        "# ",
        "[x](javascript:alert(1))",
        "![a](file:///x.png)",
        "[a](https://ok.example)",
        "<!-- -->",
        "\u{202e}",
        "\u{200b}",
        "\u{0}",
        "é",
        "🧑‍🚀",
        "𝔘",
        "\u{fffd}",
        "nostr:nprofile1qqqqqq",
        "www.example.com",
        "ws://relay",
        "wss://relay.example",
    ]
    .iter()
    .map(|s| s.to_string())
    .chain([
        format!("nostr:{npub}"),
        format!("nostr:{note}"),
        format!("nostr:{nevent}"),
        format!("nostr:{naddr}"),
        npub,
    ])
    .collect()
}

pub fn text(r: &mut Rng, pieces: &[String]) -> String {
    let n = r.below(24);
    let mut s = String::new();
    for _ in 0..n {
        match r.below(6) {
            0 => {
                let len = r.below(12);
                s.extend((0..len).map(|_| char::from_u32(r.next() as u32 % 0x3000).unwrap_or('?')));
            }
            1 => s.push(' '),
            _ => s.push_str(r.pick(pieces)),
        }
    }
    s
}

/// Everything in rich text that isn't one of the tags we write ourselves.
fn foreign_markup(html: &str) -> Option<String> {
    let mut rest = html;
    while let Some(i) = rest.find('<') {
        let tag = &rest[i..];
        let end = tag.find('>')?;
        let t = &tag[..=end];
        let ours = [
            "<br>",
            "</a>",
            "<p>",
            "</p>",
            "<b>",
            "</b>",
            "<i>",
            "</i>",
            "<s>",
            "</s>",
            "<code>",
            "</code>",
            "<pre>",
            "</pre>",
            "<ul>",
            "</ul>",
            "<ol>",
            "</ol>",
            "<li>",
            "</li>",
            "<blockquote>",
            "</blockquote>",
            "<hr>",
            "<hr/>",
            "<sup>",
            "</sup>",
            "<table>",
            "</table>",
            "<tr>",
            "</tr>",
            "<td>",
            "</td>",
            "<th>",
            "</th>",
            "<span>",
            "</span>",
            "<em>",
            "</em>",
            "<strong>",
            "</strong>",
            "<del>",
            "</del>",
            "<h1>",
            "<h2>",
            "<h3>",
            "<h4>",
            "<h5>",
            "<h6>",
            "</h1>",
            "</h2>",
            "</h3>",
            "</h4>",
            "</h5>",
            "</h6>",
            "</font>",
            "</div>",
            "</pre>",
            "</tt>",
            "<tt>",
        ]
        .contains(&t)
            || t.starts_with("<a href=\"")
            || t.starts_with("<img src=\"https://")
            || t.starts_with("<font ")
            || t.starts_with("<ol ")
            || t.starts_with("<span style=")
            || t.starts_with("<div style=")
            || t.starts_with("<p style=")
            || t.starts_with("<h")
            || t.starts_with("<pre style=")
            || t.starts_with("<blockquote style=")
            || t.starts_with("<table ")
            || t.starts_with("<td ")
            || t.starts_with("<li ");
        if !ours {
            return Some(t.to_string());
        }
        // Inside our tags, attribute values are escaped: no raw quotes past ours.
        if let Some(after) = t.strip_prefix("<a href=\"") {
            let href = &after[..after.find('"')?];
            let ok = ["https://", "http://", "nostr:", "hashtag:"].iter().any(|p| href.starts_with(p));
            if !ok {
                return Some(t.to_string());
            }
        }
        rest = &tag[end + 1..];
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hostile_name(_: &PublicKey) -> Option<String> {
        Some("<b>\"evil\"</b><script>".into())
    }

    #[test]
    fn note_text_never_becomes_markup() {
        let p = pieces();
        let mut r = Rng::new(0x5eed);
        let emoji: std::collections::HashMap<String, String> =
            [("wave".to_string(), "https://e.example/w.png\"><script>".to_string())].into();
        for i in 0..iters(20_000) {
            let t = text(&mut r, &p);
            let c = crate::content::parse_with_emoji(&t, &emoji);
            for show in [true, false] {
                let html = crate::content::to_styled(&c.segs, hostile_name, show);
                if let Some(bad) = foreign_markup(&html) {
                    panic!("iteration {i}: input {t:?} gave markup {bad:?} in {html:?}");
                }
            }
            let plain = crate::content::to_plain(&t, hostile_name, 80);
            assert!(plain.chars().count() <= 81, "to_plain respects its limit");
            for u in c.images.iter().chain(&c.videos) {
                assert!(u.starts_with("https://") || u.starts_with("http://"), "media only from the web: {u}");
            }
            for u in crate::content::links(&c) {
                assert!(u.starts_with("https://"));
            }
        }
    }

    #[test]
    fn markdown_never_renders_raw_html() {
        let p = pieces();
        let mut r = Rng::new(0xa27);
        for i in 0..iters(5_000) {
            let mut md = String::new();
            for _ in 0..r.below(6) {
                md.push_str(&text(&mut r, &p));
                md.push_str(r.pick(&[
                    "\n",
                    "\n\n",
                    "\n- ",
                    "\n1. ",
                    "\n> ",
                    "\n```\n",
                    "\n| a | b |\n|---|---|\n| ",
                    "\n## ",
                ]));
            }
            for b in crate::markdown::render(&md, hostile_name) {
                match b {
                    crate::markdown::Block::Html { html } => {
                        if let Some(bad) = foreign_markup(&html) {
                            panic!("iteration {i}: markdown {md:?} gave {bad:?}");
                        }
                    }
                    crate::markdown::Block::Image { url, .. } => {
                        assert!(url.starts_with("https://") || url.starts_with("http://"), "image {url}");
                    }
                }
            }
            let _ = crate::markdown::reading_minutes(&md);
        }
    }

    /// Random events of every kind the app draws, with hostile tags.
    #[test]
    fn hostile_events_render_safely() {
        let p = pieces();
        let mut r = Rng::new(0xe7e);
        let keys = Keys::generate();
        let kinds: [u16; 34] = [
            0, 1, 6, 7, 16, 20, 21, 22, 1068, 1111, 1222, 1244, 1311, 1617, 1621, 9735, 9802, 30023, 30311, 30312,
            30402, 30617, 31922, 31923, 31871, 31872, 32267, 34235, 34236, 35128, 15128, 39089, 30030, 36767,
        ];
        let names = [
            "d",
            "e",
            "p",
            "a",
            "q",
            "t",
            "title",
            "summary",
            "image",
            "imeta",
            "url",
            "streaming",
            "status",
            "starts",
            "ends",
            "location",
            "price",
            "r",
            "emoji",
            "waveform",
            "duration",
            "c",
            "f",
            "bg",
            "s",
            "relays",
            "zap",
            "bolt11",
            "description",
            "amount",
            "path",
            "x",
            "m",
            "dim",
            "thumb",
            "clone",
            "web",
            "nonce",
            "poll_type",
            "option",
        ];
        for i in 0..iters(8_000) {
            let kind = *r.pick(&kinds);
            let mut tags = Vec::new();
            for _ in 0..r.below(10) {
                let mut t = vec![r.pick(&names).to_string()];
                for _ in 0..r.below(5) {
                    t.push(match r.below(5) {
                        0 => keys.public_key().to_hex(),
                        1 => (r.next() % 100_000_000_000).to_string(),
                        2 => format!("url {}", r.pick(&p)),
                        _ => text(&mut r, &p),
                    });
                }
                if let Ok(tag) = Tag::parse(t) {
                    tags.push(tag);
                }
            }
            let content = if kind == 0 {
                serde_json::json!({"name": text(&mut r, &p), "picture": r.pick(&p), "about": text(&mut r, &p)})
                    .to_string()
            } else {
                text(&mut r, &p)
            };
            let e = EventBuilder::new(Kind::from(kind), content).tags(tags).finalize(&keys).unwrap();
            let row = crate::rows::row(&e);
            if let Some(c) = &row.content {
                let html = crate::content::to_styled(&c.segs, hostile_name, true);
                assert!(foreign_markup(&html).is_none(), "iteration {i} kind {kind}");
            }
            if let Some(card) = crate::kinds::card(&e) {
                // Any URL a card hands to QML must be a web URL.
                // (Text fields may say anything: QML shows them as plain text.)
                fn urlish(key: &str) -> bool {
                    [
                        "url", "image", "picture", "link", "thumb", "audio", "video", "web", "stream", "src", "icon",
                        "banner", "poster", "media",
                    ]
                    .iter()
                    .any(|k| key.to_ascii_lowercase().contains(k))
                }
                fn check(v: &serde_json::Value, key: &str, i: usize) {
                    match v {
                        serde_json::Value::String(s) if urlish(key) && !s.is_empty() => {
                            let lower = s.to_ascii_lowercase();
                            assert!(
                                lower.starts_with("https://")
                                    || lower.starts_with("http://")
                                    || lower.starts_with("nostr:")
                                    || lower.starts_with("profile:")
                                    || lower.starts_with("live:")
                                    || lower.starts_with("thread:")
                                    || lower.starts_with("article:")
                                    || lower.starts_with("hashtag:"),
                                "iteration {i}: card field {key} carries {s:?}"
                            );
                        }
                        serde_json::Value::Array(a) => a.iter().for_each(|x| check(x, key, i)),
                        serde_json::Value::Object(o) => o.iter().for_each(|(k, x)| check(x, k, i)),
                        _ => {}
                    }
                }
                check(&card, "", i);
            }
            let _ = crate::kinds::imeta_media(&e);
            let _ = crate::kinds::nsite_url(&e);
            let _ = crate::rows::context_of(&e);
            let _ = nm_core::nests::Room::parse(&e);
        }
    }

    /// Qt's `Text` guesses rich text from content (AutoText), so a name like
    /// `<img src=…>` would load a picture past the media gate. Every Text and
    /// Label must say what it shows.
    #[test]
    fn every_qml_text_has_an_explicit_format() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().is_some_and(|x| x == "qml") {
                    out.push(p);
                }
            }
        }
        let mut files = Vec::new();
        walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("qml"), &mut files);
        let mut missing = Vec::new();
        for f in files {
            let s = std::fs::read_to_string(&f).unwrap();
            let b = s.as_bytes();
            for name in ["Text", "Label"] {
                let mut from = 0;
                while let Some(i) = s[from..].find(name).map(|i| i + from) {
                    from = i + name.len();
                    let before = if i == 0 { b' ' } else { b[i - 1] };
                    if before.is_ascii_alphanumeric() || before == b'.' || before == b'_' {
                        continue;
                    }
                    let rest = s[from..].trim_start();
                    if !rest.starts_with('{') {
                        continue;
                    }
                    // This block's own text, nested blocks left out.
                    let start = from + (s[from..].len() - rest.len()) + 1;
                    let (mut depth, mut own, mut j) = (1, String::new(), start);
                    while depth > 0 && j < b.len() {
                        match b[j] {
                            b'{' => depth += 1,
                            b'}' => depth -= 1,
                            c if depth == 1 => own.push(c as char),
                            _ => {}
                        }
                        j += 1;
                    }
                    if !own.contains("textFormat") {
                        let line = s[..i].matches('\n').count() + 1;
                        missing.push(format!("{}:{line}", f.display()));
                    }
                }
            }
        }
        assert!(
            missing.is_empty(),
            "Text without textFormat (use Text.PlainText for anything from the network):\n{}",
            missing.join("\n")
        );
    }
}
