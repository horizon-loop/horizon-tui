//! Files pasted or dropped on the pane: a terminal gets their paths as text.

use std::path::Path;

use horizon_a2ui_core::serde_json::{Value, json};

/// The existing files a pasted text names: one path per line, or several separated by spaces (with `\ ` escapes
/// and quotes as terminals write dropped files). `~` expands to the home folder. Empty when any piece isn't a file.
pub fn paths(text: &str) -> Vec<String> {
    let text = text.trim();
    if text.is_empty() {
        return Vec::new();
    }
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let pieces: Vec<String> =
        if lines.len() > 1 { lines.iter().map(|l| unquote(l)).collect() } else { split_words(text) };
    let expanded: Vec<String> = pieces.into_iter().map(|p| expand(&p)).collect();
    if !expanded.is_empty() && expanded.iter().all(|p| Path::new(p).is_file()) {
        return expanded;
    }
    // a single path with unescaped spaces
    let whole = expand(&unquote(text));
    if Path::new(&whole).is_file() { vec![whole] } else { Vec::new() }
}

fn unquote(s: &str) -> String {
    let s = s.trim();
    let s = s.strip_prefix("file://").unwrap_or(s);
    for q in ['\'', '"'] {
        if let Some(inner) = s.strip_prefix(q).and_then(|r| r.strip_suffix(q)) {
            return inner.to_owned();
        }
    }
    s.replace("\\ ", " ")
}

fn split_words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quote) {
            ('\\', None) => {
                if let Some(n) = chars.next() {
                    cur.push(n);
                }
            }
            ('\'' | '"', None) => quote = Some(c),
            (q, Some(open)) if q == open => quote = None,
            (' ', None) => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn expand(p: &str) -> String {
    match (p.strip_prefix("~/"), std::env::var("HOME")) {
        (Some(rest), Ok(home)) => format!("{home}/{rest}"),
        _ => p.to_owned(),
    }
}

/// `{name, size, type, path}` for a file, as FileDrop's `onFiles` context carries it.
pub fn info(path: &str) -> Option<Value> {
    let p = Path::new(path);
    let meta = p.metadata().ok()?;
    let name = p.file_name()?.to_string_lossy().into_owned();
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "json" => "application/json",
        "txt" | "log" | "md" => "text/plain",
        "mov" => "video/quicktime",
        "mp4" => "video/mp4",
        _ => "application/octet-stream",
    };
    Some(json!({ "name": name, "size": meta.len(), "type": mime, "path": path }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropped_paths_with_escapes_and_quotes() {
        let dir = std::env::temp_dir().join("hz tui files");
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("shot one.png");
        let b = dir.join("b.txt");
        std::fs::write(&a, b"x").unwrap();
        std::fs::write(&b, b"yz").unwrap();
        let (a, b) = (a.to_string_lossy().into_owned(), b.to_string_lossy().into_owned());
        assert_eq!(paths(&format!("{} {}", a.replace(' ', "\\ "), b.replace(' ', "\\ "))), vec![a.clone(), b.clone()]);
        assert_eq!(paths(&format!("'{a}'")), vec![a.clone()]);
        assert_eq!(paths(&a), vec![a.clone()]);
        assert!(paths("not a file at all").is_empty());
        let i = info(&a).unwrap();
        assert_eq!(
            (i["name"].as_str(), i["size"].as_u64(), i["type"].as_str()),
            (Some("shot one.png"), Some(1), Some("image/png"))
        );
    }
}
