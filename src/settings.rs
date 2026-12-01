//! Where the files are and which ports are used. Environment variables allow changing them without editing code
//! (the tests use them).

use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Settings {
    pub home: PathBuf,
    pub http_port: u16,
    pub udp_port: u16,
}

impl Settings {
    pub fn from_env() -> Settings {
        let var = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let port = |name: &str, default: u16| var(name).and_then(|v| v.parse().ok()).filter(|p| *p != 0).unwrap_or(default);
        let home = var("ARGB_STATUS_HOME").map(PathBuf::from).unwrap_or_else(|| {
            std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join(".argb-status")
        });
        Settings { home, http_port: port("ARGB_STATUS_HTTP_PORT", 17918), udp_port: port("ARGB_STATUS_UDP_PORT", 17917) }
    }
}
