//! Look-alike Unicode letters (math bold, fullwidth, circled...) shown as plain letters. Display
//! only (copying does the original).

use std::borrow::Cow;
use unicode_normalization::UnicodeNormalization;

const SMALL_CAPS: &str = "ᴀʙᴄᴅᴇꜰɢʜɪᴊᴋʟᴍɴᴏᴘꞯʀꜱᴛᴜᴠᴡʏᴢ";
const SMALL_CAPS_PLAIN: &str = "abcdefghijklmnopqrstuvwxyz";
const LETTERLIKE: &str = "ℂℊℋℌℍℎℐℑℒℓℕℙℚℛℜℝℤℨℬℭℯℰℱℳℴ";

fn plain_char(c: char) -> Option<String> {
    if let Some(i) = SMALL_CAPS.chars().position(|s| s == c) {
        return SMALL_CAPS_PLAIN.chars().nth(i).map(String::from);
    }
    let ascii = match c as u32 {
        0x1D400..=0x1D7FF => false,
        0x2100..=0x214F if LETTERLIKE.contains(c) => true,
        0xFF01..=0xFF5E | 0x2460..=0x24FF | 0x1F100..=0x1F1FF => true,
        0x2B0..=0x2B8 | 0x2E0..=0x2E4 | 0x1D2C..=0x1D6A | 0x1D78 | 0x1D9B..=0x1DBF | 0x2070..=0x209F => {
            let s: String = c.nfkc().collect();
            return s.chars().all(|c| c.is_ascii_alphabetic()).then_some(s);
        }
        _ => return None,
    };
    let s: String = c.nfkc().collect();
    (s != c.to_string() && (!ascii || s.is_ascii())).then_some(s)
}

pub fn plain(text: &str) -> Cow<'_, str> {
    if text.chars().all(|c| (c as u32) < 0x2B0) {
        return Cow::Borrowed(text);
    }
    let mut changed = false;
    let out: String = text
        .chars()
        .map(|c| match plain_char(c) {
            Some(s) => {
                changed = true;
                s
            }
            None => c.to_string(),
        })
        .collect();
    if changed { Cow::Owned(out) } else { Cow::Borrowed(text) }
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn look_alikes_become_plain() {
        for (fancy, plain_text) in [
            ("𝐇𝐞𝐥𝐥𝐨 𝟏𝟐𝟑", "Hello 123"),
            ("𝓗𝓮𝓵𝓵𝓸 𝔉𝔯𝔞𝔨𝔱𝔲𝔯 𝕯𝖔𝖚𝖇𝖑𝖊 𝖲𝖺𝗇𝗌 𝙼𝚘𝚗𝚘", "Hello Fraktur Double Sans Mono"),
            ("ℬℰℱℋℐℒℳℛℭℌℑℜℨℂℕℙℚℝℤℯℊℴℎ", "BEFHILMRCHIRZCNPQRZegoh"),
            ("Ｈｅｌｌｏ！", "Hello!"),
            ("Ⓗⓔⓛⓛⓞ ⑩ ⒜ ⑴", "Hello 10 (a) (1)"),
            ("🄷🅂 🄰", "HS A"),
            ("ʜᴇʟʟᴏ ꜱᴍᴀʟʟ ᴄᴀᴘꜱ", "hello small caps"),
            ("ᵗⁱⁿʸ ˢᵘᵖᵉʳ ₐ", "tiny super a"),
        ] {
            assert_eq!(plain(fancy), plain_text);
        }
    }

    #[test]
    fn everything_else_stays() {
        for s in ["plain", "café naïve Åse", "Привет", "日本語", "😀 🇩🇪 ™ ℃ №", "x² x⁴ ½ ‼", "ǫ ñ ß"] {
            assert!(matches!(plain(s), std::borrow::Cow::Borrowed(_)), "{s}");
        }
    }
}
