//! Picks a screen color and copies it as text.

use anyhow::Result;
use nitfix_core::{
    Feature, FeatureId, Host, Output,
    settings::{Control, OptionSpec},
};
use nitfix_platform::{
    color::{self, Rgb},
    log, pasteboard, result_panel,
};
use serde_json::Value;

/// How the color is written.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Format {
    #[default]
    Hex,
    Rgb,
    Oklch,
}

impl Format {
    const ALL: [Self; 3] = [Self::Hex, Self::Rgb, Self::Oklch];

    /// As it is saved.
    fn id(self) -> &'static str {
        match self {
            Self::Hex => "hex",
            Self::Rgb => "rgb",
            Self::Oklch => "oklch",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Hex => "Hex",
            Self::Rgb => "RGB",
            Self::Oklch => "OKLCH",
        }
    }

    /// Hex when nothing, or something unknown, is saved.
    fn saved(options: &Value) -> Self {
        let id = options["format"].as_str();
        Self::ALL.into_iter().find(|format| Some(format.id()) == id).unwrap_or_default()
    }
}

pub struct PickColor;

impl Feature for PickColor {
    fn id(&self) -> FeatureId {
        FeatureId::PickColor
    }

    fn run(&mut self, host: &dyn Host) -> Result<Output> {
        let format = Format::saved(&host.options(self.id()));
        color::pick(move |color| {
            let Some(color) = color else { return };
            let text = write(color, format);
            if let Err(error) = pasteboard::set_text(&text) {
                log::error(format_args!("copying the color failed: {error}"));
            } else {
                result_panel::show_message("eyedropper", &text);
            }
        });
        Ok(Output::default())
    }

    fn option_specs(&self) -> Vec<OptionSpec> {
        let choices = Format::ALL.map(|format| (format.id().into(), format.label().into())).into();
        let control = Control::Choice { default: Format::default().id().into(), choices };
        vec![OptionSpec { key: "format".into(), label: "Copy as".into(), control }]
    }
}

fn write(color: Rgb, format: Format) -> String {
    let [red, green, blue] = color.map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8);
    match format {
        Format::Rgb => format!("rgb({red}, {green}, {blue})"),
        Format::Oklch => {
            let [lightness, chroma, hue] = oklch(color);
            format!("oklch({}% {} {})", trim(lightness * 100.0, 2), trim(chroma, 4), trim(hue, 2))
        }
        Format::Hex => format!("#{red:02X}{green:02X}{blue:02X}"),
    }
}

fn trim(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.into() }
}

fn linear(part: f64) -> f64 {
    let size = part.abs();
    let linear = if size <= 0.040_45 { size / 12.92 } else { ((size + 0.055) / 1.055).powf(2.4) };
    linear.copysign(part)
}

/// Björn Ottosson's OKLab in polar form: lightness 0 to 1, chroma, hue in degrees.
fn oklch(color: Rgb) -> [f64; 3] {
    let [red, green, blue] = color.map(linear);
    let long = (0.412_221_470_8 * red + 0.536_332_536_3 * green + 0.051_445_994_5 * blue).cbrt();
    let medium = (0.211_903_498_2 * red + 0.680_699_545_1 * green + 0.107_396_956_6 * blue).cbrt();
    let short = (0.088_302_461_9 * red + 0.281_718_837_6 * green + 0.629_978_700_5 * blue).cbrt();
    let lightness = 0.210_454_255_3 * long + 0.793_617_785_0 * medium - 0.004_072_046_8 * short;
    let a = 1.977_998_495_1 * long - 2.428_592_205_0 * medium + 0.450_593_709_9 * short;
    let b = 0.025_904_037_1 * long + 0.782_771_766_2 * medium - 0.808_675_766_0 * short;
    let chroma = a.hypot(b);
    // Gray has no hue; what is left is rounding noise.
    if chroma < 0.000_05 {
        [lightness, 0.0, 0.0]
    } else {
        [lightness, chroma, b.atan2(a).to_degrees().rem_euclid(360.0)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const RED: Rgb = [1.0, 0.0, 0.0];

    #[test]
    fn saved_formats_are_found_and_others_mean_hex() {
        for (options, format) in [
            (json!({"format": "hex"}), Format::Hex),
            (json!({"format": "rgb"}), Format::Rgb),
            (json!({"format": "oklch"}), Format::Oklch),
            (json!({"format": "cmyk"}), Format::Hex),
            (json!({"format": 3}), Format::Hex),
            (Value::Null, Format::Hex),
        ] {
            assert_eq!(Format::saved(&options), format, "{options}");
        }
    }

    #[test]
    fn hex_and_rgb_round_and_clamp() {
        assert_eq!(write([0.2, 0.4, 0.6], Format::Hex), "#336699");
        assert_eq!(write([0.2, 0.4, 0.6], Format::Rgb), "rgb(51, 102, 153)");
        assert_eq!(write([1.09, -0.2, 0.0], Format::Hex), "#FF0000");
    }

    #[test]
    fn oklch_matches_the_css_reference_colors() {
        let write = |color| write(color, Format::Oklch);
        assert_eq!(write(RED), "oklch(62.8% 0.2577 29.23)");
        assert_eq!(write([0.0, 1.0, 0.0]), "oklch(86.64% 0.2948 142.5)");
        assert_eq!(write([0.0, 0.0, 1.0]), "oklch(45.2% 0.3132 264.05)");
        assert_eq!(write([1.0; 3]), "oklch(100% 0 0)");
        assert_eq!(write([0.0; 3]), "oklch(0% 0 0)");
        assert_eq!(write([0.5; 3]), "oklch(59.82% 0 0)");
    }

    #[test]
    fn oklch_keeps_colors_outside_srgb() {
        assert!(oklch([1.093, -0.227, -0.150])[1] > oklch(RED)[1]);
    }
}
