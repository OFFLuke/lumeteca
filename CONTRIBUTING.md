# Contributing to Almond Camera Roll

Reports and ideas belong in the [issues](https://github.com/OFFLuke/almond-camera-roll/issues). For a large change, open one before writing code.

1. Fork the repository and create a branch, for example `fix/video-date`.
2. Keep the change small, and add a test when you change the engine in `src-tauri`.
3. Run `npm run check` and, in `src-tauri`, `cargo test --lib`.
4. If you change dependencies, run `npm run licenses`. Only MIT-compatible licences are accepted, so no GPL or AGPL.
5. Open the pull request, explaining what changes and how you tested it.

The code comments are in Italian. Issues and pull requests are welcome in English or Italian.

## Translations

The Italian text in the code is the key: `tr("Nuovo album")` looks it up in `src/lib/i18n/locales/`. What follows a `|` in a key only tells apart equal Italian texts and is never shown.

- To fix a translation, edit the file of that language.
- To add a text, write it with `tr()` or `plural()` and add it to every file in `locales`. Fixed messages from the Rust side also go in `scripts/rust-messages.json`.
- To add a language, copy `en.ts`, then register the language in `src/lib/i18n/index.ts`, `search-words.ts` and `places.ts`, in `LOCKED_TEXTS` in `src-tauri/src/web.rs` and in the installer languages in `src-tauri/tauri.conf.json`.

`npm run check` reports missing, unused or incomplete translations.

## Project rules

- Original files are never modified.
- No private photos, names or personal paths in code, tests or issues.
- No data leaves the PC without an explicit choice by the person using the app.
- Icons, names and artwork must be original: do not copy assets from Apple or other apps.

By submitting a contribution you agree to release it under the [MIT licence](LICENSE).
