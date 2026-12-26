use serde::Deserialize;
use std::{env, fmt::Write as _, fs, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    feature: Vec<Entry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    group: String,
    title: String,
    detail: String,
    kind: String,
    #[serde(default)]
    needs: Vec<String>,
    lane: String,
    #[serde(default)]
    recommended: bool,
}

fn pascal(value: &str) -> String {
    value
        .split(['-', '.'])
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map_or_else(String::new, |first| first.to_ascii_uppercase().to_string() + chars.as_str())
        })
        .collect()
}

fn main() {
    let path = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("manifest dir")).join("../../catalog/features.toml");
    println!("cargo:rerun-if-changed={}", path.display());
    let catalog: Catalog = toml::from_str(&fs::read_to_string(&path).expect("read catalog")).expect("parse catalog");
    let mut variants = String::new();
    let mut rows = String::new();
    for entry in &catalog.feature {
        let id = pascal(&entry.id);
        writeln!(variants, "    #[serde(rename = {:?})]\n    {id},", entry.id).expect("write");
        let needs: String = entry.needs.iter().map(|need| format!("Permission::{}, ", pascal(need))).collect();
        writeln!(
            rows,
            "    Descriptor {{ id: FeatureId::{id}, slug: {:?}, group: Group::{}, title: {:?}, detail: {:?}, kind: Kind::{}, needs: &[{needs}], lane: Lane::{}, recommended: {} }},",
            entry.id, pascal(&entry.group), entry.title, entry.detail, pascal(&entry.kind), pascal(&entry.lane), entry.recommended
        )
        .expect("write");
    }
    let code = format!(
        "#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]\npub enum FeatureId {{\n{variants}}}\n\npub static CATALOG: &[Descriptor] = &[\n{rows}];\n"
    );
    fs::write(Path::new(&env::var("OUT_DIR").expect("out dir")).join("catalog.rs"), code).expect("write catalog");
}
