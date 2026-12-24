//! Cards for kinds beyond notes: articles, pictures, video, highlights, polls,
//! calendar events, listings, git, apps, nsites, emoji sets, live streams,
//! rooms, follow packs and themes. One shape for all, so one QML component
//! draws them:
//!
//! `{type, title, summary, image, quote, source, meta: [..], links:
//! [{label, url}], options: [{id, label}], multi, swatches: [..], emojis:
//! [{code, url}]}` with absent fields left out.
//!
//! Pure functions; every URL is checked (http(s) or nostr: only) and every
//! string is plain text (QML shows them as such).

use nm_core::nostr_sdk::prelude::*;
use serde_json::{Map, Value, json};

/// Web gateway for nsites (NIP-5A canonical host formats).
pub const NSITE_GATEWAY: &str = "nsite.lol";

fn tag<'a>(e: &'a Event, name: &str) -> Option<&'a str> {
    e.tags.iter().find(|t| t.kind() == name).and_then(|t| t.content()).map(str::trim).filter(|s| !s.is_empty())
}

fn tags<'a>(e: &'a Event, name: &'a str) -> impl Iterator<Item = &'a [String]> + 'a {
    e.tags.iter().filter(move |t| t.kind() == name).map(|t| t.as_slice())
}

/// A web address from a tag, if it really is one: it parses, has a host,
/// and holds nothing that could pass for markup or a second address where
/// it's shown.
fn web(url: &str) -> Option<String> {
    let u = url.trim();
    if u.len() >= 2048 || u.chars().any(|c| c.is_whitespace() || c.is_control() || matches!(c, '<' | '>' | '"')) {
        return None;
    }
    let parsed = Url::parse(u).ok()?;
    let public = parsed.host_str().is_some_and(nm_core::network::public_host);
    (matches!(parsed.scheme(), "https" | "http") && public).then(|| u.to_string())
}

/// As `web`, for media that loads by itself: encrypted too.
fn media(url: &str) -> Option<String> {
    web(url).filter(|u| nm_core::network::public_web(u))
}

fn cap(s: &str, n: usize) -> String {
    let joined = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if joined.chars().count() > n { format!("{}…", joined.chars().take(n).collect::<String>()) } else { joined }
}

/// Media in `imeta` tags (NIP-92 / NIP-68 / NIP-71): (images, videos).
pub fn coordinate(e: &Event) -> Coordinate {
    Coordinate::new(e.kind, e.pubkey).identifier(e.tags.identifier().unwrap_or_default())
}

/// The stream or room's `naddr`, with up to two relays from its `relays` tag
/// so other apps can find it.
pub fn share_address(e: &Event) -> String {
    let relays: Vec<RelayUrl> = e
        .tags
        .iter()
        .find(|t| t.kind() == "relays")
        .map(|t| t.as_slice().iter().skip(1).filter_map(|u| RelayUrl::parse(u).ok()).take(2).collect())
        .unwrap_or_default();
    Nip19Coordinate::new(coordinate(e), relays).to_bech32().unwrap_or_default()
}

/// The shape of each picture or video an `imeta` tag gives a size for:
/// (url, width / height). A list can leave the right room for a picture
/// before it loads, so the notes below it don't jump when it arrives.
pub fn imeta_shapes(e: &Event) -> Vec<(String, f32)> {
    tags(e, "imeta")
        .filter_map(|t| {
            let field = |k: &str| t.iter().skip(1).find_map(|f| f.strip_prefix(k).map(|v| v.trim().to_string()));
            let url = field("url ")?;
            let dim = field("dim ")?;
            let (w, h) = dim.split_once('x')?;
            let (w, h) = (w.trim().parse::<f32>().ok()?, h.trim().parse::<f32>().ok()?);
            // Sizes are whatever the author's app wrote: only believable ones.
            (w >= 1.0 && h >= 1.0 && w <= 100_000.0 && h <= 100_000.0).then_some((url, w / h))
        })
        .take(16)
        .collect()
}

pub fn imeta_media(e: &Event) -> (Vec<String>, Vec<String>) {
    let (mut images, mut videos) = (Vec::new(), Vec::new());
    for t in tags(e, "imeta") {
        let field = |k: &str| t.iter().skip(1).find_map(|f| f.strip_prefix(k).map(|v| v.trim().to_string()));
        let Some(url) = field("url ").and_then(|u| media(&u)) else { continue };
        let mime = field("m ").unwrap_or_default();
        let lower = url.to_lowercase();
        let video = mime.starts_with("video/")
            || [".mp4", ".webm", ".mov", ".m4v", ".m3u8"]
                .iter()
                .any(|x| lower.split('?').next().unwrap_or("").ends_with(x));
        if video {
            videos.push(url);
        } else if mime.is_empty() || mime.starts_with("image/") {
            images.push(url);
        }
    }
    images.truncate(8);
    videos.truncate(2);
    (images, videos)
}

/// The kinds whose media come from imeta rather than the text.
pub fn media_kind(kind: u16) -> bool {
    matches!(kind, 20 | 21 | 22 | 34235 | 34236)
}

/// 32 bytes as 50 lowercase base-36 digits (NIP-5A `pubkeyB36`).
pub fn base36(bytes: &[u8; 32]) -> String {
    let mut num: Vec<u8> = bytes.to_vec();
    let mut digits = Vec::new();
    while num.iter().any(|b| *b != 0) {
        let mut rem: u32 = 0;
        for b in num.iter_mut() {
            let cur = (rem << 8) | *b as u32;
            *b = (cur / 36) as u8;
            rem = cur % 36;
        }
        digits.push(b"0123456789abcdefghijklmnopqrstuvwxyz"[rem as usize]);
    }
    while digits.len() < 50 {
        digits.push(b'0');
    }
    digits.reverse();
    String::from_utf8(digits).unwrap_or_default()
}

/// Where an nsite can be opened in a browser.
pub fn nsite_url(e: &Event) -> Option<String> {
    match e.kind.as_u16() {
        15128 => Some(format!("https://{}.{NSITE_GATEWAY}/", e.pubkey.to_bech32().ok()?)),
        35128 => {
            let d = tag(e, "d")?;
            let ok = d.len() <= 13
                && !d.ends_with('-')
                && d.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
            ok.then(|| format!("https://{}{d}.{NSITE_GATEWAY}/", base36(&e.pubkey.to_bytes())))
        }
        _ => None,
    }
}

fn when(secs: Option<&str>) -> Option<u64> {
    secs.and_then(|s| s.parse::<u64>().ok()).filter(|t| *t > 0 && *t < 32_503_680_000)
}

/// The card for an event, or None for kinds drawn as notes.
/// A field from the event's first `imeta` tag ("url https://…" → "https://…").
fn imeta_field(e: &Event, name: &str) -> Option<String> {
    let prefix = format!("{name} ");
    e.tags
        .iter()
        .filter(|t| t.kind() == "imeta")
        .flat_map(|t| t.as_slice().iter().skip(1))
        .find_map(|f| f.strip_prefix(&prefix).map(|v| v.trim().to_string()))
}

pub fn card(e: &Event) -> Option<Value> {
    let k = e.kind.as_u16();
    let mut c = Map::new();
    let mut put = |key: &str, v: Value| {
        let empty = matches!(&v, Value::String(s) if s.is_empty()) || matches!(&v, Value::Array(a) if a.is_empty());
        if !empty && !v.is_null() {
            c.insert(key.into(), v);
        }
    };
    let title = ["title", "name", "subject"].iter().find_map(|t| tag(e, t)).map(|t| cap(t, 140));
    let summary = ["summary", "description"].iter().find_map(|t| tag(e, t)).map(|t| cap(t, 400));
    let image = ["image", "thumb", "icon"].iter().find_map(|t| tag(e, t)).and_then(web);
    let mut meta: Vec<String> = Vec::new();
    let mut links: Vec<Value> = Vec::new();
    let link = |label: &str, url: String| json!({ "label": label, "url": url });
    let ty = match k {
        30023 => {
            put("title", json!(title.unwrap_or_else(|| "Untitled article".into())));
            // Its first words, if it has no summary.
            put("summary", json!(summary.unwrap_or_else(|| cap(&e.content, 200))));
            // The header picture loads by itself: encrypted, public web only.
            put("image", json!(tag(e, "image").and_then(media)));
            "article"
        }
        20 => {
            put("title", json!(title));
            put("summary", json!(cap(&e.content, 600)));
            // NIP-36: covered in a gallery until the post is opened.
            if let Some(t) = e.tags.iter().find(|t| t.kind() == "content-warning") {
                let why = cap(t.content().unwrap_or_default(), 80);
                put("warning", json!(if why.is_empty() { "Content warning".to_string() } else { why }));
            }
            "picture"
        }
        21 | 22 | 34235 | 34236 => {
            put("title", json!(title));
            put("summary", json!(cap(&e.content, 600)));
            if let Some(d) = tag(e, "duration").and_then(|d| d.parse::<f64>().ok()) {
                let s = d.round() as u64;
                meta.push(format!("{}:{:02}", s / 60, s % 60));
            }
            if matches!(k, 22 | 34236) {
                meta.push("Short".into());
            }
            "video"
        }
        9802 => {
            put("quote", json!(cap(&e.content, 1200)));
            put("summary", json!(tag(e, "comment").map(|s| cap(s, 400))));
            put("context", json!(tag(e, "context").map(|s| cap(s, 600))));
            // Where it's from: an article (a), a note (e) or a web page (r).
            if let Some(a) = tag(e, "a").filter(|a| a.starts_with("30023:")) {
                links.push(link("Open article", format!("article:{a}")));
            } else if let Some(id) = tag(e, "e").and_then(|i| EventId::from_hex(i).ok()) {
                links.push(link("Open source", format!("thread:{}", id.to_hex())));
            } else if let Some(u) = tags(e, "r").filter_map(|t| t.get(1)).find_map(|u| web(u)) {
                put("source", json!(u.clone()));
                links.push(link("Open page", u));
            }
            "highlight"
        }
        1068 => {
            put("title", json!(cap(&e.content, 400)));
            let options: Vec<Value> = tags(e, "option")
                .filter_map(|t| {
                    Some(json!({ "id": t.get(1)?.chars().take(64).collect::<String>(), "label": cap(t.get(2)?, 200) }))
                })
                .take(20)
                .collect();
            put("options", json!(options));
            put("multi", json!(tag(e, "polltype") == Some("multiplechoice")));
            if let Some(end) = when(tag(e, "endsAt")) {
                put("ends", json!(end));
            }
            "poll"
        }
        31922 | 31923 => {
            put("title", json!(title));
            put("summary", json!(summary.or_else(|| Some(cap(&e.content, 400)))));
            put("image", json!(image));
            if k == 31922 {
                let start = tag(e, "start").unwrap_or("");
                let end = tag(e, "end").filter(|x| *x != start);
                meta.push(match end {
                    Some(end) => format!("📅 {start} – {end}"),
                    None => format!("📅 {start}"),
                });
            } else if let Some(s) = when(tag(e, "start")) {
                put("start", json!(s));
                put("end", json!(when(tag(e, "end"))));
                put("tz", json!(tag(e, "start_tzid")));
            }
            for l in tags(e, "location").filter_map(|t| t.get(1)).take(2) {
                meta.push(format!("📍 {}", cap(l, 120)));
            }
            "calendar"
        }
        30402 => {
            put("title", json!(title));
            put("summary", json!(summary.or_else(|| Some(cap(&e.content, 300)))));
            put("image", json!(image));
            if let Some(p) = tags(e, "price").next() {
                let amount = p.get(1).map(|s| s.as_str()).unwrap_or("");
                let cur = p.get(2).map(|s| s.as_str()).unwrap_or("");
                let per = p.get(3).map(|f| format!(" / {f}")).unwrap_or_default();
                meta.push(cap(&format!("💰 {amount} {cur}{per}"), 60));
            }
            if let Some(l) = tag(e, "location") {
                meta.push(format!("📍 {}", cap(l, 120)));
            }
            if tag(e, "status") == Some("sold") {
                meta.push("Sold".into());
            }
            "listing"
        }
        30617 => {
            put("title", json!(title.or_else(|| tag(e, "d").map(String::from))));
            put("summary", json!(summary));
            for u in tags(e, "web").flat_map(|t| t.iter().skip(1)).filter_map(|u| web(u)).take(1) {
                links.push(link("Browse", u));
            }
            for u in tags(e, "clone").flat_map(|t| t.iter().skip(1)).take(1) {
                meta.push(format!("git clone {}", cap(u, 200)));
            }
            "repo"
        }
        1621 | 1617 | 1618 => {
            let subject = tag(e, "subject").map(|s| cap(s, 140)).or_else(|| {
                e.content
                    .lines()
                    .find(|l| l.starts_with("Subject:"))
                    .map(|l| cap(l.trim_start_matches("Subject:"), 140))
            });
            put("title", json!(subject));
            if k == 1621 {
                put("summary", json!(cap(&e.content, 400)));
            }
            if let Some(a) = tag(e, "a") {
                meta.push(format!("in {}", a.rsplit(':').next().unwrap_or(a)));
            }
            match k {
                1621 => "issue",
                _ => "patch",
            }
        }
        32267 => {
            put("title", json!(title));
            put("summary", json!(summary.or_else(|| Some(cap(&e.content, 300)))));
            put("image", json!(image));
            let platforms: Vec<String> = tags(e, "f").filter_map(|t| t.get(1)).take(6).map(|f| cap(f, 30)).collect();
            if !platforms.is_empty() {
                meta.push(platforms.join(", "));
            }
            if let Some(u) = tag(e, "url").and_then(web) {
                links.push(link("Website", u));
            }
            if let Some(u) = tag(e, "repository").and_then(web) {
                links.push(link("Source", u));
            }
            "app"
        }
        15128 | 35128 => {
            put("title", json!(title.or_else(|| tag(e, "d").map(String::from)).or(Some("Website".into()))));
            put("summary", json!(summary));
            let files = tags(e, "path").count();
            if files > 0 {
                meta.push(format!("{files} files"));
            }
            if let Some(u) = nsite_url(e) {
                links.push(link("Open site", u));
            }
            "site"
        }
        30030 => {
            put("title", json!(title.or_else(|| tag(e, "d").map(String::from))));
            let emojis: Vec<Value> = tags(e, "emoji")
                .filter_map(|t| {
                    let code = t.get(1)?;
                    let ok = !code.is_empty()
                        && code.len() <= 64
                        && code.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-');
                    ok.then(|| Some(json!({ "code": code, "url": web(t.get(2)?)? })))?
                })
                .take(60)
                .collect();
            put("emojis", json!(emojis));
            "emoji"
        }
        30311 | 30312 => {
            put("naddr", json!(share_address(e)));
            put("title", json!(title));
            put("summary", json!(summary));
            put("image", json!(image));
            let status = tag(e, "status").unwrap_or("planned");
            meta.push(
                match status {
                    "live" | "open" => "🔴 Live now",
                    "ended" | "closed" => "Ended",
                    _ => "Planned",
                }
                .into(),
            );
            if let Some(n) = tag(e, "current_participants").and_then(|n| n.parse::<u32>().ok()) {
                meta.push(format!("{n} watching"));
            }
            if k == 30311
                && let Some(u) = tag(e, "streaming").and_then(web)
            {
                links.push(link("Open stream", u));
            }
            if k == 30311 { "live" } else { "room" }
        }
        30000 | 39089 => {
            put("title", json!(title.or_else(|| tag(e, "d").map(String::from))));
            put("summary", json!(summary));
            put("image", json!(image));
            meta.push(format!("{} people", e.tags.public_keys().count()));
            "people"
        }
        // Voice notes (NIP-A0): the audio, its waveform and length.
        1222 | 1244 => {
            let url = media(e.content.trim()).or_else(|| imeta_field(e, "url").and_then(|u| media(&u)));
            put("audio", json!(url));
            let wave: Vec<u32> = imeta_field(e, "waveform")
                .map(|w| {
                    w.split_whitespace()
                        .filter_map(|n| n.parse::<f64>().ok())
                        .map(|n| n.clamp(0.0, 100.0) as u32)
                        .collect()
                })
                .unwrap_or_default();
            // At most 64 bars: average neighbouring values.
            let bars: Vec<u32> = if wave.len() > 64 {
                let step = wave.len() as f64 / 64.0;
                (0..64)
                    .map(|i| {
                        let (a, b) = ((i as f64 * step) as usize, (((i + 1) as f64 * step) as usize).min(wave.len()));
                        let part = &wave[a..b.max(a + 1)];
                        part.iter().sum::<u32>() / part.len() as u32
                    })
                    .collect()
            } else {
                wave
            };
            put("waveform", json!(bars));
            if let Some(d) = imeta_field(e, "duration").and_then(|d| d.parse::<f64>().ok()).filter(|d| *d > 0.0) {
                put("duration", json!(d.round() as u64));
            }
            "voice"
        }
        // A request to vouch for someone's new key: opens the old profile,
        // where the claim and the vouch button are.
        31872 => {
            put("title", json!("Asked you to vouch for their new key"));
            put("summary", json!(cap(&e.content, 400)));
            if let Some(old) =
                tag(e, "d").and_then(|d| d.strip_prefix("key-migration:")).and_then(|h| PublicKey::from_hex(h).ok())
            {
                links.push(link("Review the claim", format!("profile:{}", old.to_hex())));
            }
            "vouch"
        }
        36767 => {
            put("title", json!(title));
            let swatches: Vec<String> = tags(e, "c")
                .filter_map(|t| t.get(1))
                .filter(|h| h.len() == 7 && h.starts_with('#') && h[1..].chars().all(|c| c.is_ascii_hexdigit()))
                .take(3)
                .cloned()
                .collect();
            put("swatches", json!(swatches));
            "theme"
        }
        _ => return None,
    };
    put("type", json!(ty));
    put("meta", json!(meta));
    put("links", json!(links));
    Some(Value::Object(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn web_addresses_hold_no_markup() {
        assert_eq!(web(" https://example.com/a?b=1 ").as_deref(), Some("https://example.com/a?b=1"));
        for bad in [
            "https://x/<img src=\"https://evil.example/t.png\">",
            "https://x/<b>bold</b>",
            "https://good.example https://evil.example",
            "https://",
            "javascript:alert(1)",
            "file:///etc/passwd",
        ] {
            assert_eq!(web(bad), None, "{bad}");
        }
    }

    fn ev(kind: u16, content: &str, tags: &[&[&str]]) -> Event {
        let keys = Keys::generate();
        EventBuilder::new(Kind::from(kind), content)
            .tags(tags.iter().map(|t| Tag::parse(t.iter().copied()).unwrap()))
            .finalize(&keys)
            .unwrap()
    }

    #[test]
    fn voice_notes_have_audio_waveform_and_duration() {
        let wave: Vec<String> = (0..128).map(|i| (i % 101).to_string()).collect();
        let v = ev(
            1222,
            "https://blossom.example/abc.m4a",
            &[&["imeta", "url https://blossom.example/abc.m4a", &format!("waveform {}", wave.join(" ")), "duration 8"]],
        );
        let c = card(&v).unwrap();
        assert_eq!(c["type"], "voice");
        assert_eq!(c["audio"], "https://blossom.example/abc.m4a");
        assert_eq!(c["duration"], 8);
        assert_eq!(c["waveform"].as_array().unwrap().len(), 64);
        let bare = card(&ev(1244, "javascript:alert(1)", &[])).unwrap();
        assert!(bare.get("audio").is_none(), "only web audio");
    }

    #[test]
    fn picture_shapes_come_from_believable_sizes() {
        let e = ev(
            1,
            "",
            &[
                &["imeta", "url https://x.test/a.jpg", "dim 1200x800"],
                &["imeta", "url https://x.test/b.jpg", "dim 0x800"],
                &["imeta", "url https://x.test/c.jpg", "dim wide"],
                &["imeta", "url https://x.test/d.jpg"],
            ],
        );
        assert_eq!(imeta_shapes(&e), vec![("https://x.test/a.jpg".to_string(), 1.5)]);
    }

    #[test]
    fn pictures_and_videos_take_media_from_imeta() {
        let pic = ev(
            20,
            "sunset",
            &[
                &["title", "Evening"],
                &["imeta", "url https://x.test/a.jpg", "m image/jpeg"],
                &["imeta", "url javascript:alert(1)"],
            ],
        );
        assert_eq!(imeta_media(&pic).0, vec!["https://x.test/a.jpg"]);
        let c = card(&pic).unwrap();
        assert_eq!(c["type"], "picture");
        assert_eq!(c["title"], "Evening");
        assert!(c.get("warning").is_none());
        let warned = |reason: &[&str]| card(&ev(20, "", &[reason])).unwrap()["warning"].clone();
        assert_eq!(warned(&["content-warning", "spiders"]), "spiders");
        assert_eq!(warned(&["content-warning"]), "Content warning");
        let vid = ev(34236, "", &[&["imeta", "url https://x.test/v", "m video/mp4"], &["duration", "75"]]);
        assert_eq!(imeta_media(&vid).1, vec!["https://x.test/v"]);
        assert_eq!(card(&vid).unwrap()["meta"], json!(["1:15", "Short"]));
    }

    #[test]
    fn polls_list_options_and_highlights_find_their_source() {
        let poll = ev(
            1068,
            "Best relay?",
            &[&["option", "a1", "Mine"], &["option", "b2", "Yours"], &["polltype", "multiplechoice"]],
        );
        let c = card(&poll).unwrap();
        assert_eq!(c["options"][1]["label"], "Yours");
        assert_eq!(c["multi"], true);
        let hl = ev(9802, "a quoted line", &[&["r", "https://blog.test/post"], &["comment", "so true"]]);
        let c = card(&hl).unwrap();
        assert_eq!(c["quote"], "a quoted line");
        assert_eq!(c["links"][0]["url"], "https://blog.test/post");
        let bad = ev(9802, "x", &[&["r", "file:///etc/passwd"]]);
        assert!(card(&bad).unwrap().get("links").is_none(), "only web links");
    }

    #[test]
    fn calendar_listing_and_git() {
        let date = ev(31922, "", &[&["title", "Meetup"], &["start", "2027-01-05"], &["location", "Manchester"]]);
        assert_eq!(card(&date).unwrap()["meta"], json!(["📅 2027-01-05", "📍 Manchester"]));
        let timed = ev(31923, "", &[&["title", "Call"], &["start", "1800000000"]]);
        assert_eq!(card(&timed).unwrap()["start"], 1800000000);
        let sale = ev(30402, "", &[&["title", "Bike"], &["price", "50", "USD"], &["status", "sold"]]);
        assert_eq!(card(&sale).unwrap()["meta"], json!(["💰 50 USD", "Sold"]));
        let repo =
            ev(30617, "", &[&["d", "nevermore"], &["web", "https://git.test/n"], &["clone", "https://git.test/n.git"]]);
        let c = card(&repo).unwrap();
        assert_eq!(c["title"], "nevermore");
        assert_eq!(c["links"][0]["label"], "Browse");
    }

    #[test]
    fn nsites_use_canonical_gateway_names() {
        assert_eq!(base36(&[0u8; 32]), "0".repeat(50));
        let mut one = [0u8; 32];
        one[31] = 35;
        assert!(base36(&one).ends_with('z'));
        assert_eq!(base36(&[0xff; 32]), "6dp5qcb22im238nr3wvp0ic7q99w035jmy2iw7i6n43d37jtof");
        let root = ev(15128, "", &[&["path", "/index.html", "aa"]]);
        assert!(nsite_url(&root).unwrap().starts_with("https://npub1"));
        let named = ev(35128, "", &[&["d", "blog"]]);
        let u = nsite_url(&named).unwrap();
        assert!(
            u.ends_with(&format!("blog.{NSITE_GATEWAY}/"))
                && u.len() == "https://".len() + 50 + 4 + 1 + NSITE_GATEWAY.len() + 1
        );
        assert!(nsite_url(&ev(35128, "", &[&["d", "Bad.Name"]])).is_none());
    }

    #[test]
    fn notes_have_no_card() {
        assert!(card(&ev(1, "hi", &[])).is_none());
    }
}
