//! Spell check for everything you write, on this computer.
//!
//! Hunspell dictionaries, read by `spellbook` (pure Rust). English (US) is
//! built in, so it works anywhere; other languages come from dictionaries
//! installed on the system (`/usr/share/hunspell` and friends) or put in
//! the data folder's `dictionaries/`. Words you add live in your settings
//! (`spell_words`), so they sync with them. Nothing you type leaves the
//! computer.
//!
//! Positions are UTF-16 offsets, as Qt's text editors count them.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use serde::Serialize;
use spellbook::Dictionary;

use crate::{Core, CoreError};

const BUILTIN: &str = "en_US";
const BUILTIN_AFF: &str = include_str!("../dictionaries/en_US.aff");
const BUILTIN_DIC: &str = include_str!("../dictionaries/en_US.dic");

/// A word the dictionary doesn't know, as UTF-16 offsets into the text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Miss {
    pub start: usize,
    pub end: usize,
    pub word: String,
}

fn cache() -> &'static Mutex<HashMap<String, Arc<Dictionary>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Dictionary>>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// Where installed Hunspell dictionaries live.
fn dictionary_dirs(data_dir: &std::path::Path) -> Vec<PathBuf> {
    let mut dirs = vec![data_dir.join("dictionaries")];
    if let Some(d) = dirs::data_dir() {
        dirs.push(d.join("hunspell"));
    }
    for d in ["/usr/share/hunspell", "/usr/share/myspell/dicts", "/usr/share/myspell", "/usr/local/share/hunspell"] {
        dirs.push(PathBuf::from(d));
    }
    dirs
}

/// Languages with a dictionary here ("en_US", "de_DE", …), built-in first.
pub fn languages(data_dir: &std::path::Path) -> Vec<String> {
    let mut out = vec![BUILTIN.to_string()];
    for dir in dictionary_dirs(data_dir) {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        let mut found: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().to_str()?.strip_suffix(".dic").map(str::to_string))
            .filter(|name| dir.join(format!("{name}.aff")).exists())
            // Hunspell's hyphenation and thesaurus files aren't dictionaries.
            .filter(|name| !name.starts_with("hyph_") && !name.starts_with("th_"))
            .collect();
        found.sort();
        for name in found {
            if !out.contains(&name) {
                out.push(name);
            }
        }
    }
    out
}

/// Dictionary files are UTF-8 or ISO 8859-1 (as their `SET` line says).
fn read_text(path: &std::path::Path, latin1: bool) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if latin1 { Some(bytes.iter().map(|&b| b as char).collect()) } else { String::from_utf8(bytes).ok() }
}

fn load(data_dir: &std::path::Path, lang: &str) -> Option<Arc<Dictionary>> {
    if let Some(d) = cache().lock().ok()?.get(lang) {
        return Some(d.clone());
    }
    let dict = if lang == BUILTIN {
        Dictionary::new(BUILTIN_AFF, BUILTIN_DIC).ok()?
    } else {
        let dir = dictionary_dirs(data_dir).into_iter().find(|d| d.join(format!("{lang}.dic")).exists())?;
        let aff_bytes = std::fs::read(dir.join(format!("{lang}.aff"))).ok()?;
        let set = String::from_utf8_lossy(&aff_bytes)
            .lines()
            .find_map(|l| l.trim().strip_prefix("SET ").map(|s| s.trim().to_uppercase()))
            .unwrap_or_else(|| "UTF-8".into());
        let latin1 = matches!(set.as_str(), "ISO8859-1" | "ISO-8859-1");
        if !latin1 && set != "UTF-8" {
            tracing::info!("spell check: {lang} uses {set}, which isn't supported");
            return None;
        }
        let aff = read_text(&dir.join(format!("{lang}.aff")), latin1)?;
        let dic = read_text(&dir.join(format!("{lang}.dic")), latin1)?;
        match Dictionary::new(&aff, &dic) {
            Ok(d) => d,
            Err(e) => {
                tracing::info!("spell check: couldn't read the {lang} dictionary: {e}");
                return None;
            }
        }
    };
    let dict = Arc::new(dict);
    cache().lock().ok()?.insert(lang.to_string(), dict.clone());
    Some(dict)
}

/// The language to check in: the setting, else the system's, else English.
fn pick_language(setting: &str, available: &[String]) -> Option<String> {
    if setting == "off" {
        return None;
    }
    if !setting.is_empty() && available.iter().any(|l| l == setting) {
        return Some(setting.to_string());
    }
    let system = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty() && s != "C" && s != "POSIX"))
        .unwrap_or_default();
    let system = system.split(['.', '@']).next().unwrap_or("").to_string();
    if available.contains(&system) {
        return Some(system);
    }
    let lang = system.split('_').next().unwrap_or("");
    if !lang.is_empty()
        && let Some(l) = available.iter().find(|l| l.split('_').next() == Some(lang))
    {
        return Some(l.clone());
    }
    Some(BUILTIN.to_string())
}

/// Byte ranges to leave alone: code in backticks (fenced or inline).
fn code_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut rest = 0;
    while let Some(i) = text[rest..].find("```") {
        let start = rest + i;
        let end = text[start + 3..].find("```").map(|j| start + 3 + j + 3).unwrap_or(text.len());
        out.push((start, end));
        rest = end;
    }
    let mut open: Option<usize> = None;
    for (i, c) in text.char_indices() {
        if c != '`' || out.iter().any(|(s, e)| i >= *s && i < *e) {
            continue;
        }
        match open.take() {
            Some(s) => out.push((s, i + 1)),
            None => open = Some(i),
        }
    }
    out
}

/// Whitespace-separated pieces that aren't prose: links, Nostr references,
/// mentions, hashtags, emoji codes, emails and paths.
fn skip_chunk(chunk: &str) -> bool {
    let c = chunk.trim_start_matches(['(', '[', '"', '\'', '“', '‘', '<']);
    let lower = c.to_lowercase();
    if c.starts_with('@') || c.starts_with('#') || lower.starts_with("www.") || lower.contains("://") {
        return true;
    }
    if ["nostr:", "npub1", "nprofile1", "note1", "nevent1", "naddr1", "nsec1", "lnbc", "lnurl"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        return true;
    }
    let core = c.trim_end_matches(['.', ',', '!', '?', ';', ')', ']', '"', '\'', '”', '’', '>']);
    if core.len() > 2 && core.starts_with(':') && core.ends_with(':') {
        return true;
    }
    core.contains('/') || core.trim_start_matches('@').contains('@') || core.contains('_')
}

fn is_word_char(c: char) -> bool {
    c.is_alphabetic() || c == '\'' || c == '’'
}

/// Words worth checking, as byte ranges.
fn words(text: &str) -> Vec<(usize, usize)> {
    let code = code_ranges(text);
    let in_code = |i: usize| code.iter().any(|(s, e)| i >= *s && i < *e);
    let mut out = Vec::new();
    let mut chunk_start = None;
    let mut chunks = Vec::new();
    for (i, c) in text.char_indices().chain(std::iter::once((text.len(), ' '))) {
        match (c.is_whitespace(), chunk_start) {
            (false, None) => chunk_start = Some(i),
            (true, Some(s)) => {
                chunks.push((s, i));
                chunk_start = None;
            }
            _ => {}
        }
    }
    for (cs, ce) in chunks {
        let chunk = &text[cs..ce];
        if skip_chunk(chunk) {
            continue;
        }
        // Words: runs of letters (and apostrophes inside them).
        let mut start = None;
        for (j, c) in chunk.char_indices().chain(std::iter::once((chunk.len(), ' '))) {
            match (is_word_char(c), start) {
                (true, None) => start = Some(j),
                (false, Some(s)) => {
                    start = None;
                    // A digit glued on ("3rd", "v2") isn't a word to check.
                    let glued = chunk[..s].chars().next_back().is_some_and(|p| p.is_ascii_digit())
                        || chunk[j..].chars().next().is_some_and(|n| n.is_ascii_digit());
                    let w = &chunk[s..j];
                    let lead = w.len() - w.trim_start_matches(['\'', '’']).len();
                    let w = w.trim_matches(['\'', '’']);
                    if glued || w.is_empty() || in_code(cs + s) {
                        continue;
                    }
                    out.push((cs + s + lead, cs + s + lead + w.len()));
                }
                _ => {}
            }
        }
    }
    out
}

/// Words left to the writer: acronyms (NIP, DVM) and mixed case (GitHub).
fn leave_alone(word: &str) -> bool {
    word.chars().skip(1).any(char::is_uppercase)
}

fn known(dict: &Dictionary, personal: &[String], word: &str) -> bool {
    let plain = word.replace('’', "'");
    personal.iter().any(|p| p.eq_ignore_ascii_case(&plain))
        || dict.check(&plain)
        // "nostr's": the word itself is what matters.
        || plain.strip_suffix("'s").is_some_and(|stem| dict.check(stem) || personal.iter().any(|p| p.eq_ignore_ascii_case(stem)))
}

/// Misspelled words in `text`.
pub fn check(dict: &Dictionary, personal: &[String], text: &str) -> Vec<Miss> {
    let ranges = words(text);
    if ranges.is_empty() {
        return Vec::new();
    }
    // Byte offset → UTF-16 offset, walking once.
    let mut utf16 = HashMap::with_capacity(ranges.len() * 2);
    let wanted: std::collections::HashSet<usize> = ranges.iter().flat_map(|(s, e)| [*s, *e]).collect();
    let mut u = 0;
    for (i, c) in text.char_indices() {
        if wanted.contains(&i) {
            utf16.insert(i, u);
        }
        u += c.len_utf16();
    }
    utf16.insert(text.len(), u);
    ranges
        .into_iter()
        .filter_map(|(s, e)| {
            let word = &text[s..e];
            (!leave_alone(word) && !known(dict, personal, word)).then(|| Miss {
                start: utf16[&s],
                end: utf16[&e],
                word: word.to_string(),
            })
        })
        .collect()
}

impl Core {
    /// Languages spell check can use here.
    pub fn spell_languages(&self) -> Vec<String> {
        languages(&self.data_dir)
    }

    /// The language spell check uses now (None when it's off).
    pub async fn spell_language(&self) -> Option<String> {
        let setting = self.prefs().await.spell_language;
        pick_language(&setting, &self.spell_languages())
    }

    /// Misspelled words in `text` (none when spell check is off).
    pub async fn spell_check(&self, text: String) -> Vec<Miss> {
        let Some(lang) = self.spell_language().await else { return Vec::new() };
        let personal = self.prefs().await.spell_words;
        let data_dir = self.data_dir.clone();
        tokio::task::spawn_blocking(move || match load(&data_dir, &lang) {
            Some(dict) => check(&dict, &personal, &text),
            None => Vec::new(),
        })
        .await
        .unwrap_or_default()
    }

    /// Up to five suggestions for a word.
    pub async fn spell_suggest(&self, word: String) -> Vec<String> {
        let Some(lang) = self.spell_language().await else { return Vec::new() };
        let data_dir = self.data_dir.clone();
        tokio::task::spawn_blocking(move || {
            let Some(dict) = load(&data_dir, &lang) else { return Vec::new() };
            let mut out = Vec::new();
            dict.suggest(&word.replace('’', "'"), &mut out);
            out.truncate(5);
            out
        })
        .await
        .unwrap_or_default()
    }

    /// Add a word to your dictionary (kept in your settings, so it syncs).
    pub async fn spell_learn(self: &Arc<Self>, word: &str) -> Result<(), CoreError> {
        let word = word.trim().replace('’', "'");
        let mut prefs = self.prefs().await;
        if word.is_empty() || prefs.spell_words.iter().any(|w| w.eq_ignore_ascii_case(&word)) {
            return Ok(());
        }
        prefs.spell_words.push(word);
        self.set_prefs(prefs).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn misses(text: &str, personal: &[&str]) -> Vec<String> {
        let dict = load(std::path::Path::new("/nonexistent"), BUILTIN).unwrap();
        let personal: Vec<String> = personal.iter().map(|s| s.to_string()).collect();
        check(&dict, &personal, text).into_iter().map(|m| m.word).collect()
    }

    #[test]
    fn finds_misspellings_in_prose() {
        assert_eq!(misses("I recieve teh notes, don't I?", &[]), vec!["recieve", "teh"]);
        assert!(misses("It's a sunny day and the relay's fine.", &[]).is_empty());
    }

    #[test]
    fn leaves_nostr_and_code_alone() {
        let text = "see nostr:npub1abcxyz and @jack, #nostrdev, :zapz: https://exmaple.com/wrod \
                    `fn mian()` ```\nlet zzq = 1;\n``` NIP DVM GitHub v2beta 3rdz me@exmple.org a/b_c";
        assert!(misses(text, &[]).is_empty(), "{:?}", misses(text, &[]));
    }

    #[test]
    fn your_words_count() {
        assert_eq!(misses("zapping nostr", &[]), vec!["nostr"]);
        assert!(misses("zapping nostr, Nostr's", &["nostr"]).is_empty());
    }

    #[test]
    fn positions_are_utf16() {
        let dict = load(std::path::Path::new("/nonexistent"), BUILTIN).unwrap();
        let text = "🦀 wrold";
        let m = check(&dict, &[], text);
        assert_eq!(m.len(), 1);
        // The crab is two UTF-16 units, then a space.
        assert_eq!((m[0].start, m[0].end), (3, 8));
    }

    #[test]
    fn language_falls_back_sensibly() {
        let avail = vec!["en_US".to_string(), "de_DE".to_string()];
        assert_eq!(pick_language("off", &avail), None);
        assert_eq!(pick_language("de_DE", &avail).as_deref(), Some("de_DE"));
        assert!(pick_language("xx_YY", &avail).is_some());
    }
}
