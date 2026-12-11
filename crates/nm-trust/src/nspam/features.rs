//! nspam feature extraction, following Wisp's Kotlin implementation (MIT).
//!
//! String lengths and n-gram windows count UTF-16 code units, as the JVM
//! reference does; regexes use Unicode classes (as the Android/ICU reference
//! and the Python training pipeline do).

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

use super::murmur::hash32;

pub const N_CHAR: usize = 131_072;
pub const N_WORD: usize = 131_072;
pub const N_STRUCTURAL: usize = 17;
pub const N_GROUP: usize = 6;
pub const TOTAL: usize = N_CHAR + N_WORD + N_STRUCTURAL + N_GROUP;

/// One of the author's notes.
#[derive(Debug, Clone)]
pub struct NoteInput {
    pub content: String,
    pub tags: Vec<Vec<String>>,
    pub created_at: i64,
}

const INVISIBLE: [char; 21] = [
    '\u{180E}', '\u{200B}', '\u{200C}', '\u{200D}', '\u{200E}', '\u{200F}', '\u{202A}', '\u{202B}', '\u{202C}',
    '\u{202D}', '\u{202E}', '\u{2060}', '\u{2061}', '\u{2062}', '\u{2063}', '\u{2064}', '\u{2066}', '\u{2067}',
    '\u{2068}', '\u{2069}', '\u{FEFF}',
];

fn re(p: &str) -> Regex {
    Regex::new(p).expect("valid nspam regex")
}

static PRE_URL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)https?://([^\s/]+)(/\S*)?"));
static WS: LazyLock<Regex> = LazyLock::new(|| re(r"\s+"));
static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"[\p{L}\p{N}_]{2,}"));
static URL: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)https?://([^\s/]+)"));
static MENTION: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)\b(?:nostr:)?(?:npub1|note1|nprofile1|nevent1|naddr1)[0-9a-z]+"));
static HASHTAG: LazyLock<Regex> = LazyLock::new(|| re(r"#\w+"));
static NONWS: LazyLock<Regex> = LazyLock::new(|| re(r"\S+"));
static EMOJI: LazyLock<Regex> = LazyLock::new(|| re(r"[\p{Emoji_Presentation}\p{Extended_Pictographic}]"));
static DIGIT: LazyLock<Regex> = LazyLock::new(|| re(r"\p{N}"));
static PUNCT: LazyLock<Regex> = LazyLock::new(|| re(r"\p{P}"));
static TOKENIZE: LazyLock<Regex> = LazyLock::new(|| re(r"\p{L}[\p{L}\p{M}\p{N}_]*|\p{N}+|https?://\S+|[#@]\w+"));
static LETTER: LazyLock<Regex> = LazyLock::new(|| re(r"^\p{L}$"));
static UPPER: LazyLock<Regex> = LazyLock::new(|| re(r"^\p{Uppercase}$"));

fn utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// UTF-8 bytes of UTF-16 units the way the JVM encodes them: a lone
/// surrogate becomes '?'.
fn jvm_utf8(units: &[u16]) -> Vec<u8> {
    let s: String = char::decode_utf16(units.iter().copied()).map(|r| r.unwrap_or('?')).collect();
    s.into_bytes()
}

/// First `n` UTF-16 units of `s` (like Kotlin's take(n)).
fn take_utf16(s: &str, n: usize) -> String {
    let units: Vec<u16> = s.encode_utf16().take(n).collect();
    char::decode_utf16(units).map(|r| r.unwrap_or('?')).collect()
}

/// Characters a JVM `Char` loop sees as single units (BMP only).
fn bmp_chars(s: &str) -> impl Iterator<Item = char> + '_ {
    s.chars().filter(|c| (*c as u32) < 0x10000)
}

pub struct Prepared {
    pub text: String,
    pub raw_text: String,
}

pub fn count_invisible(s: &str) -> usize {
    s.chars().filter(|c| INVISIBLE.contains(c)).count()
}

pub fn preprocess(text: &str) -> Prepared {
    let nfkc: String = text.nfkc().collect();
    let stripped: String = nfkc.chars().filter(|c| !INVISIBLE.contains(c)).collect();
    let stripped = PRE_URL.replace_all(&stripped, |c: &regex::Captures| format!("http://{}", c[1].to_lowercase()));
    let lowered = stripped.to_lowercase();
    let collapsed = WS.replace_all(&lowered, " ");
    Prepared { text: collapsed.trim().to_string(), raw_text: nfkc }
}

fn hash_into(token: &[u8], features: &mut [f32], offset: usize, n: usize) {
    let h = hash32(token);
    let index = ((h as i64).abs() % n as i64) as usize;
    features[offset + index] += if h >= 0 { 1.0 } else { -1.0 };
}

fn hash_char_wb_ngrams(text: &str, features: &mut [f32]) {
    let normalized = WS.replace_all(text, " ");
    for word in normalized.split(' ') {
        if word.is_empty() {
            continue;
        }
        let padded: Vec<u16> = format!(" {word} ").encode_utf16().collect();
        for n in 3..=5 {
            if padded.len() < n {
                continue;
            }
            for start in 0..=padded.len() - n {
                hash_into(&jvm_utf8(&padded[start..start + n]), features, 0, N_CHAR);
            }
        }
    }
}

fn hash_word_ngrams(text: &str, features: &mut [f32]) {
    let tokens: Vec<&str> = WORD.find_iter(text).map(|m| m.as_str()).collect();
    for t in &tokens {
        hash_into(t.as_bytes(), features, N_CHAR, N_WORD);
    }
    for w in tokens.windows(2) {
        hash_into(format!("{} {}", w[0], w[1]).as_bytes(), features, N_CHAR, N_WORD);
    }
}

fn structural(raw: &str, tags: &[Vec<String>]) -> [f32; N_STRUCTURAL] {
    let len = utf16_len(raw) as f32;
    let tokens = NONWS.find_iter(raw).count() as f32;
    let domains: Vec<String> = URL.captures_iter(raw).map(|c| c[1].to_lowercase()).collect();
    let url_count = domains.len() as f32;
    let unique_domains = domains.iter().collect::<HashSet<_>>().len() as f32;
    let mentions = MENTION.find_iter(raw).count() as f32;
    let hashtags = HASHTAG.find_iter(raw).count() as f32;
    let (mut p, mut e, mut t, mut other) = (0f32, 0f32, 0f32, 0f32);
    for tag in tags {
        match tag.first().map(String::as_str) {
            None => {}
            Some("p") => p += 1.0,
            Some("e") => e += 1.0,
            Some("t") => t += 1.0,
            Some(_) => other += 1.0,
        }
    }
    let emoji = EMOJI.find_iter(raw).count() as f32;
    let ratio = |n: f32| if len > 0.0 { n / len } else { 0.0 };
    let mut buf = [0u8; 4];
    let mut alpha = 0usize;
    let mut caps = 0usize;
    for c in bmp_chars(raw) {
        let s = c.encode_utf8(&mut buf);
        if LETTER.is_match(s) {
            alpha += 1;
            if UPPER.is_match(s) {
                caps += 1;
            }
        }
    }
    let caps_ratio = if alpha > 0 { caps as f32 / alpha as f32 } else { 0.0 };
    [
        len,
        tokens,
        url_count,
        unique_domains,
        mentions,
        hashtags,
        p,
        e,
        t,
        other,
        emoji,
        ratio(emoji),
        count_invisible(raw) as f32,
        caps_ratio,
        ratio(DIGIT.find_iter(raw).count() as f32),
        ratio(PUNCT.find_iter(raw).count() as f32),
        0.0,
    ]
}

fn population_std_dev(values: &[f32]) -> f32 {
    let n = values.len();
    if n <= 1 {
        return 0.0;
    }
    let mut sum = 0f32;
    for v in values {
        sum += v;
    }
    let mean = sum / n as f32;
    let variance: f64 = values.iter().map(|v| ((v - mean) * (v - mean)) as f64).sum::<f64>() / n as f64;
    variance.sqrt() as f32
}

pub fn extract(notes: &[NoteInput]) -> Vec<f32> {
    let mut f = vec![0f32; TOTAL];
    let n = notes.len();
    if n == 0 {
        return f;
    }
    let preps: Vec<Prepared> = notes.iter().map(|x| preprocess(&x.content)).collect();
    let char_text = preps.iter().map(|p| p.raw_text.as_str()).collect::<Vec<_>>().join(" ");
    hash_char_wb_ngrams(&char_text, &mut f);
    let word_text = preps.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" ");
    hash_word_ngrams(&word_text, &mut f);

    let mut sums = [0f32; N_STRUCTURAL];
    let mut lengths = Vec::with_capacity(n);
    let mut bodies = Vec::with_capacity(n);
    for note in notes {
        let raw = &note.content;
        let body: String = raw.chars().filter(|c| !INVISIBLE.contains(c)).collect();
        bodies.push(take_utf16(&body.trim().to_lowercase(), 200));
        let s = structural(raw, &note.tags);
        for (sum, v) in sums.iter_mut().zip(s) {
            *sum += v;
        }
        lengths.push(utf16_len(raw) as f32);
    }
    let off = N_CHAR + N_WORD;
    for i in 0..N_STRUCTURAL {
        f[off + i] = sums[i] / n as f32;
    }
    let g = off + N_STRUCTURAL;
    f[g] = n as f32;
    f[g + 1] = if n > 1 {
        let max = notes.iter().map(|x| x.created_at).max().unwrap_or(0);
        let min = notes.iter().map(|x| x.created_at).min().unwrap_or(0);
        (max - min) as f32 / 3600.0
    } else {
        0.0
    };
    f[g + 2] = bodies.iter().filter(|b| !b.is_empty()).collect::<HashSet<_>>().len() as f32;
    if n >= 2 {
        f[g + 3] = population_std_dev(&lengths);
        let token_lists: Vec<Vec<String>> = notes
            .iter()
            .map(|x| TOKENIZE.find_iter(&x.content.to_lowercase()).map(|m| m.as_str().to_string()).collect())
            .collect();
        let firsts: Vec<&String> = token_lists.iter().filter_map(|t| t.first()).collect();
        if !firsts.is_empty() {
            let mut counts: HashMap<&String, usize> = HashMap::new();
            for t in &firsts {
                *counts.entry(t).or_default() += 1;
            }
            f[g + 4] = *counts.values().max().unwrap_or(&0) as f32 / n as f32;
        }
        let sets: Vec<HashSet<&String>> = token_lists.iter().map(|t| t.iter().collect()).collect();
        let (mut sum, mut count) = (0f64, 0usize);
        for i in 0..n {
            for j in i + 1..n {
                let union = sets[i].union(&sets[j]).count();
                if union > 0 {
                    sum += sets[i].intersection(&sets[j]).count() as f64 / union as f64;
                }
                count += 1;
            }
        }
        if count > 0 {
            f[g + 5] = (sum / count as f64) as f32;
        }
    }
    f
}
