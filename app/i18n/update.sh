#!/bin/sh
# Updates the translation files from the sources (README.md): every app/i18n/fcq_*.ts, plus a new
# fcq_<language>.ts for each language named (`app/i18n/update.sh de pt_BR`).
cd "$(dirname "$0")/../.." || exit 1
LUPDATE=${LUPDATE:-$(command -v lupdate6 || echo lupdate)}
# The Settings window's texts live in core's settings table; the app shows them translated.
mkdir -p target/i18n
cargo run -q -p fcq-core --example i18n_strings > target/i18n/settings.cpp || exit 1
sources="app/qml app/cpp app/src/*.rs target/i18n/settings.cpp"
# Rust's translate_n (app/src/qapp.rs) takes its count where C++'s translate does.
options="-no-obsolete -tr-function-alias translate+=translate_n"
# Rust read as C++ makes lupdate complain about lifetimes and closures: not shown.
quiet() { "$@" 2>&1 | grep -v ' C++ '; }
# English needs only its plural forms, and no translator needs to see where they are.
quiet $LUPDATE $options -locations none -pluralonly -target-language en $sources -ts app/i18n/fcq_en.ts
others=$(ls app/i18n/fcq_*.ts | grep -v '/fcq_en\.ts$')
for language in "$@"; do others="$others app/i18n/fcq_$language.ts"; done
[ -z "$others" ] || quiet $LUPDATE $options -locations relative $sources -ts $others
