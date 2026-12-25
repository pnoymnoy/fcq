use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let dev = std::env::var_os("CARGO_FEATURE_DEV").is_some();
    println!("cargo::rerun-if-changed=qml");
    let mut files: Vec<_> = std::fs::read_dir("qml")
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|f| f.ends_with(".qml") && f != "Colors.qml" && !f.starts_with("tst_") && (dev || !f.starts_with("Dev")))
        .collect();
    files.sort();
    let module = files.iter().fold(QmlModule::new("fcq"), |m, f| m.qml_file(format!("qml/{f}"))).qml_file(QmlFile::from("qml/Colors.qml").singleton(true));
    let mut theme: Vec<String> = ["16", "22"]
        .iter()
        .flat_map(|s| std::fs::read_dir(format!("icons/fcq/{s}")).unwrap().filter_map(move |e| Some(format!("icons/fcq/{s}/{}", e.ok()?.file_name().to_str()?))))
        .chain(["icons/fcq/index.theme".to_string()])
        .collect();
    theme.sort();
    let builder = CxxQtBuilder::new_qml_module(module)
        .qt_module("Gui")
        .qt_module("Quick")
        .qt_module("Widgets")
        .qt_module("QuickControls2")
        .qt_module("Network")
        .qrc_resources(["images/spacer.png", "sounds/attention.mp3", "sounds/login.mp3", "sounds/logout.mp3", "sounds/modalert.mp3", "sounds/newnote.mp3", "colors/dark.colors", "colors/light.colors", "colors/blue.colors", "fonts/fcq-blank.ttf", "fonts/fcq-square.ttf", "qt-dbus-signals.json"])
        .qrc(translations())
        .qrc_resources([16, 22, 32, 48, 64, 256].map(|s| format!("icons/fcq-{s}.png")).into_iter().chain(["icons/fcq-small-32.png", "icons/fcq-small-44.png", "icons/logo-256.png"].map(String::from)).collect::<Vec<_>>())
        .include_dir("cpp/")
        .cpp_files(["cpp/qapp.cpp", "cpp/netcache.cpp", "cpp/eicon.cpp", "cpp/eicon.h", "cpp/inputformat.cpp", "cpp/inputformat.h", "cpp/spell.cpp", "cpp/spell.h", "cpp/tray.cpp", "cpp/tray.h", "cpp/idle.cpp", "cpp/idle.h"])
        .files(["src/rows.rs", "src/client.rs", "src/qapp.rs", "src/logview.rs"]);
    let builder = if dev { builder.cpp_files(["cpp/dev.cpp", "cpp/dev.h"]) } else { builder };
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let builder = if os != "windows" && os != "macos" { builder.qt_module("DBus").qrc_resources(theme) } else { builder };
    let linux = os == "linux";
    if linux {
        println!("cargo::rustc-link-lib=hunspell-1.7");
        // Quiets FFmpeg's per-file stream dumps.
        println!("cargo::rustc-link-lib=avutil");
    }
    let protocols = if linux { Some(idle_protocol()) } else { None };
    // MSVC reads sources in the system code page unless told: qmlcachegen's UTF-8 strings came out
    // wrong.
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc");
    // Version info only together with the icon: without one Windows 11 shows notifications without
    // their image.
    println!("cargo::rerun-if-changed=icons");
    #[cfg(windows)]
    if os == "windows" && std::path::Path::new("icons/fcq.ico").exists() {
        version_info();
    }
    // SAFETY: flags, defines and an include path only. GCC 16 warns inside Qt's own headers on every file.
    unsafe {
        builder.cc_builder(move |cc| {
            cc.flag_if_supported("-Wno-sfinae-incomplete");
            if msvc {
                cc.flag("/utf-8");
            }
            if dev {
                cc.define("FCQ_DEV", None);
            }
            if let Some(dir) = &protocols {
                cc.define("FCQ_IDLE_LINUX", None).include(dir);
            }
        })
    }
    .build();
}

fn idle_protocol() -> PathBuf {
    let var = |pkg: &str, name: &str| {
        let o = Command::new("pkg-config").args([&format!("--variable={name}"), pkg]).output().expect("pkg-config");
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    };
    let xml = PathBuf::from(var("wayland-protocols", "pkgdatadir")).join("staging/ext-idle-notify/ext-idle-notify-v1.xml");
    let scanner = var("wayland-scanner", "wayland_scanner");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("wayland");
    std::fs::create_dir_all(&out).unwrap();
    for (mode, file) in [("client-header", "ext-idle-notify-v1-client-protocol.h"), ("private-code", "ext-idle-notify-v1-protocol.c")] {
        let ok = Command::new(&scanner).args([mode]).arg(&xml).arg(out.join(file)).status().is_ok_and(|s| s.success());
        assert!(ok, "wayland-scanner {mode} {}", xml.display());
    }
    cc::Build::new().file(out.join("ext-idle-notify-v1-protocol.c")).compile("fcq-idle-protocol");
    for lib in ["wayland-client", "Xss", "X11"] {
        println!("cargo::rustc-link-lib={lib}");
    }
    out
}

/// Windows: the icon (IDI_ICON1, Qt's default window icon) and version info (its description is the
/// app's name).
#[cfg(windows)]
fn version_info() {
    println!("cargo::rerun-if-changed=../core/src/branding.rs");
    let branding = std::fs::read_to_string("../core/src/branding.rs").unwrap();
    let name = branding.split("DISPLAY_NAME: &str = \"").nth(1).and_then(|s| s.split('"').next()).expect("branding::DISPLAY_NAME");
    let version = env!("CARGO_PKG_VERSION");
    let numbers = version.split(['.', '-']).take(3).chain(["0"]).collect::<Vec<_>>().join(",");
    let icon = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("icons/fcq.ico");
    let rc = format!(
        "IDI_ICON1 ICON \"{}\"\n1 VERSIONINFO\nFILEVERSION {numbers}\nPRODUCTVERSION {numbers}\nBEGIN\n BLOCK \"StringFileInfo\"\n BEGIN\n  BLOCK \"040904B0\"\n  BEGIN\n   \
         VALUE \"FileDescription\", \"{name}\"\n   VALUE \"ProductName\", \"{name}\"\n   VALUE \"FileVersion\", \"{version}\"\n   \
         VALUE \"ProductVersion\", \"{version}\"\n   VALUE \"OriginalFilename\", \"{}.exe\"\n  END\n END\n BLOCK \"VarFileInfo\"\n BEGIN\n  \
         VALUE \"Translation\", 0x409, 1200\n END\nEND\n",
        icon.display().to_string().replace('\\', "/"),
        env!("CARGO_PKG_NAME")
    );
    let path = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("fcq.rc");
    std::fs::write(&path, rc).unwrap();
    embed_resource::compile(&path, embed_resource::NONE).manifest_optional().unwrap();
}

fn translations() -> PathBuf {
    println!("cargo::rerun-if-changed=i18n");
    let qmake = std::env::var("QMAKE").ok().into_iter().chain(["qmake6".into(), "qmake".into()]);
    let bins = qmake
        .filter_map(|q| Command::new(q).args(["-query", "QT_HOST_BINS"]).output().ok())
        .find(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .expect("qmake (for Qt's lrelease)");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut qrc = String::from("<RCC><qresource prefix=\"/i18n\">");
    for ts in std::fs::read_dir("i18n").unwrap().filter_map(|e| Some(e.ok()?.path())).filter(|p| p.extension().is_some_and(|e| e == "ts")) {
        let qm = ts.with_extension("qm").file_name().unwrap().to_string_lossy().into_owned();
        let ok = Command::new(bins.join("lrelease")).arg("-silent").arg(&ts).arg("-qm").arg(out.join(&qm)).status().is_ok_and(|s| s.success());
        assert!(ok, "lrelease {}", ts.display());
        qrc += &format!("<file>{qm}</file>");
    }
    let path = out.join("i18n.qrc");
    std::fs::write(&path, qrc + "</qresource></RCC>").unwrap();
    path
}
