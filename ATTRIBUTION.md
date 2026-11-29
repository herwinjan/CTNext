# Attribution

Everything in this repository is our own work, except what is listed here. Record every
third-party asset or fixture in the same change that adds it (AGENTS.md, rule 22).

## Shipped in the app

| What | Where | Source | Licence |
|---|---|---|---|
| Line icons (152 SVGs) | `app/assets/tabler/` | [Tabler Icons](https://tabler.io/icons) 3.24.0, © Paweł Kuna | MIT (`app/assets/tabler/LICENSE`) |
| Fonts for key pictures (fallback) | built into egui | egui's default fonts (Ubuntu, Hack, Noto Emoji, emoji-icon-font) | OFL-1.1, Ubuntu-font-1.0, MIT, Apache-2.0 (via the `epaint_default_fonts` crate) |

Key pictures prefer the system font Arial from macOS; it is read from the system, not shipped.

## Dependencies

Rust crates are listed in `app/Cargo.lock`; `app/check_licenses.py` checks each licence against
`app/licenses.txt` on every `app/test.sh` run.

## Test data

| What | Where | Source |
|---|---|---|
| Example profile in the Loupedeck profile format | `app/data/example-profile.json` | Made up for the tests: our own page names and arrangement, in the format of a profile a person exports from the Loupedeck software. Nobody's settings, nothing shipped by that software. |
