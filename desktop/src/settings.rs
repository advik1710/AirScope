//! The one saved preference: an optional Cloudflare Worker address, as on the website.
use serde_json::{Value, json};
use std::path::PathBuf;

fn file() -> Option<PathBuf> { Some(PathBuf::from(std::env::var_os("APPDATA")?).join("AirScope").join("settings.json")) }

/// Returns the saved Worker address, or an empty string.
pub fn load() -> String {
    let saved = file().and_then(|path| std::fs::read(path).ok()).and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    saved.and_then(|value| clean_worker(value.get("workerUrl")?.as_str()?)).unwrap_or_default()
}

pub fn save(worker: &str) -> std::io::Result<()> {
    let path = file().ok_or(std::io::ErrorKind::NotFound)?;
    if let Some(folder) = path.parent() { std::fs::create_dir_all(folder)?; }
    std::fs::write(path, json!({ "workerUrl": worker }).to_string())
}

/// Tidies a typed address. Empty means the default connection; `None` means it cannot be used.
pub fn clean_worker(typed: &str) -> Option<String> {
    let url = typed.trim();
    let url = url.strip_suffix('/').unwrap_or(url);
    if url.is_empty() { return Some(String::new()); }
    let address: ureq::http::Uri = url.parse().ok()?;
    let usable = address.scheme_str() == Some("https") && address.host().is_some_and(|host| !host.is_empty()) && address.query().is_none();
    usable.then(|| url.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_https_workers() {
        assert_eq!(clean_worker(" https://a.example.workers.dev/ ").as_deref(), Some("https://a.example.workers.dev"));
        assert_eq!(clean_worker("  ").as_deref(), Some(""));
        for bad in ["http://a.example", "a.example", "https://", "https://a b", "https://a.example?x=1"] { assert_eq!(clean_worker(bad), None, "{bad}"); }
    }
}
