//! Words that macOS itself shows, in every language, to recognise its interface whatever the
//! language is.

use objc2_foundation::{NSDictionary, NSString, NSURL};
use std::{collections::BTreeMap, path::Path};

/// Reads `keys` from a `.loctable` file. Each result maps the keys to one language's words;
/// languages that miss a key are left out.
pub fn read(table: &Path, keys: &[&str]) -> Vec<BTreeMap<String, String>> {
    let Some(url) = NSURL::from_file_path(table) else { return Vec::new() };
    #[allow(deprecated)]
    let Some(all) = (unsafe { NSDictionary::<NSString>::dictionaryWithContentsOfURL(&url) }) else { return Vec::new() };
    let keys: Vec<_> = keys.iter().map(|key| (*key, NSString::from_str(key))).collect();
    let (_, languages) = all.to_vecs();
    languages
        .into_iter()
        .filter_map(|language| language.downcast::<NSDictionary>().ok())
        .filter_map(|language| {
            keys.iter()
                .map(|(name, key)| {
                    let word = language.objectForKey(key)?.downcast::<NSString>().ok()?;
                    Some(((*name).to_owned(), word.to_string()))
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_center_words_are_found_in_many_languages() {
        let table =
            Path::new("/System/Library/CoreServices/NotificationCenter.app/Contents/Resources/Localizable.loctable");
        let words = read(table, &["Close", "Clear All"]);
        assert!(words.len() > 10);
        assert!(words.iter().any(|word| word["Close"] == "Close" && word["Clear All"] == "Clear All"));
        assert!(read(Path::new("/nitfix/none.loctable"), &["Close"]).is_empty());
    }
}
