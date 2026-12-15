//! GIF search for the composer, from gifverse.net (free, no key; the same
//! service Ditto uses). Searching sends the search words to gifverse.net;
//! showing results loads the GIFs from it.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::CoreError;

const API: &str = "https://gifverse.net/api/v1";
const MEDIA: &str = "https://gifverse.net/media";
const LIMIT: usize = 30;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Gif {
    pub url: String,
    pub title: String,
    pub width: u32,
    pub height: u32,
    pub blurhash: String,
}

#[derive(Deserialize)]
struct Page {
    results: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    i: String,
    #[serde(default)]
    ti: String,
    #[serde(default)]
    w: u32,
    #[serde(default)]
    h: u32,
    #[serde(default)]
    th: String,
    #[serde(default)]
    nsfw: bool,
}

fn to_gifs(page: Page) -> Vec<Gif> {
    page.results
        .into_iter()
        .filter(|r| !r.nsfw)
        // The id goes into a URL path: keep it to safe characters.
        .filter(|r| {
            !r.i.is_empty() && r.i.len() <= 40 && r.i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        })
        .map(|r| Gif {
            url: format!("{MEDIA}/{}/original.gif", r.i),
            title: r.ti.chars().take(120).collect(),
            width: if r.w > 0 { r.w } else { 220 },
            height: if r.h > 0 { r.h } else { 160 },
            blurhash: r.th,
        })
        .collect()
}

/// Trending GIFs (empty query) or search results.
pub async fn search(query: &str) -> Result<Vec<Gif>, CoreError> {
    let q = query.trim();
    let mut url = if q.is_empty() {
        nostr_sdk::prelude::Url::parse(&format!("{API}/trending")).expect("valid url")
    } else {
        nostr_sdk::prelude::Url::parse_with_params(&format!("{API}/search"), [("q", q)]).expect("valid url")
    };
    url.query_pairs_mut().append_pair("limit", &LIMIT.to_string()).append_pair("offset", "0");
    let client = crate::network::http()
        .timeout(Duration::from_secs(10))
        .https_only(true)
        .build()
        .map_err(|e| CoreError::Publish(e.to_string()))?;
    let answer = client
        .get(url)
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| CoreError::Publish("Couldn't reach the GIF service".into()))?;
    let page: Page = crate::network::json_capped(answer, 2 * 1024 * 1024)
        .await
        .map_err(|_| CoreError::Publish("The GIF service sent something unexpected".into()))?;
    Ok(to_gifs(page))
}

/// A picked GIF as an attachment (linked, not uploaded).
pub fn attachment(gif_url: &str) -> Option<crate::Uploaded> {
    gif_url.starts_with(&format!("{MEDIA}/")).then(|| crate::Uploaded {
        url: gif_url.to_string(),
        sha256: String::new(),
        size: 0,
        mime: "image/gif".into(),
        mirrors: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_results_and_drops_nsfw_and_odd_ids() {
        let page: Page = serde_json::from_str(
            r#"{"results":[
                {"i":"fCdnjYDz","ti":"Keanu","w":272,"h":164,"th":"abc","nsfw":false},
                {"i":"nope","nsfw":true},
                {"i":"../etc","nsfw":false}
            ]}"#,
        )
        .unwrap();
        let gifs = to_gifs(page);
        assert_eq!(gifs.len(), 1);
        assert_eq!(gifs[0].url, "https://gifverse.net/media/fCdnjYDz/original.gif");
        assert_eq!((gifs[0].width, gifs[0].height), (272, 164));
        let a = attachment(&gifs[0].url).unwrap();
        let tag = a.imeta();
        assert!(!tag.as_slice().iter().any(|f| f.starts_with("x ")), "no empty hash: {tag:?}");
        assert!(attachment("https://evil.example/x.gif").is_none());
    }

    #[test]
    fn a_gif_reply_links_the_gif() {
        let gif = attachment("https://gifverse.net/media/abc/original.gif").unwrap();
        let (content, tags) = crate::note_with_media("ha", &[gif]);
        assert_eq!(content, "ha\nhttps://gifverse.net/media/abc/original.gif");
        let fields = tags[0].as_slice();
        assert_eq!(fields[0], "imeta");
        assert!(fields.contains(&"m image/gif".to_string()));
    }
}
