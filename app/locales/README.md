# Translations

CTnext is written in English; every text you see goes through `t!("…")` (see `src/i18n.rs`).
A translation is one JSON file that maps the English text to the translated one:

```json
{
  "_language": "Deutsch",
  "Settings…": "Einstellungen…",
  "Saved {n} profiles": "{n} Profile gespeichert"
}
```

- `_language` is the language's own name, shown in Settings → General → Language.
- Words in braces (`{n}`, `{name}`) are filled in by CTnext: keep them, in any order.
- A text without a translation is shown in English.
- `nl.json` (Dutch) is complete: copy it, keep the left side, translate the right side.

**Try a language without building CTnext:** put the file as `<code>.json` (e.g. `de.json`) in
`~/Library/Application Support/CTnext/locales/`, choose it in Settings and restart CTnext.
`CTNEXT_LANG=de` when starting CTnext also picks it, for a quick look.

**Ship it with CTnext:** add the file here and one line to `BUILT_IN` in `src/i18n.rs`.
The test `every_text_is_translated` checks that `nl.json` covers every text and that the
placeholders match; do the same check for your file by adding it there.
