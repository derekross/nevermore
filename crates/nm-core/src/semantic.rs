//! Semantic column filters: "notes like these". A small local embedding
//! model (Model2Vec potion-base-8M, MIT, ~30 MB) is downloaded the first
//! time a column needs it, checked against pinned hashes, and kept with the
//! app's data. Embedding a note takes microseconds on the CPU; nothing about
//! your notes or columns leaves this computer.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use model2vec_rs::model::StaticModel;
use nostr_sdk::prelude::*;
use sha2::{Digest, Sha256};

use crate::feedspec::AiFilter;
use crate::{Core, CoreError};

/// The model, pinned to one revision, and each file's SHA-256.
const MODEL_DIR: &str = "potion-base-8M-bf8b056";
const MODEL_URL: &str =
    "https://huggingface.co/minishlab/potion-base-8M/resolve/bf8b056651a2c21b8d2565580b8569da283cab23";
const FILES: [(&str, &str); 3] = [
    ("config.json", "2a6ac0e9aaa356a68a5688070db78fc3a464fefe85d2f06a1905ce3718687553"),
    ("tokenizer.json", "e67e803f624fb4d67dea1c730d06e1067e1b14d830e2c2202569e3ef0f70bb50"),
    ("model.safetensors", "f65d0f325faadc1e121c319e2faa41170d3fa07d8c89abd48ca5358d9a223de2"),
];
/// Default closeness (cosine) a note needs to pass, when the column doesn't say.
pub const DEFAULT_THRESHOLD: f32 = 0.30;

pub type Embedder = Arc<StaticModel>;

/// What a column keeps: its description and examples as vectors.
pub struct SemanticFilter {
    model: Embedder,
    targets: Vec<Vec<f32>>,
    threshold: f32,
    /// Scores already worked out (bounded).
    seen: Mutex<HashMap<EventId, f32>>,
}

impl std::fmt::Debug for SemanticFilter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SemanticFilter")
            .field("targets", &self.targets.len())
            .field("threshold", &self.threshold)
            .finish()
    }
}

/// The text of a note that's compared: its words, or an article's title and
/// summary first.
pub fn text_of(e: &Event) -> String {
    let tag = |n: &str| e.tags.iter().find(|t| t.kind() == n).and_then(|t| t.content()).unwrap_or("").to_string();
    let base = if e.kind == Kind::LongFormTextNote {
        format!("{}. {}. {}", tag("title"), tag("summary"), e.content)
    } else {
        e.content.clone()
    };
    // Links and mentions say little about the topic.
    let words: Vec<&str> =
        base.split_whitespace().filter(|w| !w.starts_with("http") && !w.starts_with("nostr:")).collect();
    words.join(" ").chars().take(1500).collect()
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let (mut dot, mut na, mut nb) = (0.0f32, 0.0f32, 0.0f32);
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 { 0.0 } else { dot / (na.sqrt() * nb.sqrt()) }
}

impl SemanticFilter {
    pub fn new(model: Embedder, ai: &AiFilter) -> Option<Self> {
        let mut texts: Vec<String> = Vec::new();
        if !ai.description.trim().is_empty() {
            texts.push(ai.description.trim().to_string());
        }
        texts.extend(ai.examples.iter().map(|e| e.trim().to_string()).filter(|e| !e.is_empty()).take(20));
        if texts.is_empty() {
            return None;
        }
        let targets = model.encode(&texts);
        let threshold = if ai.threshold > 0.0 && ai.threshold < 1.0 { ai.threshold } else { DEFAULT_THRESHOLD };
        Some(Self { model, targets, threshold, seen: Mutex::new(HashMap::new()) })
    }

    /// How close a note is to what the column wants (0–1).
    pub fn score(&self, e: &Event) -> f32 {
        if let Some(s) = self.seen.lock().ok().and_then(|m| m.get(&e.id).copied()) {
            return s;
        }
        let text = text_of(e);
        let s = if text.trim().is_empty() {
            0.0
        } else {
            let v = self.model.encode_single(&text);
            self.targets.iter().map(|t| cosine(&v, t)).fold(0.0, f32::max)
        };
        if let Ok(mut m) = self.seen.lock() {
            if m.len() > 50_000 {
                m.clear();
            }
            m.insert(e.id, s);
        }
        s
    }

    pub fn passes(&self, e: &Event) -> bool {
        // Reposts carry the note inside; judge what's reposted.
        if matches!(e.kind, Kind::Repost | Kind::GenericRepost)
            && let Ok(inner) = Event::from_json(&e.content)
        {
            return self.score(&inner) >= self.threshold;
        }
        self.score(e) >= self.threshold
    }
}

fn model_dir(data: &std::path::Path) -> PathBuf {
    data.join("models").join(MODEL_DIR)
}

fn sha(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Load the model if it's on disk and intact.
fn load(dir: &std::path::Path) -> Option<StaticModel> {
    let mut parts = Vec::new();
    for (name, want) in FILES {
        let bytes = std::fs::read(dir.join(name)).ok()?;
        if sha(&bytes) != want {
            tracing::warn!("the semantic model's {name} doesn't match its pinned hash; it will be downloaded again");
            return None;
        }
        parts.push(bytes);
    }
    StaticModel::from_bytes(&parts[1], &parts[2], &parts[0], None).ok()
}

impl Core {
    /// The embedding model, if it's here already (never downloads).
    pub async fn embedder(&self) -> Option<Embedder> {
        if let Some(m) = self.embedder.read().await.clone() {
            return Some(m);
        }
        let dir = model_dir(&self.data_dir);
        let model = tokio::task::spawn_blocking(move || load(&dir)).await.ok().flatten()?;
        let model = Arc::new(model);
        *self.embedder.write().await = Some(model.clone());
        Some(model)
    }

    /// Get the model ready: load it, or download it (once, checked against
    /// the pinned hashes) and load it.
    pub async fn ensure_embedder(self: &Arc<Self>) -> Result<Embedder, CoreError> {
        if let Some(m) = self.embedder().await {
            return Ok(m);
        }
        let _one_at_a_time = self.embedder_download.lock().await;
        if let Some(m) = self.embedder().await {
            return Ok(m);
        }
        let err = |m: String| CoreError::Publish(m);
        let dir = model_dir(&self.data_dir);
        let partial = dir.with_extension("download");
        let _ = std::fs::remove_dir_all(&partial);
        std::fs::create_dir_all(&partial).map_err(|e| err(e.to_string()))?;
        let http =
            reqwest::Client::builder().timeout(Duration::from_secs(300)).build().map_err(|e| err(e.to_string()))?;
        for (name, want) in FILES {
            let bytes = http
                .get(format!("{MODEL_URL}/{name}"))
                .send()
                .await
                .and_then(|r| r.error_for_status())
                .map_err(|e| err(format!("couldn't download the semantic model: {e}")))?
                .bytes()
                .await
                .map_err(|e| err(format!("couldn't download the semantic model: {e}")))?;
            if sha(&bytes) != want {
                let _ = std::fs::remove_dir_all(&partial);
                return Err(err(format!("the semantic model's {name} didn't match its pinned hash; not used")));
            }
            std::fs::write(partial.join(name), &bytes).map_err(|e| err(e.to_string()))?;
        }
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::rename(&partial, &dir).map_err(|e| err(e.to_string()))?;
        self.embedder().await.ok_or_else(|| err("the semantic model didn't load".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_leaves_out_links_and_keeps_article_titles() {
        let k = Keys::generate();
        let note = EventBuilder::new(Kind::TextNote, "Rust borrow checker tips https://x.example nostr:npub1abc")
            .finalize(&k)
            .unwrap();
        assert_eq!(text_of(&note), "Rust borrow checker tips");
        let art = EventBuilder::new(Kind::LongFormTextNote, "body")
            .tags([Tag::parse(["title", "Relays"]).unwrap(), Tag::parse(["summary", "How"]).unwrap()])
            .finalize(&k)
            .unwrap();
        assert_eq!(text_of(&art), "Relays. How. body");
        assert!((cosine(&[1.0, 0.0], &[1.0, 0.0]) - 1.0).abs() < 1e-6);
        assert_eq!(cosine(&[0.0, 0.0], &[1.0, 0.0]), 0.0);
    }

    /// With the real model (set NEVERMORE_MODEL_DIR to a folder with the
    /// three files): on-topic notes pass, off-topic ones don't.
    #[test]
    fn real_model_separates_topics() {
        let Some(dir) = std::env::var_os("NEVERMORE_MODEL_DIR") else { return };
        let model = Arc::new(load(std::path::Path::new(&dir)).expect("model loads and matches its hashes"));
        let ai = AiFilter {
            description: "Rust programming: the borrow checker, cargo, crates, async Rust".into(),
            examples: vec![],
            threshold: 0.0,
        };
        let f = SemanticFilter::new(model, &ai).unwrap();
        let k = Keys::generate();
        let n = |t: &str| EventBuilder::new(Kind::TextNote, t).finalize(&k).unwrap();
        for t in [
            "Finally understood lifetimes in Rust, the borrow checker was right all along",
            "cargo build is so much faster with the new linker",
            "Which async runtime do you use with Rust, tokio or smol?",
        ] {
            println!("{:.3} {t}", f.score(&n(t)));
            assert!(f.passes(&n(t)), "{t}");
        }
        for t in [
            "Beautiful sunset over the lake tonight",
            "My sourdough finally rose properly!",
            "GM everyone, coffee time ☕",
        ] {
            println!("{:.3} {t}", f.score(&n(t)));
            assert!(!f.passes(&n(t)), "{t}");
        }
    }
}
