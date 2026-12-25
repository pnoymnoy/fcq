//! Prints Settings' texts and status labels as C++ for lupdate (`app/i18n/update.sh`).
use fcq_core::{settings::{Kind, PAGES, SCHEMA}, state::STATUSES};

fn main() {
    let mut texts: Vec<&str> = PAGES.to_vec();
    for e in SCHEMA {
        texts.extend([e.label, e.description]);
        match e.kind {
            Kind::Choice { options } => texts.extend(options.iter().map(|o| o.1)),
            Kind::Text { hint } | Kind::Words { hint } => texts.push(hint),
            _ => {}
        }
    }
    texts.extend(STATUSES.iter().map(|s| s.1));
    for t in texts.into_iter().filter(|t| !t.is_empty()) {
        println!("QT_TRANSLATE_NOOP(\"Settings\", {t:?});");
    }
}
