//! Blossom media: your server list (kind 10063), uploads (BUD-02), mirroring
//! (BUD-04) to all your servers, and fallback URLs by hash when a server is
//! down.
//!
//! One authorization event (kind 24242, signed by your remote signer) covers
//! the upload and every mirror of the same file, so the signer asks once.
//! Images have their metadata (EXIF, including GPS location) removed before
//! upload.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use base64::Engine;
use nm_store::nostr_database::NostrDatabase;
use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::pow::MiningJob;
use crate::{Core, CoreError, PowChoice, Published};

/// Used when you haven't listed any servers yet (kind 10063).
pub const DEFAULT_BLOSSOM_SERVERS: &[&str] = &["https://blossom.primal.net", "https://cdn.satellite.earth"];

/// What a Blossom server returns for a stored blob.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlobDescriptor {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    #[serde(rename = "type", default)]
    pub mime: Option<String>,
}

/// An uploaded file, ready to attach to a note.
#[derive(Debug, Clone, Serialize)]
pub struct Uploaded {
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub mime: String,
    /// Servers that also hold a copy (mirrors).
    pub mirrors: Vec<String>,
}

impl Uploaded {
    /// NIP-92 `imeta` tag for a note that includes this file.
    pub fn imeta(&self) -> Tag {
        let mut fields = vec!["imeta".to_string(), format!("url {}", self.url), format!("m {}", self.mime)];
        // A picked GIF isn't ours: no hash or size to vouch for.
        if !self.sha256.is_empty() {
            fields.push(format!("x {}", self.sha256));
        }
        if self.size > 0 {
            fields.push(format!("size {}", self.size));
        }
        for m in &self.mirrors {
            fields.push(format!("fallback {m}"));
        }
        Tag::parse(fields).expect("valid imeta tag")
    }
}

/// What a file is, by how it starts (JPEG, PNG or WebP): a name or a
/// declared type can be wrong, and a mislabelled photo kept its metadata.
fn sniff(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0xFF, 0xD8, 0xFF, ..] => Some("image/jpeg"),
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// Remove metadata (EXIF incl. GPS, XMP, comments) from JPEG, PNG and WebP.
/// Other files pass through unchanged (the phone turns its other photo
/// formats into JPEG before they get here; video is not touched).
pub fn strip_metadata(bytes: Vec<u8>, mime: &str) -> Vec<u8> {
    use img_parts::{ImageEXIF, ImageICC};
    let input = bytes::Bytes::from(bytes.clone());
    let out = match sniff(&bytes).unwrap_or(mime) {
        "image/jpeg" => img_parts::jpeg::Jpeg::from_bytes(input).ok().map(|mut j| {
            j.set_exif(None);
            j.segments_mut().retain(|s| !matches!(s.marker(), 0xE1 | 0xFE)); // APP1 (EXIF/XMP), comments
            let icc = j.icc_profile();
            j.set_icc_profile(icc);
            j.encoder().bytes()
        }),
        "image/png" => img_parts::png::Png::from_bytes(input).ok().map(|mut p| {
            p.set_exif(None);
            p.chunks_mut().retain(|c| !matches!(&c.kind(), b"tEXt" | b"iTXt" | b"zTXt"));
            p.encoder().bytes()
        }),
        "image/webp" => img_parts::webp::WebP::from_bytes(input).ok().map(|mut w| {
            w.set_exif(None);
            w.encoder().bytes()
        }),
        _ => None,
    };
    out.map(|b| b.to_vec()).unwrap_or(bytes)
}

/// Guess a MIME type from a file name.
pub fn mime_for(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit('.').next().unwrap_or("");
    match ext {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "heic" => "image/heic",
        "heif" => "image/heif",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "ogg" | "opus" => "audio/ogg",
        _ => "application/octet-stream",
    }
    .to_string()
}

/// A 64-hex sha256 in a URL path, if the URL looks like a Blossom blob URL.
pub fn sha_in_url(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?;
    let last = path.rsplit('/').next()?;
    let stem = last.split('.').next()?;
    (stem.len() == 64 && stem.chars().all(|c| c.is_ascii_hexdigit())).then(|| stem.to_ascii_lowercase())
}

fn server_tags(e: &Event) -> Vec<String> {
    e.tags.iter().filter(|t| t.kind() == "server").filter_map(|t| t.content().map(str::to_string)).collect()
}

impl Core {
    /// Your Blossom servers (kind 10063), or the defaults if you have none.
    pub async fn blossom_servers(&self) -> (Vec<String>, bool) {
        if let Some(me) = self.account().await
            && let Ok(found) = self.store.query(Filter::new().author(me).kind(Kind::BlossomServerList).limit(1)).await
            && let Some(list) = found.into_iter().next()
        {
            let servers = server_tags(&list);
            if !servers.is_empty() {
                return (servers, true);
            }
        }
        (DEFAULT_BLOSSOM_SERVERS.iter().map(|s| s.to_string()).collect(), false)
    }

    /// Add or remove one server in your kind 10063 list, keeping the rest.
    pub async fn edit_blossom_servers(self: &Arc<Self>, server: &str, add: bool) -> Result<Published, CoreError> {
        let url = Url::parse(server.trim())
            .map_err(|_| CoreError::Publish("that isn't a server address (https://…)".into()))?;
        if url.scheme() != "https" {
            return Err(CoreError::Publish("Blossom servers must use https://".into()));
        }
        if !self.lists_ready().await {
            return Err(CoreError::Publish("your lists haven't loaded yet; try again in a moment.".into()));
        }
        let me = self.account().await.ok_or(CoreError::SignedOut)?;
        let current = self
            .store
            .query(Filter::new().author(me).kind(Kind::BlossomServerList).limit(1))
            .await
            .ok()
            .and_then(|s| s.into_iter().next());
        let wanted = url.as_str().trim_end_matches('/').to_string();
        let same =
            |t: &Tag| t.kind() == "server" && t.content().map(|u| u.trim_end_matches('/')) == Some(wanted.as_str());
        let mut tags: Vec<Tag> =
            current.map(|e| e.tags.iter().filter(|t| !same(t)).cloned().collect()).unwrap_or_default();
        if add {
            tags.push(Tag::parse(["server", &wanted]).expect("valid server tag"));
        }
        self.publish(EventBuilder::new(Kind::BlossomServerList, "").tags(tags), PowChoice::Off, MiningJob::new()).await
    }

    /// Upload a file to your first Blossom server and mirror it to the rest.
    /// Images lose their metadata (incl. location) first.
    pub async fn upload(self: &Arc<Self>, bytes: Vec<u8>, name: &str) -> Result<Uploaded, CoreError> {
        self.upload_tracked(bytes, name, &UploadProgress::new()).await
    }

    /// [`Core::upload`], reporting its stage and bytes sent to `progress`.
    pub async fn upload_tracked(
        self: &Arc<Self>,
        bytes: Vec<u8>,
        name: &str,
        progress: &Arc<UploadProgress>,
    ) -> Result<Uploaded, CoreError> {
        progress.set_stage(UploadStage::Preparing);
        let signer = self.signer.read().await.clone().ok_or(CoreError::SignedOut)?;
        let me = signer.account();
        let mime = mime_for(name);
        let bytes = strip_metadata(bytes, &mime);
        let sha = hex::encode(Sha256::digest(&bytes));
        let size = bytes.len() as u64;

        // One authorization for the upload and all mirrors of this blob.
        let expiration = Timestamp::now() + Duration::from_secs(600);
        let auth = EventBuilder::new(Kind::BlossomAuth, format!("Upload {name}"))
            .tags([
                Tag::parse(["t", "upload"]).expect("tag"),
                Tag::parse(["x", &sha]).expect("tag"),
                Tag::expiration(expiration),
            ])
            .finalize_unsigned(me);
        progress.set_stage(UploadStage::Signing);
        let auth = self.sign_only(auth, &format!("upload {name}")).await?;
        let header = format!("Nostr {}", base64::engine::general_purpose::STANDARD.encode(auth.as_json()));

        let (servers, _) = self.blossom_servers().await;
        let http = crate::network::http()
            .timeout(Duration::from_secs(120))
            // A server that doesn't answer is given up on soon: the next one is waiting.
            .connect_timeout(Duration::from_secs(8))
            .build()
            .map_err(|e| CoreError::Publish(e.to_string()))?;
        let mut uploaded: Option<BlobDescriptor> = None;
        let mut errors = Vec::new();
        progress.total.store(size, Ordering::Relaxed);
        progress.set_stage(UploadStage::Uploading);
        for server in &servers {
            let send = || {
                progress.sent.store(0, Ordering::Relaxed);
                http.put(format!("{}/upload", server.trim_end_matches('/')))
                    .header("Authorization", &header)
                    .header("Content-Type", &mime)
                    .header("X-SHA-256", &sha)
                    .header("Content-Length", size)
                    .body(counted_body(&bytes, progress))
                    .send()
            };
            let mut resp = send().await;
            // The connection never got there or dropped (a phone changing
            // networks, a server hanging up): once more, after a moment.
            // (Not one that timed out: waiting that long twice helps nobody.)
            if resp.as_ref().is_err_and(|e| !e.is_timeout() && (e.is_connect() || e.is_request() || e.is_body())) {
                tokio::time::sleep(Duration::from_secs(1)).await;
                resp = send().await;
            }
            match resp {
                Ok(r) if r.status().is_success() => match descriptor(r).await {
                    Ok(d) if d.sha256.eq_ignore_ascii_case(&sha) && served_safely(&d.url, server) => {
                        uploaded = Some(d);
                        break;
                    }
                    Ok(_) => errors.push(format!("{server}: returned a different file or an unsafe link")),
                    Err(e) => errors.push(format!("{server}: {e}")),
                },
                Ok(r) => errors.push(format!("{server}: {}", r.status())),
                Err(e) => errors.push(format!("{server}: {}", why(&e))),
            }
        }
        let Some(first) = uploaded else {
            return Err(CoreError::Publish(format!("upload failed on every server ({})", errors.join("; "))));
        };

        // Mirror to the other servers (BUD-04).
        progress.set_stage(UploadStage::Mirroring);
        // All at once, and none waited on for long: the post is held up
        // until they answer, and a copy that's slow to make is one the
        // note can do without.
        let asked = servers.iter().filter(|s| !first.url.starts_with(s.trim_end_matches('/'))).map(|server| {
            let (http, header, sha, url) = (&http, &header, &sha, &first.url);
            async move {
                let r = http
                    .put(format!("{}/mirror", server.trim_end_matches('/')))
                    .timeout(Duration::from_secs(12))
                    .header("Authorization", header)
                    .json(&serde_json::json!({ "url": url }))
                    .send()
                    .await
                    .ok()
                    .filter(|r| r.status().is_success())?;
                let d = descriptor(r).await.ok()?;
                (d.sha256.eq_ignore_ascii_case(sha) && served_safely(&d.url, server)).then_some(d.url)
            }
        });
        let mirrors: Vec<String> = futures_util::future::join_all(asked).await.into_iter().flatten().collect();
        Ok(Uploaded { url: first.url, sha256: sha, size, mime: first.mime.unwrap_or(mime), mirrors })
    }

    /// Other URLs for the same blob on the author's Blossom servers, for when
    /// a media URL stops working.
    pub async fn blossom_fallbacks(&self, url: &str, author: &PublicKey) -> Vec<String> {
        let Some(sha) = sha_in_url(url) else { return Vec::new() };
        let ext = url
            .split(['?', '#'])
            .next()
            .and_then(|p| p.rsplit('/').next())
            .and_then(|f| f.split_once('.'))
            .map(|(_, e)| e.to_string());
        let list = self
            .store
            .query(Filter::new().author(*author).kind(Kind::BlossomServerList).limit(1))
            .await
            .ok()
            .and_then(|s| s.into_iter().next());
        list.map(|l| server_tags(&l))
            .unwrap_or_default()
            .into_iter()
            .map(|s| match &ext {
                Some(ext) => format!("{}/{sha}.{ext}", s.trim_end_matches('/')),
                None => format!("{}/{sha}", s.trim_end_matches('/')),
            })
            // The author's list is theirs to write: only public servers.
            .filter(|u| u != url && crate::network::public_web(u))
            .collect()
    }

    /// Sign an event without publishing it (e.g. upload authorizations),
    /// recorded in the audit log like every other signature.
    pub async fn sign_only(&self, unsigned: UnsignedEvent, summary: &str) -> Result<Event, CoreError> {
        let signer = self.signer.read().await.clone().ok_or(CoreError::SignedOut)?;
        let kind = unsigned.kind.as_u16();
        let signed = signer.sign(unsigned).await;
        let audit = nm_store::AuditEntry {
            at: Timestamp::now().as_secs(),
            account: signer.account().to_bytes(),
            kind,
            event_id: signed.as_ref().ok().map(|e| e.id.to_bytes()),
            outcome: if signed.is_ok() { "signed" } else { "failed" }.into(),
            summary: summary.chars().take(80).collect(),
        };
        let _ = self.store.record_signature(audit).await;
        Ok(signed?)
    }
}

/// A blob URL a server hands back must be https, or plain http only from a
/// server you set up as plain http (a local one).
fn served_safely(url: &str, server: &str) -> bool {
    url.starts_with("https://") || (url.starts_with("http://") && server.starts_with("http://"))
}

/// A server's blob descriptor: small JSON, read with a size cap.
async fn descriptor(r: reqwest::Response) -> Result<BlobDescriptor, String> {
    let body = crate::dms::read_at_most(r, 64 * 1024).await.ok_or("the server's answer was too large or cut off")?;
    serde_json::from_slice(&body).map_err(|e| e.to_string())
}

/// Publish-ready content for a note with attachments: the text plus each URL
/// on its own line, and `imeta` tags.
pub fn note_with_media(text: &str, media: &[Uploaded]) -> (String, Vec<Tag>) {
    let mut content = text.trim_end().to_string();
    for m in media {
        if !content.contains(&m.url) {
            content.push('\n');
            content.push_str(&m.url);
        }
    }
    (content, media.iter().map(Uploaded::imeta).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_sha_in_blossom_urls() {
        let sha = "a".repeat(64);
        assert_eq!(sha_in_url(&format!("https://cdn.example/{sha}.jpg")).as_deref(), Some(sha.as_str()));
        assert_eq!(sha_in_url(&format!("https://cdn.example/{sha}")).as_deref(), Some(sha.as_str()));
        assert!(sha_in_url("https://cdn.example/photo.jpg").is_none());
    }

    #[test]
    fn strips_jpeg_exif() {
        // A minimal JPEG: SOI, APP1 "Exif" with a fake GPS marker, EOI.
        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x10];
        jpeg.extend_from_slice(b"Exif\0\0GPSDATA!");
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        let out = strip_metadata(jpeg.clone(), "image/jpeg");
        assert!(!out.windows(7).any(|w| w == b"GPSDATA"), "location metadata removed");
        // Non-images pass through.
        assert_eq!(strip_metadata(b"hello".to_vec(), "text/plain"), b"hello");
    }

    #[test]
    fn imeta_and_content() {
        let up = Uploaded {
            url: "https://a.example/x.png".into(),
            sha256: "b".repeat(64),
            size: 10,
            mime: "image/png".into(),
            mirrors: vec!["https://b.example/x.png".into()],
        };
        let (content, tags) = note_with_media("look", &[up]);
        assert_eq!(content, "look\nhttps://a.example/x.png");
        let t = tags[0].as_slice();
        assert_eq!(t[0], "imeta");
        assert!(t.iter().any(|f| f == "fallback https://b.example/x.png"));
        assert_eq!(mime_for("Photo.JPG"), "image/jpeg");
    }
}

/// Where an upload is, for a progress display.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum UploadStage {
    Preparing = 0,
    Signing = 1,
    Uploading = 2,
    Mirroring = 3,
}

/// Shared with the UI while an upload runs.
#[derive(Debug, Default)]
pub struct UploadProgress {
    stage: std::sync::atomic::AtomicU8,
    pub sent: std::sync::atomic::AtomicU64,
    pub total: std::sync::atomic::AtomicU64,
}

impl UploadProgress {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }
    fn set_stage(&self, stage: UploadStage) {
        self.stage.store(stage as u8, Ordering::Relaxed);
    }
    pub fn stage(&self) -> UploadStage {
        match self.stage.load(Ordering::Relaxed) {
            1 => UploadStage::Signing,
            2 => UploadStage::Uploading,
            3 => UploadStage::Mirroring,
            _ => UploadStage::Preparing,
        }
    }
    /// Share of the bytes sent, while uploading.
    pub fn fraction(&self) -> Option<f64> {
        let total = self.total.load(Ordering::Relaxed);
        (self.stage() == UploadStage::Uploading && total > 0)
            .then(|| (self.sent.load(Ordering::Relaxed) as f64 / total as f64).min(1.0))
    }
}

/// The request body in 64 KiB pieces, counting what's been handed to the
/// connection.
/// Why a request failed, down to its cause: "error sending request" alone
/// says nothing (no network, a certificate, a server that hung up?).
fn why(e: &reqwest::Error) -> String {
    let mut said = if e.is_timeout() {
        "timed out".to_string()
    } else if e.is_connect() {
        "couldn't connect".to_string()
    } else {
        "the connection failed".to_string()
    };
    let mut cause = std::error::Error::source(e);
    let mut last = String::new();
    while let Some(c) = cause {
        last = c.to_string();
        cause = c.source();
    }
    if !last.is_empty() {
        said.push_str(&format!(" ({last})"));
    }
    said
}

fn counted_body(bytes: &[u8], progress: &Arc<UploadProgress>) -> reqwest::Body {
    let chunks: Vec<bytes::Bytes> = bytes.chunks(64 * 1024).map(bytes::Bytes::copy_from_slice).collect();
    let progress = progress.clone();
    let stream = futures_util::stream::iter(chunks.into_iter().map(move |c| {
        progress.sent.fetch_add(c.len() as u64, Ordering::Relaxed);
        Ok::<_, std::io::Error>(c)
    }));
    reqwest::Body::wrap_stream(stream)
}

#[cfg(test)]
mod progress_tests {
    use super::*;

    #[test]
    fn fraction_only_while_uploading() {
        let p = UploadProgress::new();
        p.total.store(200, Ordering::Relaxed);
        p.sent.store(50, Ordering::Relaxed);
        assert_eq!(p.fraction(), None);
        p.set_stage(UploadStage::Uploading);
        assert_eq!(p.fraction(), Some(0.25));
        p.sent.store(500, Ordering::Relaxed);
        assert_eq!(p.fraction(), Some(1.0));
    }
}
