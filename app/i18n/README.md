# Translations

The app uses Qt's translation system. Texts are written in English in the sources: `qsTr()` in
QML, `tr()` in C++, `translate()` / `translate_n()` (`app/src/qapp.rs`) in Rust; the Settings
window's texts come from core's settings table (`core/src/settings.rs`, listed for the tools by
`core/examples/i18n_strings.rs`).

At start the app loads the translation for the first of the system's languages it has one for,
else English. The build compiles every `fcq_<language>.ts` here with Qt's `lrelease` into the
binary; nothing needs installing.

`fcq_en.ts` holds only English plural forms (`%n message(s)` → `%n message` / `%n messages`).

## Adding a language

1. `app/i18n/update.sh <language>` (a code as in `de`, `pt_BR`) creates `fcq_<language>.ts` with
   every text. It needs Qt's `lupdate` (`lupdate6`, or set `LUPDATE`).
2. Translate it with Qt Linguist (`linguist6 app/i18n/fcq_de.ts`) or any `.ts` editor. Keep
   `%1`, `%2`… and `%n` (the number) in the translation; BBCode and HTML tags stay as they are.
3. Build and run with the language set, e.g. `LANGUAGE=de cargo run -p fcq`.

## After changing texts

Run `app/i18n/update.sh` to bring every `.ts` file up to date with the sources. Texts that are new
or changed show as unfinished; fill in plural forms for new `%n` texts in `fcq_en.ts` too.
