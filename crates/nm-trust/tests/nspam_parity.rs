//! The Rust nspam port against scores from a line-for-line Java translation
//! of Wisp's Kotlin implementation (same model, same fixtures). The Java
//! reference lives outside the repo; see nspam/README.md.

use base64::Engine;
use nm_trust::nspam::{Classifier, NoteInput, features_for_test};

fn fixtures() -> Vec<(String, Vec<NoteInput>)> {
    let mut out: Vec<(String, Vec<NoteInput>)> = Vec::new();
    for line in include_str!("nspam/fixtures.tsv").lines() {
        let p: Vec<&str> = line.split('\t').collect();
        let content = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(p[3]).unwrap()).unwrap();
        let tags = p[2].split(',').filter(|t| !t.is_empty()).map(|t| vec![t.to_string()]).collect();
        let note = NoteInput { content, tags, created_at: p[1].parse().unwrap() };
        match out.iter_mut().find(|(n, _)| n == p[0]) {
            Some((_, v)) => v.push(note),
            None => out.push((p[0].to_string(), vec![note])),
        }
    }
    out
}

#[test]
fn matches_the_reference_implementation() {
    let classifier = Classifier::bundled().expect("bundled model loads");
    let expected: Vec<(String, f64, f64, f64)> = include_str!("nspam/expected.tsv")
        .lines()
        .map(|l| {
            let p: Vec<&str> = l.split('\t').collect();
            (p[0].into(), p[1].parse().unwrap(), p[2].parse().unwrap(), p[3].parse().unwrap())
        })
        .collect();
    for (name, notes) in fixtures() {
        let (_, _, raw_want, fsum_want) = expected.iter().find(|e| e.0 == name).expect("expected row");
        // Same notes the classifier sees (newest 10).
        let mut capped = notes.clone();
        capped.sort_by_key(|n| std::cmp::Reverse(n.created_at));
        capped.truncate(10);
        let f = features_for_test(&capped);
        let fsum: f64 = f.iter().enumerate().map(|(i, v)| *v as f64 * ((i % 97) + 1) as f64).sum();
        assert!(
            (fsum - fsum_want).abs() < 1e-3 * fsum_want.abs().max(1.0),
            "{name}: features differ ({fsum} vs {fsum_want})"
        );
        let raw = classifier.raw_score(&notes).unwrap() as f64;
        assert!((raw - raw_want).abs() < 1e-5, "{name}: score {raw} vs reference {raw_want}");
    }
}

#[test]
fn spam_scores_high_and_chat_low() {
    let c = Classifier::bundled().unwrap();
    let all = fixtures();
    let get = |n: &str| all.iter().find(|(k, _)| k == n).unwrap().1.clone();
    let t = nm_trust::nspam::SPAM_THRESHOLD;
    assert!(c.raw_score(&get("airdrop")).unwrap() >= t);
    for normal in ["conversational", "unicode", "many", "urls", "mentions", "single"] {
        assert!(c.raw_score(&get(normal)).unwrap() < t, "{normal} must not be flagged");
    }
}
