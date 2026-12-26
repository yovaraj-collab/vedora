//! The files in a folder, in the order a person would put them.

use std::cmp::Ordering;
use std::path::Path;

use serde::Serialize;

use crate::kind::Kind;
use crate::Result;

#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub name: String,
    /// A path on a computer, a document's address on Android
    pub path: String,
    pub folder: bool,
    pub size: u64,
    /// Milliseconds since 1970
    pub modified: u64,
    pub kind: Kind,
}

/// The folders first and then the files, hidden ones left out.
pub fn folder(path: &Path) -> Result<Vec<Item>> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(path)?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        // Follows a link, and leaves out one that leads nowhere
        let Ok(meta) = std::fs::metadata(entry.path()) else { continue };
        let modified = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
        out.push(Item {
            kind: Kind::by_name(&name, None),
            path: entry.path().to_string_lossy().into_owned(),
            folder: meta.is_dir(),
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified: modified.map_or(0, |d| d.as_millis() as u64),
            name,
        });
    }
    sort(&mut out);
    Ok(out)
}

pub fn sort(items: &mut [Item]) {
    items.sort_by(|a, b| b.folder.cmp(&a.folder).then_with(|| natural(&a.name, &b.name)));
}

/// "Page 2" before "Page 10", whatever the case of either.
pub fn natural(a: &str, b: &str) -> Ordering {
    let (a_low, b_low) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a_low.as_str(), b_low.as_str());
    loop {
        match (x.chars().next(), y.chars().next()) {
            (None, None) => return a.cmp(b),
            (None, _) => return Ordering::Less,
            (_, None) => return Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let (m, rest_x) = number(x);
                let (n, rest_y) = number(y);
                let order = m.len().cmp(&n.len()).then_with(|| m.cmp(n));
                if order != Ordering::Equal {
                    return order;
                }
                (x, y) = (rest_x, rest_y);
            }
            (Some(p), Some(q)) if p == q => (x, y) = (&x[p.len_utf8()..], &y[q.len_utf8()..]),
            (Some(p), Some(q)) => return p.cmp(&q),
        }
    }
}

/// The digits `s` starts with, less any noughts in front, and what follows them.
fn number(s: &str) -> (&str, &str) {
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    (s[..end].trim_start_matches('0'), &s[end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_sort_as_numbers() {
        let mut v = ["page 10.png", "Page 2.png", "page 1.png", "élan", "page 002b"];
        v.sort_by(|a, b| natural(a, b));
        assert_eq!(v, ["page 1.png", "Page 2.png", "page 002b", "page 10.png", "élan"]);
    }

    #[test]
    fn folders_come_first_and_hidden_files_not_at_all() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("b.pdf"), b"x").unwrap();
        std::fs::write(d.path().join(".secret"), b"x").unwrap();
        std::fs::create_dir(d.path().join("z")).unwrap();
        let got = folder(d.path()).unwrap();
        assert_eq!(got.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["z", "b.pdf"]);
        assert_eq!(got[1].kind, Kind::Pdf);
    }
}
