//! Real macOS app icons for process *sources*.
//!
//! Given a launcher's executable path we locate its `.app` bundle, read the
//! largest `.icns` in `Contents/Resources`, pull a PNG-encoded representation
//! out of it and hand the frontend a `data:` URL. CLI sources (Claude Code,
//! tmux …) have no bundle → `None`, and the UI falls back to a glyph.
//!
//! Pure Rust (no AppKit) so the same shape ports to Linux (.desktop/theme) and
//! Windows (PE resources) later.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use base64::Engine;

/// Shared icon state: a hint of a representative exe path per source, plus a
/// memoized resolved data-URL.
#[derive(Default)]
pub struct Icons {
    hints: Mutex<HashMap<String, String>>,
    cache: Mutex<HashMap<String, Option<String>>>,
}

impl Icons {
    /// Record a representative executable for a source. Prefers a path that
    /// lives inside an `.app` bundle (that's the one with a real icon).
    pub fn note(&self, source_id: &str, exe: &str) {
        if exe.is_empty() || source_id == "unknown" {
            return;
        }
        let mut h = self.hints.lock().unwrap();
        let have_app = h.get(source_id).map(|c| c.contains(".app/")).unwrap_or(false);
        if !have_app {
            h.insert(source_id.to_string(), exe.to_string());
        }
    }

    /// Resolve (and memoize) a source's icon as a `data:image/png;base64,…` URL.
    pub fn resolve(&self, source_id: &str) -> Option<String> {
        if let Some(cached) = self.cache.lock().unwrap().get(source_id) {
            return cached.clone();
        }
        let exe = self.hints.lock().unwrap().get(source_id).cloned();
        let result = exe.as_deref().and_then(app_icon_data_url);
        // Only memoize successes so a later snapshot (once the .app path is
        // known) still gets a chance to resolve.
        if result.is_some() {
            self.cache
                .lock()
                .unwrap()
                .insert(source_id.to_string(), result.clone());
        }
        result
    }
}

fn app_icon_data_url(exe: &str) -> Option<String> {
    let app = find_app_bundle(exe)?;
    let icns = largest_icns(&app)?;
    let bytes = std::fs::read(&icns).ok()?;
    let png = extract_png(&bytes)?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&png)
    ))
}

/// `/Applications/Foo.app/Contents/MacOS/foo` → `/Applications/Foo.app`.
/// Uses the outermost `.app` so an Electron helper resolves to the top app icon.
fn find_app_bundle(exe: &str) -> Option<String> {
    let lower = exe.to_lowercase();
    if let Some(idx) = lower.find(".app/") {
        return Some(exe[..idx + 4].to_string());
    }
    if lower.ends_with(".app") {
        return Some(exe.to_string());
    }
    None
}

fn largest_icns(app: &str) -> Option<PathBuf> {
    let dir = format!("{app}/Contents/Resources");
    let mut best: Option<(u64, PathBuf)> = None;
    for entry in std::fs::read_dir(dir).ok()? {
        let Ok(entry) = entry else { continue };
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("icns") {
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            if best.as_ref().map(|(b, _)| size > *b).unwrap_or(true) {
                best = Some((size, path));
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Pull the PNG representation closest to ~128px out of an `.icns` container.
fn extract_png(data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 8 || &data[0..4] != b"icns" {
        return None;
    }
    const PNG_SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
    let mut best: Option<(i32, Vec<u8>)> = None; // (score, png)
    let mut off = 8usize;
    while off + 8 <= data.len() {
        let typ: [u8; 4] = data[off..off + 4].try_into().ok()?;
        let len = u32::from_be_bytes(data[off + 4..off + 8].try_into().ok()?) as usize;
        if len < 8 || off + len > data.len() {
            break;
        }
        let chunk = &data[off + 8..off + len];
        if chunk.len() > 8 && &chunk[0..8] == PNG_SIG {
            let nominal = match &typ {
                b"icp4" => 16,
                b"icp5" | b"ic11" => 32,
                b"icp6" | b"ic12" => 64,
                b"ic07" => 128,
                b"ic13" => 256,
                b"ic08" => 256,
                b"ic14" => 512,
                b"ic09" => 512,
                b"ic10" => 1024,
                _ => 0,
            };
            if nominal > 0 {
                // Prefer sizes near 128px (crisp on a ~26-36px @2x slot, small payload).
                let score = 1000 - (nominal as i32 - 128).abs();
                if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                    best = Some((score, chunk.to_vec()));
                }
            }
        }
        off += len;
    }
    best.map(|(_, p)| p)
}
