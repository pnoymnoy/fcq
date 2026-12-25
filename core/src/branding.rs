use std::sync::LazyLock;

pub const DISPLAY_NAME: &str = "FCQ";
pub const ID: &str = "fcq";
pub const APP_ID: &str = "io.github.pnoymnoy.fcq";
pub const HOMEPAGE: &str = "https://github.com/pnoymnoy/fcq";
pub const RELEASES: &str = "pnoymnoy/fcq";
pub static USER_AGENT: LazyLock<String> = LazyLock::new(|| format!("{DISPLAY_NAME}/{}", env!("CARGO_PKG_VERSION")));
