//! Link previews (title, description, picture from a page's OpenGraph tags;
//! YouTube via its oEmbed endpoint) and YouTube playback in the app.
//!
//! Fetching a preview contacts the site, so the app asks only for links in
//! posts whose media it would load anyway (you and people you follow) or when
//! you click. Pages are read as text: nothing in them runs.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{Core, CoreError};

const MAX_PAGE: usize = 512 * 1024;
const MAX_TRACKS: usize = 100;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LinkPreview {
    pub url: String,
    pub site: String,
    pub title: String,
    pub description: String,
    /// https only.
    pub image: String,
    /// A YouTube video that can play in the app.
    pub youtube: bool,
    /// A song or episode that can play in the app: its audio (https), from
    /// a Wavlake, Fountain or OnlyBoosts page. "" for none. An album's is its first track.
    pub audio: String,
    /// An album's tracks, in order. Empty for anything else.
    #[serde(default)]
    pub tracks: Vec<Track>,
}

/// One track of an album.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub title: String,
    /// https, on the public web.
    pub audio: String,
}

/// A page of one of the music and podcast services whose songs play in
/// the app. All are Nostr apps people share from, and name the track's
/// audio in the page: `og:audio`, or on OnlyBoosts the page's own player.
pub fn music_site(url: &str) -> bool {
    on_site(url, &["wavlake.com", "fountain.fm", "onlyboosts.social"])
}

/// Whether a link goes to one of these sites, or a part of one.
fn on_site(url: &str, sites: &[&str]) -> bool {
    let Some(host) = nostr_sdk::prelude::Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_ascii_lowercase))
    else {
        return false;
    };
    sites.iter().any(|site| host == *site || host.ends_with(&format!(".{site}")))
}

fn cache() -> &'static Mutex<HashMap<String, Option<LinkPreview>>> {
    static C: OnceLock<Mutex<HashMap<String, Option<LinkPreview>>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// The first part of a link's path: "track" of `/track/abc`.
fn section(url: &str) -> Option<String> {
    nostr_sdk::prelude::Url::parse(url).ok()?.path_segments()?.next().map(str::to_string)
}

/// A Fountain album. (Its page names no `og:audio`, but does list its tracks.)
fn album_link(url: &str) -> bool {
    on_site(url, &["fountain.fm"]) && section(url).as_deref() == Some("album")
}

/// A link to a song, an episode or a Fountain album (not a show or an
/// artist): the kind of link whose card is a player.
pub fn song_link(url: &str) -> bool {
    album_link(url) || music_site(url) && matches!(section(url).as_deref(), Some("track" | "episode"))
}

/// An audio address a page chose, if it may be played: https, on the public
/// web. (It's only fetched when you press play.)
fn playable(audio: &str) -> bool {
    audio.starts_with("https://") && crate::network::public_web(audio)
}

/// The JavaScript string that starts right after its opening quote.
fn js_string(s: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = s.chars();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' | 'r' | 't' => out.push(' '),
                c @ ('u' | 'x') => {
                    let hex: String = chars.by_ref().take(if c == 'u' { 4 } else { 2 }).collect();
                    out.push(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).unwrap_or('\u{fffd}'));
                }
                c => out.push(c),
            },
            c => out.push(c),
        }
    }
}

/// An album's tracks, from the data in Fountain's page. (Inside a string a
/// quote is escaped, so `audio:"` is always a real field.)
fn album_tracks(html: &str) -> Vec<Track> {
    let Some(list) = html.find("tracks:$R[").map(|i| &html[i..]) else { return Vec::new() };
    let field = |part: &str, name: &str| part.find(name).and_then(|i| js_string(&part[i + name.len()..]));
    list.split("_type:\"TRACK\"")
        .skip(1)
        .filter_map(|part| {
            let audio = field(part, "audio:\"").filter(|a| playable(a))?;
            Some(Track { title: clip(&field(part, "title:\"").unwrap_or_default(), 200), audio })
        })
        .take(MAX_TRACKS)
        .collect()
}

/// The audio of a page's own player: its first `<audio src="…">`. (On an
/// OnlyBoosts episode the ones listed further down are plain links.)
fn page_player(html: &str) -> Option<String> {
    let at = html.find("<audio ")?;
    let tag = &html[at..];
    attr(&tag[..tag.find('>')?], "src")
}

/// The page of an album's first track.
fn first_track_page(url: &str, html: &str) -> Option<String> {
    let at = html.find("href=\"/track/")? + "href=\"".len();
    let path = &html[at..at + html[at..].find('"')?];
    Some(nostr_sdk::prelude::Url::parse(url).ok()?.join(path).ok()?.to_string())
}

/// The video id of a YouTube watch/short/youtu.be link.
pub fn youtube_id(url: &str) -> Option<String> {
    let u = nostr_sdk::prelude::Url::parse(url).ok()?;
    let host = u.host_str()?.trim_start_matches("www.").trim_start_matches("m.");
    let id = match host {
        "youtu.be" => u.path_segments()?.next()?.to_string(),
        "youtube.com" | "music.youtube.com" => {
            let mut segs = u.path_segments()?;
            match segs.next()? {
                "watch" => u.query_pairs().find(|(k, _)| k == "v")?.1.to_string(),
                "shorts" | "live" | "embed" => segs.next()?.to_string(),
                _ => return None,
            }
        }
        _ => return None,
    };
    (id.len() == 11 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')).then_some(id)
}

fn http() -> reqwest::Client {
    crate::network::http_abroad()
        .timeout(Duration::from_secs(8))
        .user_agent("Mozilla/5.0 (compatible; Nevermore link preview)")
        .https_only(true)
        .build()
        .expect("https client")
}

/// Decode the few HTML entities that show up in meta tags.
fn unescape(s: &str) -> String {
    let s = s
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ");
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Attribute value from a single tag's text, e.g. `content="…"`.
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let at = from + i;
        from = at + name.len();
        // Whole attribute name only.
        if at > 0 && !lower.as_bytes()[at - 1].is_ascii_whitespace() {
            continue;
        }
        let rest = tag[from..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else { continue };
        let rest = rest.trim_start();
        let (q, body) = match rest.chars().next()? {
            '"' => ('"', &rest[1..]),
            '\'' => ('\'', &rest[1..]),
            _ => (' ', rest),
        };
        let end = body.find([q, '>']).unwrap_or(body.len());
        return Some(unescape(&body[..end]));
    }
    None
}

/// OpenGraph / Twitter / plain meta tags from a page's HTML.
pub(crate) fn parse_page(url: &str, html: &str) -> LinkPreview {
    let mut meta: HashMap<String, String> = HashMap::new();
    let lower = html.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find("<meta") {
        let start = from + i;
        let end = lower[start..].find('>').map(|e| start + e).unwrap_or(lower.len());
        let tag = &html[start..end];
        from = end;
        let key = attr(tag, "property").or_else(|| attr(tag, "name"));
        if let (Some(k), Some(v)) = (key, attr(tag, "content")) {
            meta.entry(k.to_ascii_lowercase()).or_insert(v);
        }
        if lower[..start].contains("</head") {
            break;
        }
    }
    let title_tag = lower.find("<title").and_then(|i| {
        let open = i + lower[i..].find('>')? + 1;
        let close = open + lower[open..].find("</title")?;
        Some(unescape(&html[open..close]))
    });
    let get = |keys: &[&str]| keys.iter().find_map(|k| meta.get(*k).filter(|v| !v.is_empty()).cloned());
    let host = nostr_sdk::prelude::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(|h| h.trim_start_matches("www.").to_string()));
    let image = get(&["og:image", "og:image:url", "twitter:image", "twitter:image:src"])
        .and_then(|i| nostr_sdk::prelude::Url::parse(url).ok()?.join(&i).ok())
        .filter(|u| u.scheme() == "https")
        .map(|u| u.to_string())
        .unwrap_or_default();
    // A song or an episode: the audio the page names, if it's somewhere on
    // the public web over https (the page chooses it; it's only fetched
    // when you press play).
    let tracks = if album_link(url) { album_tracks(html) } else { Vec::new() };
    let audio = music_site(url)
        .then(|| get(&["og:audio:secure_url", "og:audio", "og:audio:url"]))
        .flatten()
        .or_else(|| (on_site(url, &["onlyboosts.social"]) && song_link(url)).then(|| page_player(html)).flatten())
        .filter(|a| playable(a))
        .or_else(|| tracks.first().map(|t| t.audio.clone()))
        .unwrap_or_default();
    let title = get(&["og:title", "twitter:title"]).or(title_tag).unwrap_or_default();
    // "Song • Artist • Listen on Fountain": the last part is an advert.
    let title = if audio.is_empty() && !album_link(url) {
        title
    } else {
        [" • Listen on Fountain", " • Watch on Fountain", " | OnlyBoosts"]
            .iter()
            .find_map(|end| title.strip_suffix(end))
            .map(str::to_string)
            .unwrap_or(title)
    };
    let description = get(&["og:description", "twitter:description", "description"]).unwrap_or_default();
    // (Wavlake's is the same line on every track.)
    let description =
        if !audio.is_empty() && description.starts_with("Play, boost") { String::new() } else { description };
    LinkPreview {
        url: url.to_string(),
        // Where the link really goes is always shown: a page chooses its own
        // "site name", and could call itself anything.
        site: match (get(&["og:site_name"]), host) {
            (Some(name), Some(host)) if !name.eq_ignore_ascii_case(&host) => format!("{} · {host}", clip(&name, 40)),
            (_, Some(host)) => host,
            (Some(name), None) => clip(&name, 40),
            (None, None) => String::new(),
        },
        title: clip(&title, 200),
        description: clip(&description, 300),
        image,
        youtube: youtube_id(url).is_some(),
        audio,
        tracks,
    }
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n { s.to_string() } else { s.chars().take(n - 1).collect::<String>() + "…" }
}

impl Core {
    /// A preview for an https link, cached for the session.
    pub async fn link_preview(&self, url: &str) -> Option<LinkPreview> {
        // (Not a page on your own network, whoever posted the link.)
        if !url.starts_with("https://") || !crate::network::public_web(url) {
            return None;
        }
        if let Some(hit) = cache().lock().unwrap().get(url) {
            return hit.clone();
        }
        let found = fetch_preview(url).await;
        let mut cache = cache().lock().unwrap();
        // A session's worth: past that, start over rather than keep growing.
        if cache.len() >= 2_000 {
            cache.clear();
        }
        cache.insert(url.to_string(), found.clone());
        found
    }

    /// A direct stream for a YouTube link (via yt-dlp), for the in-app player.
    pub async fn youtube_stream(&self, url: &str) -> Result<String, CoreError> {
        let id = youtube_id(url).ok_or_else(|| CoreError::Publish("That isn't a YouTube video link".into()))?;
        let watch = format!("https://www.youtube.com/watch?v={id}");
        // Through the proxy when everything goes through it.
        let proxy: Vec<String> = match (self.network.mode, self.network.address()) {
            (crate::network::ProxyMode::All, Some(addr)) => vec!["--proxy".into(), format!("socks5h://{addr}")],
            _ => Vec::new(),
        };
        let out = tokio::time::timeout(
            Duration::from_secs(40),
            tokio::process::Command::new("yt-dlp")
                .args(proxy)
                // One progressive (audio + video) stream the player can open.
                .args(["--no-playlist", "--no-warnings", "-f", "18/best[vcodec!=none][acodec!=none]", "-g", "--"])
                .arg(&watch)
                .kill_on_drop(true)
                .output(),
        )
        .await
        .map_err(|_| CoreError::Publish("YouTube took too long to answer".into()))?
        .map_err(|_| CoreError::Publish("Playing YouTube in the app needs yt-dlp installed".into()))?;
        let stream = String::from_utf8_lossy(&out.stdout).lines().next().unwrap_or("").trim().to_string();
        if !out.status.success() || !stream.starts_with("https://") {
            return Err(CoreError::Publish("YouTube wouldn't play this video here. Open it in the browser.".into()));
        }
        Ok(stream)
    }
}

async fn fetch_preview(url: &str) -> Option<LinkPreview> {
    let client = http();
    if youtube_id(url).is_some() {
        #[derive(Deserialize)]
        struct OEmbed {
            title: String,
            #[serde(default)]
            author_name: String,
            #[serde(default)]
            thumbnail_url: String,
        }
        let api = nostr_sdk::prelude::Url::parse_with_params(
            "https://www.youtube.com/oembed",
            [("url", url), ("format", "json")],
        )
        .ok()?;
        let answer = client.get(api).send().await.ok()?.error_for_status().ok()?;
        let o: OEmbed = crate::network::json_capped(answer, 256 * 1024).await.ok()?;
        return Some(LinkPreview {
            url: url.to_string(),
            site: "YouTube".into(),
            title: clip(&o.title, 200),
            description: o.author_name,
            image: if o.thumbnail_url.starts_with("https://") { o.thumbnail_url } else { String::new() },
            youtube: true,
            audio: String::new(),
            tracks: Vec::new(),
        });
    }
    let html = fetch_page(&client, url).await?;
    let mut page = parse_page(url, &html);
    // An album whose tracks couldn't be read (the page changed): its first
    // track's own page still names that one's audio.
    if album_link(url)
        && page.audio.is_empty()
        && let Some(track) = first_track_page(url, &html)
        && let Some(html) = fetch_page(&client, &track).await
    {
        page.audio = parse_page(&track, &html).audio;
    }
    (!page.title.is_empty()).then_some(page)
}

/// A page's HTML, up to [`MAX_PAGE`].
async fn fetch_page(client: &reqwest::Client, url: &str) -> Option<String> {
    let mut res = client.get(url).header("Accept", "text/html").send().await.ok()?.error_for_status().ok()?;
    let html_type = res
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|t| t.contains("html"));
    if !html_type {
        return None;
    }
    let mut body = Vec::new();
    while let Ok(Some(chunk)) = res.chunk().await {
        body.extend_from_slice(&chunk);
        if body.len() >= MAX_PAGE {
            break;
        }
    }
    Some(String::from_utf8_lossy(&body).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn songs_and_episodes_name_their_audio() {
        let wavlake = r#"<head><meta property="og:title" content="ANAGOGE • EasyWiz"/>
            <meta property="og:description" content="Play, boost, and more on Wavlake ⚡️🎵"/>
            <meta property="og:image" content="https://cdn.example/cover.jpg"/>
            <meta property="og:audio" content="https://op3.dev/e/https://cdn.example/track/1.mp3"/></head>"#;
        let p = parse_page("https://wavlake.com/track/37e35624-0569-47e8-9ec7-264b626cbfed", wavlake);
        assert_eq!(p.audio, "https://op3.dev/e/https://cdn.example/track/1.mp3");
        assert_eq!(p.title, "ANAGOGE • EasyWiz");
        assert_eq!(p.description, "");

        let fountain = r#"<head><meta property="og:title" content="Haleen • Inner Stillness • Listen on Fountain"/>
            <meta property="og:audio" content="https://feeds.fountain.fm/x/AUDIO.wav"/></head>"#;
        let p = parse_page("https://fountain.fm/track/A2Jrqnmvt4grn9v0B00J", fountain);
        assert_eq!(p.audio, "https://feeds.fountain.fm/x/AUDIO.wav");
        assert_eq!(p.title, "Haleen • Inner Stillness");

        // Any other site's page doesn't get a player, whatever it says.
        let p = parse_page("https://evil.example/track/1", wavlake);
        assert_eq!(p.audio, "");
        // Nor does audio that isn't https, or is on a private network.
        let plain = r#"<head><meta property="og:title" content="A • B"/><meta property="og:audio" content="http://cdn.example/1.mp3"/></head>"#;
        assert_eq!(parse_page("https://wavlake.com/track/1", plain).audio, "");
        let inside = r#"<head><meta property="og:title" content="A • B"/><meta property="og:audio" content="https://192.168.1.1/1.mp3"/></head>"#;
        assert_eq!(parse_page("https://wavlake.com/track/1", inside).audio, "");
        assert!(music_site("https://play.fountain.fm/episode/x") && !music_site("https://notwavlake.com/track/1"));
        assert!(song_link("https://www.fountain.fm/track/abc") && song_link("https://wavlake.com/track/1?x=1"));
        assert!(!song_link("https://fountain.fm/show/abc") && !song_link("https://wavlake.com/album/1"));
    }

    #[test]
    fn onlyboosts_plays_the_pages_own_player() {
        // As its pages are: no og:audio, a player, then other episodes.
        let page = r#"<head><meta property="og:title" content="The Path — Zazawowow | OnlyBoosts"/></head>
            <audio class="pcast-player" controls preload="none" src="https://op3.dev/e,pg=1/cdn.example/a.mp3?x=1&amp;y=2"></audio>
            <a href="https://cdn.example/other.mp3">Another</a><audio src="https://cdn.example/other.mp3"></audio>"#;
        let url = "https://onlyboosts.social/episode/6d034fed-e5ba-5824-9383-d92ae79ba650";
        let p = parse_page(url, page);
        assert_eq!(p.audio, "https://op3.dev/e,pg=1/cdn.example/a.mp3?x=1&y=2");
        assert_eq!(p.title, "The Path — Zazawowow");
        assert!(song_link(url) && !song_link("https://onlyboosts.social/show/1"));
        // Only there, only on an episode's page, and only public audio.
        assert_eq!(parse_page("https://evil.example/episode/1", page).audio, "");
        assert_eq!(parse_page("https://notonlyboosts.social/episode/1", page).audio, "");
        assert_eq!(parse_page("https://onlyboosts.social/show/1", page).audio, "");
        assert_eq!(parse_page(url, r#"<audio src="https://192.168.1.1/a.mp3"></audio>"#).audio, "");
        assert_eq!(parse_page(url, "<audio src=\"https://cut.example/a").audio, "");
    }

    #[test]
    fn a_fountain_album_plays_its_tracks() {
        // As its pages are: no og:audio, the tracks in a script.
        let album = r#"<head><meta property="og:title" content="Longy • An Album • Listen on Fountain"/></head>
            <a class="x" href="/track/AAA1">One</a><script>x={title:"An Album",tracks:$R[3]=[
            $R[4]={_id:"AAA1",_type:"TRACK",info:$R[5]={title:"One \"live\" \u0026 loud",description:"audio:\"https://evil.example/x.mp3\"",audio:"https://cdn.example/1.mp3",duration:2}},
            $R[6]={_id:"AAA2",_type:"TRACK",info:$R[7]={title:"Inside",audio:"https://192.168.1.1/2.mp3"}},
            $R[8]={_id:"AAA3",_type:"TRACK",info:$R[9]={title:"Three",audio:"https://cdn.example/3.mp3"}}]}</script>"#;
        let url = "https://fountain.fm/album/AoemBmmpJgJSLc3JSuyN";
        let p = parse_page(url, album);
        let got: Vec<_> = p.tracks.iter().map(|t| (t.title.as_str(), t.audio.as_str())).collect();
        assert_eq!(got, [("One \"live\" & loud", "https://cdn.example/1.mp3"), ("Three", "https://cdn.example/3.mp3")]);
        assert_eq!((p.audio.as_str(), p.title.as_str()), ("https://cdn.example/1.mp3", "Longy • An Album"));
        assert!(song_link(url));
        // If that script ever changes: the first track's page.
        assert_eq!(first_track_page(url, album).as_deref(), Some("https://fountain.fm/track/AAA1"));
        // The same page anywhere else has no player.
        assert!(parse_page("https://evil.example/album/1", album).tracks.is_empty());
        assert!(album_tracks("tracks:$R[1]=[_type:\"TRACK\" audio:\"https://cut.example/o").is_empty());
    }

    #[test]
    fn youtube_links() {
        assert_eq!(youtube_id("https://www.youtube.com/watch?v=dQw4w9WgXcQ&t=3").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(youtube_id("https://youtu.be/dQw4w9WgXcQ?si=x").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(youtube_id("https://youtube.com/shorts/dQw4w9WgXcQ").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(youtube_id("https://m.youtube.com/watch?v=dQw4w9WgXcQ").as_deref(), Some("dQw4w9WgXcQ"));
        assert_eq!(youtube_id("https://www.youtube.com/@channel"), None);
        assert_eq!(youtube_id("https://evil.com/watch?v=dQw4w9WgXcQ"), None);
        assert_eq!(youtube_id("https://youtu.be/--rm -rf"), None);
    }

    #[test]
    fn reads_open_graph() {
        let html = r#"<html><head><title>Fallback</title>
            <meta property="og:title" content="Nostr &amp; you">
            <meta name='description' content='A protocol.'>
            <meta property="og:image" content="/img/card.png" />
            <meta property="og:site_name" content="Example"></head><body>x</body></html>"#;
        let p = parse_page("https://example.com/post", html);
        assert_eq!(p.title, "Nostr & you");
        assert_eq!(p.description, "A protocol.");
        assert_eq!(p.image, "https://example.com/img/card.png");
        // The page's own name for itself, and always where it really is.
        assert_eq!(p.site, "Example · example.com");
        let liar = parse_page("https://evil.example/", r#"<meta property="og:site_name" content="mybank.com">"#);
        assert_eq!(liar.site, "mybank.com · evil.example");
        let bare = parse_page("https://www.plain.org/", "<title>Just a title</title>");
        assert_eq!((bare.title.as_str(), bare.site.as_str()), ("Just a title", "plain.org"));
        // Plain-http images are dropped.
        let http_img = parse_page("https://a.com/", r#"<meta property="og:image" content="http://a.com/x.png">"#);
        assert_eq!(http_img.image, "");
    }
}
