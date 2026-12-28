//! Words that macOS itself shows, in every language, to recognise its interface whatever the
//! language is.

use objc2_foundation::{NSBundle, NSDictionary, NSLocale, NSString, NSURL};
use std::{collections::BTreeMap, path::Path};

/// Reads `keys` from a `.loctable` file. Each result maps the keys to one language's words;
/// languages that miss a key are left out.
pub fn read(table: &Path, keys: &[&str]) -> Vec<BTreeMap<String, String>> {
    let Some(url) = NSURL::from_file_path(table) else { return Vec::new() };
    // SAFETY: Foundation reads a property list, whose dictionaries have only strings as keys. The type
    // of every value is checked below.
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

/// The word for `key` in the language that macOS shows to this person.
pub fn shown(table: &Path, key: &str) -> Option<String> {
    let url = NSURL::from_file_path(table)?;
    // SAFETY: Foundation reads a property list, whose dictionaries have only strings as keys. The type
    // of every value is checked below.
    #[allow(deprecated)]
    let all = unsafe { NSDictionary::<NSString>::dictionaryWithContentsOfURL(&url) }?;
    let wanted = NSLocale::preferredLanguages();
    let best = NSBundle::preferredLocalizationsFromArray_forPreferences(&all.allKeys(), Some(&wanted));
    let language = all.objectForKey(&*best.firstObject()?)?.downcast::<NSDictionary>().ok()?;
    let word = language.objectForKey(&*NSString::from_str(key))?.downcast::<NSString>().ok()?;
    Some(word.to_string()).filter(|word| !word.is_empty())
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
        assert!(shown(table, "Close").is_some_and(|word| words.iter().any(|row| row["Close"] == word)));
        assert_eq!(shown(table, "no such key"), None);
    }
}
