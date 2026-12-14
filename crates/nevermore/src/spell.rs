//! `Spell`: spell check for one text editor (see `nm_core::spell`).

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// Misspelled words in `checkedText`: [{start, end, word}] (UTF-16).
        #[qproperty(QString, misses_json, cxx_name = "missesJson", READ, NOTIFY = changed)]
        /// The text the misses belong to (an editor hides them once it differs).
        #[qproperty(QString, checked_text, cxx_name = "checkedText", READ, NOTIFY = changed)]
        /// Suggestions for `suggestedFor`, as a JSON array.
        #[qproperty(QString, suggestions_json, cxx_name = "suggestionsJson", READ, NOTIFY = changed)]
        #[qproperty(QString, suggested_for, cxx_name = "suggestedFor", READ, NOTIFY = changed)]
        type Spell = super::SpellRust;

        #[qsignal]
        fn changed(self: Pin<&mut Spell>);
        /// Check this text (the newest call wins).
        #[qinvokable]
        fn check(self: Pin<&mut Spell>, text: &QString);
        #[qinvokable]
        fn suggest(self: Pin<&mut Spell>, word: &QString);
        /// Add a word to your dictionary, then check the last text again.
        #[qinvokable]
        fn learn(self: Pin<&mut Spell>, word: &QString);
    }

    impl cxx_qt::Threading for Spell {}
}

use std::pin::Pin;

use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;

use crate::app;

pub struct SpellRust {
    misses_json: QString,
    checked_text: QString,
    suggestions_json: QString,
    suggested_for: QString,
    /// Bumped on every check, so a slow answer for old text is dropped.
    generation: u64,
    last_text: String,
}

impl Default for SpellRust {
    fn default() -> Self {
        Self {
            misses_json: QString::from("[]"),
            checked_text: QString::default(),
            suggestions_json: QString::from("[]"),
            suggested_for: QString::default(),
            generation: 0,
            last_text: String::new(),
        }
    }
}

impl qobject::Spell {
    pub fn check(mut self: Pin<&mut Self>, text: &QString) {
        let Some(core) = app::core() else { return };
        let text = text.to_string();
        let generation = {
            let mut r = self.as_mut().rust_mut();
            r.generation += 1;
            r.last_text = text.clone();
            r.generation
        };
        let qt = self.qt_thread();
        app::spawn(async move {
            let misses = core.spell_check(text.clone()).await;
            let json = serde_json::to_string(&misses).unwrap_or_else(|_| "[]".into());
            let _ = qt.queue(move |mut this| {
                if this.generation != generation {
                    return;
                }
                {
                    let mut r = this.as_mut().rust_mut();
                    r.misses_json = QString::from(json.as_str());
                    r.checked_text = QString::from(text.as_str());
                }
                this.changed();
            });
        });
    }

    pub fn suggest(self: Pin<&mut Self>, word: &QString) {
        let Some(core) = app::core() else { return };
        let word = word.to_string();
        let qt = self.qt_thread();
        app::spawn(async move {
            let list = core.spell_suggest(word.clone()).await;
            let json = serde_json::to_string(&list).unwrap_or_else(|_| "[]".into());
            let _ = qt.queue(move |mut this| {
                {
                    let mut r = this.as_mut().rust_mut();
                    r.suggestions_json = QString::from(json.as_str());
                    r.suggested_for = QString::from(word.as_str());
                }
                this.changed();
            });
        });
    }

    pub fn learn(self: Pin<&mut Self>, word: &QString) {
        let Some(core) = app::core() else { return };
        let word = word.to_string();
        let qt = self.qt_thread();
        app::spawn(async move {
            if let Err(e) = core.spell_learn(&word).await {
                tracing::warn!("couldn't add {word} to your dictionary: {e}");
            }
            let _ = qt.queue(|mut this| {
                let text = QString::from(this.last_text.as_str());
                this.as_mut().check(&text);
            });
        });
    }
}
