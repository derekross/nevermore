//! Note content → segments → safe styled text for QML.
//!
//! Content from the network is untrusted. Everything is HTML-escaped; the only
//! markup produced is `<br>` and `<a href="…">` with hrefs we construct
//! ourselves: `nostr:` (opened in-app), `hashtag:` (in-app), or the original
//! `http(s)` URL with its real host shown as the link text.

use nm_core::nostr_sdk::prelude::*;

#[derive(Debug, Clone, PartialEq)]
pub enum Seg {
    Text(String),
    Break,
    Mention(PublicKey),
    /// A reference to an address (article etc.), kept as its bech32 for linking.
    /// A NIP-19 reference that isn't a quote: (bech32, short label).
    Reference(String, String),
    /// A quoted note, shown as an embedded card below the text.
    Quote(EventId),
    /// An article (its address), shown as an embedded card below the text.
    Article(Coordinate),
    Link(Url),
    Hashtag(String),
    /// NIP-30 custom emoji. The image only loads for trusted authors.
    Emoji {
        code: String,
        url: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Content {
    pub segs: Vec<Seg>,
    /// Image URLs pulled out of the text, shown below it.
    pub images: Vec<String>,
    /// Video URLs pulled out of the text, shown below it.
    pub videos: Vec<String>,
    /// Pubkeys mentioned, so their names can be looked up.
    pub mentions: Vec<PublicKey>,
    /// Quoted notes, in order, with relay hints from `nevent`s.
    pub quotes: Vec<(EventId, Vec<RelayUrl>)>,
    /// Articles linked by address, in order, with the links' relay hints.
    pub articles: Vec<(Coordinate, Vec<RelayUrl>)>,
    /// Lightning invoices pulled out of the text, shown as cards below it.
    pub invoices: Vec<String>,
}

/// An invoice word goes to the cards (up to four) instead of the text.
fn take_invoice(c: &mut Content, word: &str) -> bool {
    if !nm_core::invoice::is_invoice(word) {
        return false;
    }
    if c.invoices.len() < 4 {
        let raw = word.trim();
        let raw = raw.get(10..).filter(|_| raw[..10].eq_ignore_ascii_case("lightning:")).unwrap_or(raw);
        c.invoices.push(raw.to_ascii_lowercase());
    }
    true
}

const IMAGE_EXT: &[&str] = &[".jpg", ".jpeg", ".png", ".gif", ".webp", ".avif"];
const VIDEO_EXT: &[&str] = &[".mp4", ".webm", ".mov", ".m4v"];

fn is_video(url: &Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    VIDEO_EXT.iter().any(|ext| path.ends_with(ext))
}

fn is_image(url: &Url) -> bool {
    let path = url.path().to_ascii_lowercase();
    IMAGE_EXT.iter().any(|ext| path.ends_with(ext))
}

/// NIP-30 emoji declared in an event's tags: shortcode → https image URL.
pub fn emoji_tags(event: &Event) -> std::collections::HashMap<String, String> {
    event
        .tags
        .iter()
        .filter_map(|t| {
            let s = t.as_slice();
            (s.first().map(String::as_str) == Some("emoji")).then_some(())?;
            let code = s.get(1)?;
            let url = s.get(2)?;
            let valid = !code.is_empty()
                && code.len() <= 64
                && code.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
                && url.starts_with("https://");
            valid.then(|| (code.clone(), url.clone()))
        })
        .collect()
}

/// Split text on `:code:` for known emoji.
fn split_emoji(text: &str, emoji: &std::collections::HashMap<String, String>, segs: &mut Vec<Seg>) {
    if emoji.is_empty() || !text.contains(':') {
        return push_text(segs, text);
    }
    let mut rest = text;
    while let Some(start) = rest.find(':') {
        let after = &rest[start + 1..];
        match after.find(':') {
            Some(end) if emoji.contains_key(&after[..end]) => {
                push_text(segs, &rest[..start]);
                let code = after[..end].to_string();
                let url = emoji[&code].clone();
                segs.push(Seg::Emoji { code, url });
                rest = &after[end + 1..];
            }
            _ => {
                push_text(segs, &rest[..start + 1]);
                rest = after;
            }
        }
    }
    push_text(segs, rest);
}

/// A person, a note or an address named in the text.
fn push_nostr(c: &mut Content, n: Nip21) {
    match n {
        Nip21::Pubkey(pk) => {
            c.mentions.push(pk);
            c.segs.push(Seg::Mention(pk));
        }
        Nip21::Profile(p) => {
            c.mentions.push(p.public_key);
            c.segs.push(Seg::Mention(p.public_key));
        }
        Nip21::EventId(id) => {
            if !c.quotes.iter().any(|(q, _)| *q == id) && c.quotes.len() < 4 {
                c.quotes.push((id, Vec::new()));
            }
            c.segs.push(Seg::Quote(id));
        }
        Nip21::Event(e) => {
            if !c.quotes.iter().any(|(q, _)| *q == e.event_id) && c.quotes.len() < 4 {
                c.quotes.push((e.event_id, e.relays.clone()));
            }
            c.segs.push(Seg::Quote(e.event_id));
        }
        Nip21::Coordinate(a)
            if a.coordinate.kind == Kind::LongFormTextNote
                && (c.articles.len() < 4 || c.articles.iter().any(|(at, _)| *at == a.coordinate)) =>
        {
            if !c.articles.iter().any(|(at, _)| *at == a.coordinate) {
                c.articles.push((a.coordinate.clone(), a.relays.clone()));
            }
            c.segs.push(Seg::Article(a.coordinate));
        }
        Nip21::Coordinate(a) => {
            let label = reference_label(a.coordinate.kind.as_u16());
            let bech = a.to_bech32().unwrap_or_default();
            c.segs.push(Seg::Reference(bech, label));
        }
    }
}

/// What an njump link shows, if Nevermore has a screen for it. It's then
/// treated as the `nostr:` link it stands for; other links stay links.
fn njump_target(url: &Url) -> Option<Nip21> {
    let n = Nip21::parse(&format!("nostr:{}", nm_core::nostr_code(url.as_str())?)).ok()?;
    match &n {
        Nip21::Coordinate(a) if !matches!(a.coordinate.kind.as_u16(), 30023 | 30311 | 30312) => None,
        _ => Some(n),
    }
}

/// Parse note text (without custom emoji).
#[cfg(test)]
pub fn parse(text: &str) -> Content {
    parse_with_emoji(text, &Default::default())
}

/// Parse note text, turning `:code:` into custom emoji declared in the event.
pub fn parse_with_emoji(text: &str, emoji: &std::collections::HashMap<String, String>) -> Content {
    let mut c = Content::default();
    for token in NostrParser::new().parse(text) {
        match token {
            Token::Text(t) if t.to_ascii_lowercase().contains("ln") => {
                // Invoice words go to cards; the rest stays text.
                let mut kept = String::new();
                for piece in t.split_inclusive(char::is_whitespace) {
                    let word = piece.trim_end();
                    if take_invoice(&mut c, word) {
                        kept.push_str(&piece[word.len()..]);
                    } else {
                        kept.push_str(piece);
                    }
                }
                split_emoji(&kept, emoji, &mut c.segs)
            }
            Token::Text(t) => split_emoji(t, emoji, &mut c.segs),
            Token::Whitespace => push_text(&mut c.segs, " "),
            Token::LineBreak => c.segs.push(Seg::Break),
            Token::Hashtag(h) => c.segs.push(Seg::Hashtag(h.to_string())),
            Token::Url(url) => {
                if let Some(n) = njump_target(&url) {
                    push_nostr(&mut c, n);
                } else if matches!(url.scheme(), "http" | "https") {
                    // Media loads by itself, so only from the public,
                    // encrypted web; anything else stays a link to click.
                    let loads = nm_core::network::public_web(url.as_str());
                    if loads && is_image(&url) && c.images.len() < 8 {
                        c.images.push(url.to_string());
                    } else if loads && is_video(&url) && c.videos.len() < 4 {
                        c.videos.push(url.to_string());
                    } else {
                        c.segs.push(Seg::Link(url));
                    }
                } else if !take_invoice(&mut c, url.as_str()) {
                    push_text(&mut c.segs, url.as_str());
                }
            }
            Token::Nostr(n) => push_nostr(&mut c, n),
        }
    }
    // Drop trailing breaks left behind by image-only lines.
    while matches!(c.segs.last(), Some(Seg::Break) | Some(Seg::Text(_))) {
        match c.segs.last() {
            Some(Seg::Break) => {
                c.segs.pop();
            }
            Some(Seg::Text(t)) if t.trim().is_empty() => {
                c.segs.pop();
            }
            _ => break,
        }
    }
    c
}

fn push_text(segs: &mut Vec<Seg>, t: &str) {
    if let Some(Seg::Text(prev)) = segs.last_mut() {
        prev.push_str(t);
    } else {
        segs.push(Seg::Text(t.to_string()));
    }
}

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Link text for a URL: its real host and a short path.
pub fn link_label(url: &Url) -> String {
    let host = url.host_str().unwrap_or("link").trim_start_matches("www.");
    let path = url.path().trim_end_matches('/');
    // The host is what says where a link goes, and its end is what counts
    // ("accounts.google.com.signin.evil.example" is evil.example): it's
    // never cut from the right. The path gives way first; a host too long
    // by itself loses its start.
    const MOST: usize = 42;
    let host_len = host.chars().count();
    if host_len > MOST {
        let tail: String = host.chars().skip(host_len - (MOST - 1)).collect();
        return format!("…{tail}");
    }
    let mut label = format!("{host}{path}");
    if label.chars().count() > MOST {
        label = label.chars().take(MOST - 1).collect::<String>() + "…";
    }
    label
}

/// Styled text (Qt `Text.StyledText`) for the segments. `name` looks up a
/// display name for a mention.
/// `show_images`: load custom emoji images (only for trusted authors).
// "#010203" is a placeholder the note card replaces with the skin's link color.
pub const LINK_STYLE: &str = "color:#010203;text-decoration:none";
const MENTION_STYLE: &str = "color:#010203;text-decoration:none;font-weight:600";

pub fn anchor(href: &str, label: &str, style: &str) -> String {
    format!("<a href=\"{}\" style=\"{style}\">{}</a>", escape(href), escape(label))
}

/// What an naddr points at, in a few words.
fn reference_label(kind: u16) -> String {
    match kind {
        30023 => "an article",
        30024 => "a draft",
        30777 => "a column",
        30000 => "a follow set",
        39089 => "a follow pack",
        30311 => "a live stream",
        30312 => "a room",
        30617 => "a git repository",
        32267 => "an app",
        35128 => "a site",
        30402 => "a listing",
        31922 | 31923 => "an event",
        34235 | 34236 => "a video",
        36767 => "a theme",
        30030 => "an emoji set",
        _ => "a Nostr post",
    }
    .to_string()
}

/// Every non-media web link, in order (the first gets a preview card).
pub fn links(c: &Content) -> Vec<String> {
    c.segs
        .iter()
        .filter_map(|s| match s {
            Seg::Link(u) if u.scheme() == "https" => Some(u.to_string()),
            _ => None,
        })
        .collect()
}

/// The link that gets the note's preview card: a song or an episode if the
/// note has one (its card is a player, and people often put the song after
/// another link or a picture), otherwise the first link.
pub fn card_link(c: &Content) -> Option<String> {
    let all = links(c);
    all.iter().find(|u| nm_core::links::song_link(u)).cloned().or_else(|| all.into_iter().next())
}

pub fn to_styled(segs: &[Seg], name: impl Fn(&PublicKey) -> Option<String>, show_images: bool) -> String {
    let mut out = String::new();
    for seg in segs {
        match seg {
            Seg::Text(t) => out.push_str(&escape(t)),
            Seg::Break => out.push_str("<br>"),
            Seg::Mention(pk) => {
                let npub = pk.to_bech32().unwrap_or_default();
                let label = name(pk).unwrap_or_else(|| crate::rows::short_npub(pk));
                out.push_str(&anchor(&format!("nostr:{npub}"), &format!("@{label}"), MENTION_STYLE));
            }
            Seg::Reference(bech, label) => {
                out.push_str(&anchor(&format!("nostr:{bech}"), &format!("↗ {label}"), LINK_STYLE));
            }
            // Shown as a card below the text.
            Seg::Quote(_) | Seg::Article(_) => {}
            Seg::Link(url) => {
                out.push_str(&anchor(url.as_str(), &link_label(url), LINK_STYLE));
            }
            Seg::Hashtag(h) => {
                out.push_str(&anchor(&format!("hashtag:{h}"), &format!("#{h}"), LINK_STYLE));
            }
            Seg::Emoji { code, url } if show_images => out.push_str(&format!(
                "<img src=\"{}\" width=\"20\" height=\"20\" alt=\":{}:\">",
                escape(url),
                escape(code)
            )),
            Seg::Emoji { code, .. } => out.push_str(&escape(&format!(":{code}:"))),
        }
    }
    // A quote or picture written on its own line at the end is shown below
    // the text: the blank lines that led up to it would only be a gap.
    loop {
        let trimmed = out.trim_end();
        let trimmed = trimmed.strip_suffix("<br>").unwrap_or(trimmed);
        if trimmed.len() == out.len() {
            break;
        }
        out.truncate(trimmed.len());
    }
    out
}

/// One-line plain text for previews: mentions as @name, links as their short
/// label, images and quotes dropped.
pub fn to_plain(text: &str, name: impl Fn(&PublicKey) -> Option<String>, max: usize) -> String {
    let c = parse_with_emoji(text, &Default::default());
    let mut out = String::new();
    for seg in &c.segs {
        match seg {
            Seg::Text(t) => out.push_str(t),
            Seg::Break => out.push(' '),
            Seg::Mention(pk) => {
                out.push('@');
                out.push_str(&name(pk).unwrap_or_else(|| crate::rows::short_npub(pk)));
            }
            Seg::Reference(_, label) => out.push_str(label),
            Seg::Quote(_) => {}
            Seg::Article(_) => out.push_str(&reference_label(30023)),
            Seg::Link(url) => out.push_str(&link_label(url)),
            Seg::Hashtag(h) => {
                out.push('#');
                out.push_str(h);
            }
            Seg::Emoji { code, .. } => out.push_str(&format!(":{code}:")),
        }
    }
    let joined = out.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() > max {
        let mut s: String = joined.chars().take(max).collect();
        s.push('…');
        s
    } else {
        joined
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn njump_links_are_what_they_show() {
        let pk = Keys::generate().public_key();
        let id = EventId::from_byte_array([7; 32]);
        let c = parse(&format!(
            "by https://njump.me/{} see https://njump.to/{}",
            pk.to_bech32().unwrap(),
            id.to_bech32().unwrap()
        ));
        assert!(c.segs.contains(&Seg::Mention(pk)) && c.segs.contains(&Seg::Quote(id)), "{:?}", c.segs);
        assert_eq!(c.quotes.len(), 1);
        assert!(links(&c).is_empty());
        // Nothing here shows a follow set, and njump's front page is a page.
        let set = Coordinate::new(Kind::FollowSet, pk).identifier("x").to_bech32().unwrap();
        for link in [format!("https://njump.me/{set}"), "https://njump.me/about".into()] {
            assert_eq!(links(&parse(&link)).len(), 1, "{link}");
        }
    }

    #[test]
    fn link_labels_never_hide_where_a_link_goes() {
        let label = |u: &str| link_label(&Url::parse(u).unwrap());
        assert_eq!(label("https://www.example.com/a/"), "example.com/a");
        // A long path gives way; the host stays whole.
        let long = label("https://example.com/a/very/long/path/that/goes/on/and/on/for/ever");
        assert!(long.starts_with("example.com/a/very") && long.ends_with('…') && long.chars().count() == 42, "{long}");
        // A long host keeps its end: that's the site.
        let sly = label("https://accounts.google.com.signin.verify.session.evil.example/login");
        assert!(sly.starts_with('…') && sly.ends_with("session.evil.example"), "{sly}");
    }

    #[test]
    fn invoices_become_cards() {
        let inv = "lnbc2500u1pvjluezsp5zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zyg3zygspp5qqqsyqcyq5rqwzqfqqqsyqcyq5rqwzqfqqqsyqcyq5rqwzqfqypqdq5xysxxatsyp3k7enxv4jsxqzpu9qrsgquk0rl77nj30yxdy8j9vdx85fkpmdla2087ne0xh8nhedh8w27kyke0lp53ut353s06fv3qfegext0eh0ymjpf39tuven09sam30g4vgpfna3rh";
        for text in [format!("Coffee? {inv} thanks"), format!("Coffee? lightning:{} thanks", inv.to_uppercase())] {
            let c = parse(&text);
            assert_eq!(c.invoices, vec![inv.to_string()], "{text}");
            let shown = to_styled(&c.segs, |_| None, false);
            assert!(!shown.to_lowercase().contains("lnbc"), "{shown}");
            assert!(shown.contains("Coffee?") && shown.contains("thanks"));
        }
        // Lookalikes stay text.
        assert!(parse("lnbc is a prefix").invoices.is_empty());
    }

    #[test]
    fn plain_previews_name_mentions() {
        let k = Keys::generate().public_key();
        let text = format!("hi nostr:{} see https://example.com/x.jpg #tag", k.to_bech32().unwrap());
        let plain = to_plain(&text, |_| Some("Mara".into()), 280);
        assert_eq!(plain, "hi @Mara see #tag");
    }

    #[test]
    fn escapes_untrusted_markup() {
        let c = parse("<b>bold</b> & <script>alert(1)</script>");
        let html = to_styled(&c.segs, |_| None, false);
        assert!(!html.contains("<b>") && !html.contains("<script"));
        assert!(html.contains("&lt;b&gt;bold&lt;/b&gt; &amp;"));
    }

    #[test]
    fn pulls_images_out_and_links_the_rest() {
        let c = parse(
            "look https://example.com/cat.JPG and https://www.example.org/article/very/long/path/name/that/goes/on",
        );
        assert_eq!(c.images, vec!["https://example.com/cat.JPG"]);
        let html = to_styled(&c.segs, |_| None, false);
        assert!(html.contains("href=\"https://www.example.org/article/"));
        assert!(html.contains(">example.org/article/"), "shows the real host: {html}");
        assert!(!html.contains("cat.JPG"));
    }

    #[test]
    fn mentions_use_names_when_known() {
        let pk = Keys::generate().public_key();
        let npub = pk.to_bech32().unwrap();
        let c = parse(&format!("hi nostr:{npub}!"));
        assert_eq!(c.mentions, vec![pk]);
        let named = to_styled(&c.segs, |_| Some("Mara".into()), false);
        assert!(named.contains(&format!("href=\"nostr:{npub}\"")) && named.contains(">@Mara</a>"));
        assert!(named.contains("text-decoration:none"), "no underlines: {named}");
        let unnamed = to_styled(&c.segs, |_| None, false);
        assert!(unnamed.contains("@npub1"));
    }

    #[test]
    fn hashtags_and_line_breaks() {
        let c = parse("line one\n#nostr rocks");
        let html = to_styled(&c.segs, |_| None, false);
        assert!(html.contains("line one<br>"));
        assert!(html.contains("<a href=\"hashtag:nostr\"") && html.contains(">#nostr</a>"));
    }

    #[test]
    fn custom_emoji_only_load_for_trusted_authors() {
        let mut emoji = std::collections::HashMap::new();
        emoji.insert("raven".to_string(), "https://cdn.example/raven.png".to_string());
        let c = parse_with_emoji("hello :raven: and :unknown: ok", &emoji);
        assert!(c.segs.iter().any(|s| matches!(s, Seg::Emoji { code, .. } if code == "raven")));
        let trusted = to_styled(&c.segs, |_| None, true);
        assert!(trusted.contains("<img src=\"https://cdn.example/raven.png\""));
        assert!(trusted.contains(":unknown:"));
        let stranger = to_styled(&c.segs, |_| None, false);
        assert!(!stranger.contains("<img") && stranger.contains(":raven:"));
    }

    #[test]
    fn emoji_tags_must_be_https_and_simple() {
        let k = Keys::generate();
        let e = EventBuilder::new(Kind::TextNote, "x")
            .tags([
                Tag::parse(["emoji", "ok", "https://a.example/ok.png"]).unwrap(),
                Tag::parse(["emoji", "bad", "javascript:alert(1)"]).unwrap(),
                Tag::parse(["emoji", "no spaces", "https://a.example/x.png"]).unwrap(),
            ])
            .finalize(&k)
            .unwrap();
        let tags = emoji_tags(&e);
        assert_eq!(tags.len(), 1);
        assert!(tags.contains_key("ok"));
    }

    #[test]
    fn blank_lines_before_a_quote_at_the_end_leave_no_gap() {
        let id = EventId::from_byte_array([9; 32]);
        let nevent = Nip19Event::new(id).to_bech32().unwrap();
        let c = parse(&format!("Yes\n\nnostr:{nevent}"));
        assert_eq!(c.quotes.len(), 1);
        assert_eq!(to_styled(&c.segs, |_| None, true), "Yes");
        // Lines inside the text stay.
        let c = parse(&format!("one\n\ntwo \n\nnostr:{nevent}\n"));
        assert_eq!(to_styled(&c.segs, |_| None, true), "one<br><br>two");
    }

    #[test]
    fn note_references_become_quotes() {
        let id = EventId::from_byte_array([7; 32]);
        let nevent = Nip19Event::new(id).relays([RelayUrl::parse("wss://relay.example").unwrap()]).to_bech32().unwrap();
        let c = parse(&format!("so true nostr:{nevent}"));
        assert_eq!(c.quotes.len(), 1);
        assert_eq!(c.quotes[0].0, id);
        assert_eq!(c.quotes[0].1.len(), 1, "relay hint kept");
        let html = to_styled(&c.segs, |_| None, false);
        assert!(!html.contains("nevent"), "the reference becomes a card, not text: {html}");
    }

    #[test]
    fn videos_are_pulled_out() {
        let c = parse("watch https://cdn.example/clip.MP4 now");
        assert_eq!(c.videos, vec!["https://cdn.example/clip.MP4"]);
        assert!(!to_styled(&c.segs, |_| None, false).contains("clip"));
    }

    #[test]
    fn non_web_urls_stay_text() {
        let c = parse("javascript:alert(1) ftp://x.example/y");
        let html = to_styled(&c.segs, |_| None, false);
        assert!(!html.contains("href=\"javascript"));
        assert!(!html.contains("href=\"ftp"));
    }

    #[test]
    fn article_links_are_cards() {
        let at = Coordinate::new(Kind::LongFormTextNote, Keys::generate().public_key()).identifier("post");
        let naddr = at.to_bech32().unwrap();
        let c = parse(&format!("read this\nnostr:{naddr} or https://njump.me/{naddr}"));
        assert_eq!(c.articles.iter().map(|(a, _)| a).collect::<Vec<_>>(), [&at], "one card, however often it's linked");
        let shown = to_styled(&c.segs, |_| None, false);
        assert!(shown.starts_with("read this") && !shown.contains("article"), "{shown}");
        assert_eq!(to_plain(&format!("see nostr:{naddr}"), |_| None, 80), "see an article");
    }
}
