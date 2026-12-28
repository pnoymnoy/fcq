#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("fcq/qapp.h");
        type QApplication;

        #[cxx_name = "fcq_new_application"]
        fn new_application(args: &Vec<String>, id: &str, app_id: &str, display_name: &str, version: &str) -> UniquePtr<QApplication>;

        #[cxx_name = "fcq_single_instance"]
        fn single_instance(app: Pin<&mut QApplication>, dir: &str) -> i32;

        #[cxx_name = "fcq_exec"]
        fn exec(app: Pin<&mut QApplication>) -> i32;

        #[cxx_name = "fcq_set_proxy"]
        fn set_proxy(mode: &str, host: &str, port: u16, user: &str, password: &str);

        #[cxx_name = "fcq_apply_look"]
        fn apply_look(colors: &str, point_size: f64, cache: &str);

        #[cxx_name = "fcq_has_theme_icon"]
        fn has_theme_icon(name: &str) -> bool;

        #[cxx_name = "fcq_own_icons"]
        fn own_icons() -> bool;

        #[cxx_name = "fcq_tint_icon"]
        fn tint_icon(name: &str) -> bool;

        #[cxx_name = "fcq_spell_supported"]
        fn spell_supported() -> bool;

        #[cxx_name = "fcq_tool_tip_delay"]
        fn tool_tip_delay() -> i32;

        #[cxx_name = "fcq_open_window"]
        unsafe fn open_window(popup: *mut QObject);

        #[cxx_name = "fcq_ms_since_wheel"]
        fn ms_since_wheel() -> i64;

        include!("fcq/idle.h");
        #[cxx_name = "fcq_idle_supported"]
        fn idle_supported() -> bool;

        #[cxx_name = "fcq_set_clipboard"]
        fn set_clipboard(text: &str);

        #[cxx_name = "fcq_clipboard_text"]
        fn clipboard_text() -> String;

        #[cxx_name = "fcq_translate"]
        fn translate(context: &str, text: &str, n: i32) -> String;

        #[cxx_name = "fcq_theme_color"]
        fn theme_color(role: &str) -> String;

        #[cxx_name = "fcq_free_space"]
        fn free_space(path: &str) -> u64;

        #[cxx_name = "fcq_clock"]
        fn clock(secs: i64, mode: &str) -> String;
    }

    unsafe extern "C++" {
        include!("fcq/netcache.h");
        include!("cxx-qt-lib/qqmlengine.h");
        type QQmlEngine = cxx_qt_lib::QQmlEngine;
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;

        #[cxx_name = "fcq_install_network_cache"]
        fn install_network_cache(engine: Pin<&mut QQmlEngine>, dir: &str, max_bytes: i64);

        #[cxx_name = "fcq_allow_preview"]
        fn allow_preview(url: &str);

        #[cxx_name = "fcq_export_image"]
        fn export_image(url: &str, download: bool) -> QByteArray;
    }

    #[cfg(feature = "dev")]
    unsafe extern "C++" {
        include!("fcq/dev.h");

        #[cxx_name = "fcq_grab_window"]
        fn grab_window(path: &str) -> bool;

        #[cxx_name = "fcq_count_frames"]
        fn count_frames();
        #[cxx_name = "fcq_frames"]
        fn frames() -> u64;

        #[cxx_name = "fcq_send_key"]
        fn send_key(key: i32, modifiers: i32);
        #[cxx_name = "fcq_dev_mouse"]
        fn dev_mouse(what: i32, x: f64, y: f64);
    }

    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        type Clipboard = super::ClipboardRust;

        #[qinvokable]
        fn set_text(self: &Self, text: &QString);
        #[qinvokable]
        fn text(self: &Self) -> QString;
    }

    #[auto_cxx_name]
    unsafe extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qml_singleton]
        #[qproperty(bool, dev, READ, CONSTANT)]
        #[qproperty(bool, own_icons, cxx_name = "ownIcons", READ, CONSTANT)]
        type Desktop = super::DesktopRust;

        #[qinvokable]
        fn has_icon(self: &Self, name: &QString) -> bool;
        #[qinvokable]
        fn tint_icon(self: &Self, name: &QString) -> bool;
        /// Styles draw theme icons in the palette's colors, but not icons from a file.
        #[qinvokable]
        fn own_icon(self: &Self, name: &QString, color: &QString) -> QString;
        /// Windows paths too, which "file://" + path breaks.
        #[qinvokable]
        fn file_url(self: &Self, path: &QString) -> QString;
        #[qinvokable]
        fn local_path(self: &Self, url: &QString) -> QString;
        /// Labels are English, for `qsTranslate("Settings", label)`.
        #[qinvokable]
        fn statuses(self: &Self) -> QString;
        #[qinvokable]
        fn ms_since_wheel(self: &Self) -> f64;
        #[qinvokable]
        fn idle_supported(self: &Self) -> bool;
        #[qinvokable]
        fn spell_supported(self: &Self) -> bool;
        #[qinvokable]
        fn tool_tip_delay(self: &Self) -> i32;
        #[qinvokable]
        unsafe fn open_window(self: &Self, popup: *mut QObject);
        #[qinvokable]
        fn roles(self: &Self, list: &QString) -> QStringList;
        #[qinvokable]
        fn homepage(self: &Self) -> QString;
        #[qinvokable]
        fn licenses(self: &Self) -> QString;
        #[qinvokable]
        fn gender_color(self: &Self, gender: &QString, background: &QString) -> QString;
        #[qinvokable]
        fn theme_color(self: &Self, role: &QString) -> QString;
        /// Plans, folders and statuses are JSON (`logmove.rs`). `bring_start`: "ask" (first-start
        /// question due), "run" (a Settings plan waits, `bring_run("")` runs it) or "".
        #[qinvokable]
        fn bring_start(self: &Self) -> QString;
        #[qinvokable]
        fn log_place(self: &Self) -> QString;
        #[qinvokable]
        fn store_problem(self: &Self) -> QString;
        #[qinvokable]
        fn bring_sources(self: &Self) -> QString;
        #[qinvokable]
        fn bring_survey(self: &Self, path: &QString) -> QString;
        #[qinvokable]
        fn bring_counts(self: &Self, path: &QString) -> QString;
        #[qinvokable]
        fn bring_estimate(self: &Self, path: &QString);
        #[qinvokable]
        fn bring_estimate_cancel(self: &Self);
        #[qinvokable]
        fn bring_estimate_status(self: &Self) -> QString;
        #[qinvokable]
        fn bring_run(self: &Self, plan: &QString);
        #[qinvokable]
        fn bring_status(self: &Self) -> QString;
        #[qinvokable]
        fn bring_cancel(self: &Self);
        #[qinvokable]
        fn bring_decline(self: &Self);
        #[qinvokable]
        fn bring_defer(self: &Self, plan: &QString);
        #[qinvokable]
        fn free_space(self: &Self, path: &QString) -> f64;
        #[qinvokable]
        fn downloads_dir(self: &Self) -> QString;
        #[qinvokable]
        fn human_size(self: &Self, bytes: f64) -> QString;
        #[qinvokable]
        fn store_size(self: &Self) -> f64;
        #[qinvokable]
        fn readable(self: &Self, color: &QString, background: &QString, other: &QString) -> QString;
    }
}

/// lupdate reads these calls from the Rust sources like C++'s `QCoreApplication::translate(context,
/// text)`: keep both arguments string literals.
pub fn translate(context: &str, text: &str) -> String {
    ffi::translate(context, text, -1)
}

/// `_comment` is there for lupdate, which takes a call's fourth argument as the count.
pub fn translate_n(context: &str, text: &str, _comment: &str, n: i32) -> String {
    ffi::translate(context, text, n)
}

pub fn args(text: &str, args: &[&str]) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let n = rest[i + 1..].bytes().next().filter(u8::is_ascii_digit).map(|d| (d - b'0') as usize);
        match n.and_then(|n| args.get(n.wrapping_sub(1))) {
            Some(arg) => (out.push_str(arg), rest = &rest[i + 2..]),
            None => (out.push('%'), rest = &rest[i + 1..]),
        };
    }
    out + rest
}

#[cfg(test)]
mod tests {
    #[test]
    fn args() {
        assert_eq!(super::args("Saved %1 to %2.", &["a%2", "b"]), "Saved a%2 to b.");
        assert_eq!(super::args("%2 %1 100% %3", &["x", "y"]), "y x 100% %3");
    }
}

#[derive(Default)]
pub struct ClipboardRust;

pub struct DesktopRust {
    dev: bool,
    own_icons: bool,
}

impl Default for DesktopRust {
    fn default() -> Self {
        Self { dev: cfg!(feature = "dev"), own_icons: ffi::own_icons() }
    }
}

impl ffi::Desktop {
    fn bring_start(&self) -> cxx_qt_lib::QString {
        cxx_qt_lib::QString::from(crate::logmove::start_kind().as_str())
    }

    fn log_place(&self) -> cxx_qt_lib::QString {
        cxx_qt_lib::QString::from(crate::logmove::place_json().as_str())
    }

    fn store_problem(&self) -> cxx_qt_lib::QString {
        cxx_qt_lib::QString::from(crate::logmove::store_problem().as_str())
    }

    fn bring_sources(&self) -> cxx_qt_lib::QString {
        cxx_qt_lib::QString::from(crate::logmove::sources_json().as_str())
    }

    fn bring_survey(&self, path: &cxx_qt_lib::QString) -> cxx_qt_lib::QString {
        cxx_qt_lib::QString::from(crate::logmove::survey_json(&path.to_string()).as_str())
    }

    fn bring_counts(&self, path: &cxx_qt_lib::QString) -> cxx_qt_lib::QString {
        cxx_qt_lib::QString::from(crate::logmove::counts_json(&path.to_string()).as_str())
    }

    fn bring_estimate(&self, path: &cxx_qt_lib::QString) {
        crate::logmove::estimate(&path.to_string());
    }

    fn bring_estimate_cancel(&self) {
        crate::logmove::estimate_cancel();
    }

    fn bring_estimate_status(&self) -> cxx_qt_lib::QString {
        cxx_qt_lib::QString::from(crate::logmove::estimate_json().as_str())
    }

    fn bring_run(&self, plan: &cxx_qt_lib::QString) {
        crate::logmove::run(&plan.to_string());
    }

    fn bring_status(&self) -> cxx_qt_lib::QString {
        cxx_qt_lib::QString::from(crate::logmove::status().as_str())
    }

    fn bring_cancel(&self) {
        crate::logmove::cancel();
    }

    fn bring_decline(&self) {
        crate::logmove::decline();
    }

    fn bring_defer(&self, plan: &cxx_qt_lib::QString) {
        crate::logmove::defer(&plan.to_string());
    }

    fn free_space(&self, path: &cxx_qt_lib::QString) -> f64 {
        crate::logmove::free_space(&path.to_string())
    }

    fn human_size(&self, bytes: f64) -> cxx_qt_lib::QString {
        cxx_qt_lib::QString::from(crate::logview::human_size(bytes as u64).as_str())
    }

    fn store_size(&self) -> f64 {
        let db = fcq_core::logdb::db_path();
        let size = |p: &std::path::Path| std::fs::metadata(p).map_or(0, |m| m.len());
        (size(&db) + size(&db.with_extension("sqlite3-wal"))) as f64
    }

    fn downloads_dir(&self) -> cxx_qt_lib::QString {
        cxx_qt_lib::QString::from(fcq_core::settings::downloads_dir().to_string_lossy().as_ref())
    }

    fn roles(&self, list: &cxx_qt_lib::QString) -> cxx_qt_lib::QStringList {
        let roles: &[&str] = match list.to_string().as_str() {
            "messages" => &crate::client::MESSAGE_ROLES,
            "members" => &crate::client::MEMBER_ROLES,
            "conversations" => &crate::client::CONVERSATION_ROLES,
            "channels" => &crate::client::CHANNEL_ROLES,
            "friends" => &crate::client::FRIEND_ROLES,
            "logConversations" => &crate::logview::CONVERSATION_ROLES,
            _ => &crate::logview::DAY_ROLES,
        };
        roles.iter().map(|r| cxx_qt_lib::QString::from(*r)).collect()
    }

    fn has_icon(&self, name: &cxx_qt_lib::QString) -> bool {
        ffi::has_theme_icon(&name.to_string())
    }

    fn tint_icon(&self, name: &cxx_qt_lib::QString) -> bool {
        ffi::tint_icon(&name.to_string())
    }

    fn own_icon(&self, name: &cxx_qt_lib::QString, color: &cxx_qt_lib::QString) -> cxx_qt_lib::QString {
        let Some(svg) = own_svg(&name.to_string()) else { return cxx_qt_lib::QString::default() };
        let color = color.to_string();
        if !color.starts_with('#') || !color[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
            return cxx_qt_lib::QString::default();
        }
        // A file, not a data: URL: the KDE style draws button icons with Kirigami.Icon, which
        // doesn't load those. Written once a run: bindings ask for the same few icons over and
        // over.
        static WRITTEN: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<std::path::PathBuf>>> = std::sync::OnceLock::new();
        let file = fcq_core::settings::cache_dir().join("icons").join(format!("{name}-{}.svg", &color[1..]));
        use crate::client::Locked;
        if WRITTEN.get_or_init(Default::default).locked().insert(file.clone()) || !file.is_file() {
            let content = square(svg).replace("<path ", &format!("<path fill=\"{color}\" "));
            if std::fs::read_to_string(&file).ok().as_deref() != Some(content.as_str()) {
                let _ = file.parent().map(std::fs::create_dir_all);
                let _ = std::fs::write(&file, content);
            }
        }
        self.file_url(&cxx_qt_lib::QString::from(file.to_string_lossy().as_ref()))
    }

    fn file_url(&self, path: &cxx_qt_lib::QString) -> cxx_qt_lib::QString {
        reqwest::Url::from_file_path(path.to_string()).map_or_else(|_| cxx_qt_lib::QString::default(), |u| cxx_qt_lib::QString::from(u.as_str().replace('\'', "%27").as_str()))
    }

    fn local_path(&self, url: &cxx_qt_lib::QString) -> cxx_qt_lib::QString {
        let path = reqwest::Url::parse(&url.to_string()).ok().filter(|u| u.scheme() == "file").and_then(|u| u.to_file_path().ok());
        path.map_or_else(cxx_qt_lib::QString::default, |p| cxx_qt_lib::QString::from(p.to_string_lossy().as_ref()))
    }

    fn statuses(&self) -> cxx_qt_lib::QString {
        let rows: Vec<_> = fcq_core::state::STATUSES.iter().map(|s| serde_json::json!({ "name": s.0, "label": s.1, "icon": s.2, "settable": s.3 })).collect();
        cxx_qt_lib::QString::from(serde_json::Value::from(rows).to_string().as_str())
    }

    fn ms_since_wheel(&self) -> f64 {
        ffi::ms_since_wheel() as f64
    }

    fn idle_supported(&self) -> bool {
        ffi::idle_supported()
    }

    fn spell_supported(&self) -> bool {
        ffi::spell_supported()
    }

    fn tool_tip_delay(&self) -> i32 {
        ffi::tool_tip_delay()
    }

    unsafe fn open_window(&self, popup: *mut cxx_qt::QObject) {
        // SAFETY: a live QML dialog's (AppDialog, Prompt), on the GUI thread.
        unsafe { ffi::open_window(popup) }
    }

    fn homepage(&self) -> cxx_qt_lib::QString {
        cxx_qt_lib::QString::from(fcq_core::branding::HOMEPAGE)
    }
    fn licenses(&self) -> cxx_qt_lib::QString {
        let dir = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.join("licenses"))).filter(|d| d.is_dir());
        let url = dir.and_then(|d| reqwest::Url::from_directory_path(d).ok()).map(|u| String::from(u).replace('\'', "%27")).unwrap_or_default();
        cxx_qt_lib::QString::from(url.as_str())
    }
    fn gender_color(&self, gender: &cxx_qt_lib::QString, background: &cxx_qt_lib::QString) -> cxx_qt_lib::QString {
        let bg = u32::from_str_radix(background.to_string().trim_start_matches('#'), 16).unwrap_or(0xffffff);
        cxx_qt_lib::QString::from(crate::client::gender_color(&gender.to_string(), bg).as_str())
    }
    fn theme_color(&self, role: &cxx_qt_lib::QString) -> cxx_qt_lib::QString {
        cxx_qt_lib::QString::from(ffi::theme_color(&role.to_string()).as_str())
    }
    fn readable(&self, color: &cxx_qt_lib::QString, background: &cxx_qt_lib::QString, other: &cxx_qt_lib::QString) -> cxx_qt_lib::QString {
        let rgb = |s: &cxx_qt_lib::QString| { let t = s.to_string(); let h = t.trim_start_matches('#'); u32::from_str_radix(&h[h.len().saturating_sub(6)..], 16).ok() };
        let (Some(c), Some(a), Some(b)) = (rgb(color), rgb(background), rgb(other)) else { return color.clone() };
        let shown = fcq_core::bbcode::readable(fcq_core::bbcode::readable(c, a), b);
        cxx_qt_lib::QString::from(format!("#{shown:06x}").as_str())
    }
}

/// Breeze's glyphs take about 65% of the icon (measured in the toolbar), Font Awesome's fill
/// theirs.
fn square(svg: &str) -> String {
    let Some((w, h)) = svg.split("viewBox=\"0 0 ").nth(1).and_then(|r| {
        let mut n = r.split(['"', ' ']).map(|v| v.parse::<f64>().ok());
        Some((n.next()??, n.next()??))
    }) else {
        return svg.to_string();
    };
    let size = w.max(h) / 0.65;
    svg.replacen(&format!("viewBox=\"0 0 {w} {h}\""), &format!("viewBox=\"{} {} {size} {size}\"", (w - size) / 2.0, (h - size) / 2.0), 1)
}

impl ffi::Clipboard {
    fn set_text(&self, text: &cxx_qt_lib::QString) {
        ffi::set_clipboard(&text.to_string());
    }

    fn text(&self) -> cxx_qt_lib::QString {
        cxx_qt_lib::QString::from(ffi::clipboard_text().as_str())
    }
}

pub(crate) fn own_svg(name: &str) -> Option<&'static str> {
    Some(match name {
        "user" => include_str!("../icons/user.svg"),
        "circle-user" => include_str!("../icons/circle-user.svg"),
        "face-smile" => include_str!("../icons/face-smile.svg"),
        "hashtag" => include_str!("../icons/hashtag.svg"),
        "eye" => include_str!("../icons/eye.svg"),
        "eye-slash" => include_str!("../icons/eye-slash.svg"),
        "thumbs-down" => include_str!("../icons/thumbs-down.svg"),
        "gear" => include_str!("../icons/gear.svg"),
        "clock" => include_str!("../icons/clock.svg"),
        "circle-minus" => include_str!("../icons/circle-minus.svg"),
        "circle" => include_str!("../icons/circle.svg"),
        "user-slash" => include_str!("../icons/user-slash.svg"),
        "crown" => include_str!("../icons/crown.svg"),
        "comment" => include_str!("../icons/comment.svg"),
        "note-sticky" => include_str!("../icons/note-sticky.svg"),
        "rectangle-ad" => include_str!("../icons/rectangle-ad.svg"),
        "right-to-bracket" => include_str!("../icons/right-to-bracket.svg"),
        "arrow-down-wide-short" => include_str!("../icons/arrow-down-wide-short.svg"),
        "gem" => include_str!("../icons/gem.svg"),
        "key" => include_str!("../icons/key.svg"),
        "star" => include_str!("../icons/star.svg"),
        "shield-halved" => include_str!("../icons/shield-halved.svg"),
        "reply" => include_str!("../icons/reply.svg"),
        "pencil" => include_str!("../icons/pencil.svg"),
        "thumbtack" => include_str!("../icons/thumbtack.svg"),
        _ => return None,
    })
}
