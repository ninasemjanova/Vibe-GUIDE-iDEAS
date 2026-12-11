//! Cheap text similarity for `find_similar_concepts`.
//!
//! Mirrors the *role* of Idea Git's matching step (spec 9.4: compare a
//! new move against existing concepts before creating one) without
//! embeddings: set cosine over lowercased content words. Good enough to
//! catch "offline-first todo sync" vs "sync todo between devices".

use std::collections::HashSet;

const STOP: &[&str] = &[
    "the", "and", "for", "that", "with", "this", "from", "have", "has", "are", "was", "were",
    "will", "would", "could", "should", "can", "let", "lets", "its", "our", "your", "their",
    "into", "than", "then", "them", "they", "but", "not", "use", "using", "make", "want",
    "like", "just", "also", "very", "more", "some", "any", "all", "one", "too", "need",
];

pub fn tokens(text: &str) -> HashSet<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() >= 3 && !STOP.contains(w))
        .map(|w| {
            // Crude plural fold so "devices" matches "device".
            match w.strip_suffix('s') {
                Some(stem) if stem.len() >= 3 => stem.to_string(),
                _ => w.to_string(),
            }
        })
        .collect()
}

/// Set cosine in 0..=1. Zero when either side has no content words.
pub fn score(a: &str, b: &str) -> f64 {
    let (ta, tb) = (tokens(a), tokens(b));
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter = ta.intersection(&tb).count() as f64;
    inter / ((ta.len() as f64) * (tb.len() as f64)).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn related_text_scores_higher_than_unrelated() {
        let near = score("todo app that syncs between devices", "Todo app device sync");
        let far = score("todo app that syncs between devices", "payment gateway retry policy");
        assert!(near > 0.4, "{near}");
        assert!(far < 0.1, "{far}");
    }

    #[test]
    fn empty_input_is_zero() {
        assert_eq!(score("", "anything"), 0.0);
        assert_eq!(score("a an of", "the and"), 0.0);
    }
}
