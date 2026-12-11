//! nspam: Barry Deen's LightGBM spam model (MIT), ported from Wisp's Kotlin
//! implementation (MIT). Scores an *author* from their last 1–10 notes.
//! See `nspam/README.md` for provenance.

mod features;
mod model;
mod murmur;

use std::io::Read;
use std::sync::OnceLock;

pub use features::NoteInput;

/// Raw model probability at or above which an author counts as likely spam.
///
/// Not the calibrated score: the shipped calibration curve saturates (any
/// raw score above ~0.09 calibrates to 1.0), so a calibrated cutoff flags
/// ordinary chatty accounts. The parity fixtures show a normal author at
/// ~0.59 raw and an airdrop spammer at ~0.98. Adjustable in Settings › Safety.
pub const SPAM_THRESHOLD: f32 = 0.9;

pub struct Classifier {
    model: model::Model,
    calib_x: Vec<f32>,
    calib_y: Vec<f32>,
}

static CLASSIFIER: OnceLock<Option<Classifier>> = OnceLock::new();

impl Classifier {
    /// The bundled model, loaded once (about a second; call off the UI thread).
    pub fn bundled() -> Option<&'static Classifier> {
        CLASSIFIER
            .get_or_init(|| {
                let gz = include_bytes!("../../nspam/model.txt.gz");
                let mut text = String::new();
                flate2::read::GzDecoder::new(&gz[..]).read_to_string(&mut text).ok()?;
                let model = model::Model::parse(&text)?;
                let calib: serde_json::Value =
                    serde_json::from_str(include_str!("../../nspam/calibration.json")).ok()?;
                let arr = |k: &str| -> Option<Vec<f32>> {
                    calib.get(k)?.as_array()?.iter().map(|v| v.as_f64().map(|f| f as f32)).collect()
                };
                Some(Classifier { model, calib_x: arr("calib_x")?, calib_y: arr("calib_y")? })
            })
            .as_ref()
    }

    /// Raw model probability (before calibration).
    pub fn raw_score(&self, notes: &[NoteInput]) -> Option<f32> {
        if notes.is_empty() {
            return None;
        }
        let mut capped: Vec<NoteInput> = notes.to_vec();
        if capped.len() > 10 {
            capped.sort_by_key(|n| std::cmp::Reverse(n.created_at));
            capped.truncate(10);
        }
        let margin = self.model.raw_margin(&features::extract(&capped));
        Some((1.0 / (1.0 + (-margin).exp())) as f32)
    }

    /// Calibrated spam score 0–1 (Wisp's `score`).
    pub fn score(&self, notes: &[NoteInput]) -> Option<f32> {
        self.raw_score(notes).map(|raw| calibrate(raw, &self.calib_x, &self.calib_y))
    }
}

fn calibrate(raw: f32, cx: &[f32], cy: &[f32]) -> f32 {
    if cx.is_empty() {
        return raw;
    }
    if raw <= cx[0] {
        return cy[0];
    }
    if raw >= cx[cx.len() - 1] {
        return cy[cy.len() - 1];
    }
    for i in 0..cx.len() - 1 {
        if raw >= cx[i] && raw < cx[i + 1] {
            let t = (raw - cx[i]) / (cx[i + 1] - cx[i]);
            return cy[i] + t * (cy[i + 1] - cy[i]);
        }
    }
    cy[cy.len() - 1]
}

#[doc(hidden)]
pub fn features_for_test(notes: &[NoteInput]) -> Vec<f32> {
    features::extract(notes)
}
