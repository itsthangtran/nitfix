use nitfix_core::{CATALOG, Descriptor};
use std::sync::LazyLock;

static LOWERCASE: LazyLock<Vec<String>> =
    LazyLock::new(|| CATALOG.iter().map(|entry| format!("{}\n{}", entry.title, entry.detail).to_lowercase()).collect());

/// Features whose title or detail contains every word of `query`, in catalog order.
pub fn search(query: &str) -> impl Iterator<Item = &'static Descriptor> {
    let query = query.to_lowercase();
    CATALOG
        .iter()
        .zip(LOWERCASE.iter())
        .filter(move |(_, text)| query.split_whitespace().all(|word| text.contains(word)))
        .map(|(entry, _)| entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use nitfix_core::FeatureId;

    fn hits(query: &str) -> Vec<FeatureId> {
        search(query).map(|entry| entry.id).collect()
    }

    #[test]
    fn words_match_in_any_order_and_case_across_title_and_detail() {
        assert!(hits("DARK toggle").contains(&FeatureId::DarkModeToggle));
        assert!(hits("toggle dark").contains(&FeatureId::DarkModeToggle));
        assert!(hits("applenotes copy").contains(&FeatureId::NotesCopyLink));
    }

    #[test]
    fn every_word_must_match() {
        assert!(hits("dark zzzz").is_empty());
        assert_eq!(hits("  ").len(), CATALOG.len());
    }
}
