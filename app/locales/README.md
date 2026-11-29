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
- `nl.json` (Dutch) and `de.json` (German) are complete: copy one, keep the left side,
  translate the right side.

**Try a language without building CTnext:** put the file as `<code>.json` (e.g. `fr.json`) in
`~/Library/Application Support/CTnext/locales/`, choose it in Settings and restart CTnext.
`CTNEXT_LANG=fr` when starting CTnext also picks it, for a quick look.

**Ship it with CTnext:** add the file here and one line to `BUILT_IN` in `src/i18n.rs`.
The test `every_text_is_translated` then checks that your file covers every text and
that the placeholders match. The plug-ins that come with CTnext have their own texts:
`translations` in each `plugins/*/plugin.json`, and the few words they put on keys (`tr`
in their source). The Lightroom menu item is in `lightroom/CTnext.lrplugin/`.
