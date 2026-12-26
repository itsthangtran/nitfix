# Feature catalog

`features.toml` holds one `[[feature]]` row per feature. `crates/nitfix-core/build.rs` turns the rows into `FeatureId` and `CATALOG`, in this order.

| Key | Value |
| --- | --- |
| `id` | Unique kebab slug. The PascalCase form is the Rust variant and must also be unique. |
| `group` | `fixes`, `screen-capture`, `menu-bar` or `finder-menu`. |
| `title` | Short sentence-case name. |
| `detail` | What a person gets, in one or two plain sentences. |
| `kind` | `behavior`, `action` or `finder-item`. |
| `needs` | Optional: `accessibility`, `screen-recording`, `automation`. |
| `lane` | `vm`, or `hardware` when a macOS VM lacks the device. |
| `recommended` | Optional: `true` for a fix that the first screen selects. |

A new row must fix something that bothers people every day, work without setup, and not repeat what macOS does. When a row is not used, delete it.
