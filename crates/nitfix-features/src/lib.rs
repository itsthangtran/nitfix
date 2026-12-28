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
    use nitfix_core::{CATALOG, FeatureId, Host, InputFilter, Signal};
    use serde_json::Value;
    use std::time::Duration;

    struct Idle;

    impl Host for Idle {
        fn add_filter(&self, _: FeatureId, _: Box<dyn InputFilter>) {}
        fn remove_filters(&self, _: FeatureId) {}
        fn poster(&self, _: FeatureId) -> Box<dyn Fn(Value) + Send + Sync> {
            Box::new(|_| {})
        }
        fn wake_after(&self, _: FeatureId, _: Duration, _: u64) {}
        fn options(&self, _: FeatureId) -> Value {
            Value::Null
        }
    }

    #[test]
    fn a_message_that_cannot_be_read_is_an_error() {
        let posting = [
            FeatureId::FinderCutPaste,
            FeatureId::OptionNNewFile,
            FeatureId::GuardCommandQ,
            FeatureId::DockClickActiveApp,
            FeatureId::QuitOnLastWindow,
            FeatureId::GreenButtonFill,
        ];
        for mut feature in super::features() {
            if posting.contains(&feature.id()) {
                let result = feature.on_signal(&Signal::Custom(Value::Null), &Idle);
                assert!(result.is_err(), "{}", feature.id().slug());
            }
        }
    }

    #[test]
    fn every_catalog_row_is_built_once() {
        let mut built: Vec<_> = super::features().iter().map(|feature| feature.id()).collect();
        built.sort_unstable();
        assert_eq!(built, CATALOG.iter().map(|row| row.id).collect::<Vec<_>>());
    }
}
