# Feature catalog

`features.toml` holds one `[[feature]]` row per feature. `crates/nitfix-core/build.rs` turns the rows into `FeatureId` and `CATALOG`, so a row is all it takes to declare a feature.

## Schema

| Key | Value |
| --- | --- |
| `id` | Unique kebab slug. `finder-menu.`, `service.`, and `intent.` prefix those groups. The PascalCase form is the Rust variant and must also be unique. |
| `group` | Kebab-case form of a core `Group`. |
| `title` | Short sentence-case name. |
| `detail` | Required behavior, at most 300 characters. |
| `kind` | `behavior`, `action`, `finder-item`, `service`, or `intent`. |
| `needs` | Optional: `accessibility`, `screen-recording`, `full-disk-access`, `automation`, `microphone`, `notifications`. |
| `lane` | `vm`, or `hardware` when a macOS VM cannot exercise the feature. |

A bullet naming several separately triggerable things is several rows. Variants chosen by an option are one row.

## Counts

Counts are the number of rows, never a hand-kept figure in code. To recount:

```sh
grep '^group = ' catalog/features.toml | sort | uniq -c
grep -c '^\[\[feature\]\]' catalog/features.toml
```

| Group | Rows |
| --- | ---: |
| finder | 20 |
| windows | 26 |
| dock | 8 |
| apps | 11 |
| keyboard | 13 |
| screen-capture | 5 |
| screenshots | 7 |
| audio | 11 |
| clipboard | 3 |
| utilities | 5 |
| pointer | 7 |
| menu-bar | 3 |
| notifications | 5 |
| sharing | 4 |
| files | 5 |
| toggles | 12 |
| apple-apps | 5 |
| system | 9 |
| finder-menu | 62 |
| services | 33 |
| shortcuts | 42 |
| Total | 296 |
