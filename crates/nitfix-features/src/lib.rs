//! Every feature, by area.

mod finder;
mod media;
mod menu_bar;
mod windows;

use nitfix_core::Feature;

/// In no particular order.
pub fn features() -> Vec<Box<dyn Feature>> {
    [finder::features, media::features, menu_bar::features, windows::features]
        .into_iter()
        .flat_map(|features| features())
        .collect()
}

#[cfg(test)]
mod tests {
    use nitfix_core::CATALOG;

    #[test]
    fn every_catalog_row_is_built_once() {
        let mut built: Vec<_> = super::features().iter().map(|feature| feature.id()).collect();
        built.sort_unstable();
        assert_eq!(built, CATALOG.iter().map(|row| row.id).collect::<Vec<_>>());
    }
}
