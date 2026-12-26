//! The viewer's whole world: its own pages, and the one document each was opened for.
//!
//! `vedora://localhost/viewer/…` is what ships with the app, `/doc/<id>/…` an open document,
//! `/beside/<id>` a picture a Markdown or HTML file keeps next to it, and `/comic/<id>/…` a comic's
//! pages. Everything else is a 404, and the policy sent with every page keeps it from asking the
//! network for anything.

use std::borrow::Cow;
use std::path::{Component, Path, PathBuf};

use percent_encoding::percent_decode_str;
use rust_embed::RustEmbed;
use tauri::http::{header, Request, Response, StatusCode};
use tauri::{AppHandle, Manager};
use vedora_core::{archive, raster, serve, text, Kind, Source};

use crate::state::App;

pub const SCHEME: &str = "vedora";

/// Script only from Vedora's own files, whatever a crafted document manages to put on the page.
/// The same words are in a meta tag in every viewer page; `tests/policy.py` holds them together.
pub const POLICY: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self' 'unsafe-inline'; \
img-src 'self' data: blob:; font-src 'self' data: blob:; media-src 'self' data: blob:; connect-src 'self'; \
worker-src 'self'; frame-src 'none'; object-src 'none'; form-action 'none'; base-uri 'none'";

/// A document from this size up is offered to pdf.js in pieces.
const RANGED: u64 = 16 * 1024 * 1024;

#[derive(RustEmbed)]
#[folder = "../viewer/"]
struct Viewer;

type Answer = Response<Cow<'static, [u8]>>;

fn plain(status: StatusCode, body: String) -> Answer {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "text/plain; charset=utf-8")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Cow::Owned(body.into_bytes()))
        .unwrap_or_default()
}

fn missing() -> Answer {
    plain(StatusCode::NOT_FOUND, String::new())
}

pub fn answer(app: &AppHandle, request: &Request<Vec<u8>>) -> Answer {
    let path = percent_decode_str(request.uri().path()).decode_utf8_lossy().into_owned();
    let mut parts = path.trim_start_matches('/').splitn(3, '/');
    let state = app.state::<App>();
    let (what, id, rest) = (parts.next(), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    if what == Some("viewer") {
        return page(path.trim_start_matches("/viewer/"));
    }
    let Ok(id) = id.parse::<u32>() else { return missing() };
    match what {
        Some("doc") => document(&state, id, request),
        Some("beside") => beside(&state, id, &query(request, "path").unwrap_or_default()),
        Some("comic") => comic(&state, id, rest),
        _ => missing(),
    }
}

fn query(request: &Request<Vec<u8>>, name: &str) -> Option<String> {
    request.uri().query()?.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == name).then(|| percent_decode_str(&v.replace('+', " ")).decode_utf8_lossy().into_owned())
    })
}

fn page(name: &str) -> Answer {
    let Some(file) = Viewer::get(name) else { return missing() };
    let mime = match name.rsplit('.').next() {
        // A module served as anything else is refused, and a WASM file is compiled as it streams
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("svg") => "image/svg+xml",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    };
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_SECURITY_POLICY, POLICY)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(file.data)
        .unwrap_or_default()
}

/// The type a document goes out under. Never one a browser would run: the page that asked reads
/// it as bytes, and the type only matters to pictures and players.
fn mime(name: &str, kind: Kind) -> String {
    match kind {
        Kind::Image | Kind::Video | Kind::Audio => {
            let guess = mime_guess::from_path(name).first_raw().unwrap_or("");
            let family = match kind {
                Kind::Image => "image/",
                Kind::Video => "video/",
                _ => "audio/",
            };
            match vedora_core::kind::extension(name).as_str() {
                "mkv" => "video/webm".into(),
                "m4a" => "audio/mp4".into(),
                _ if guess.starts_with(family) => guess.into(),
                _ if kind == Kind::Video => "video/mp4".into(),
                _ => "application/octet-stream".into(),
            }
        }
        Kind::Raster => "image/png".into(),
        Kind::Pdf => "application/pdf".into(),
        _ => "application/octet-stream".into(),
    }
}

fn document(state: &App, id: u32, request: &Request<Vec<u8>>) -> Answer {
    let Some((name, kind, source)) = state.with(id, |d| (d.name.clone(), d.kind, d.source.clone())) else {
        return missing();
    };
    let send = || -> vedora_core::Result<Answer> {
        let mut out = Response::builder()
            .header(header::CONTENT_TYPE, mime(&name, kind))
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff");
        if kind == Kind::Raster {
            let png = raster::to_png(source.read_all()?, &vedora_core::kind::extension(&name))?;
            return Ok(out.body(Cow::Owned(png)).unwrap_or_default());
        }
        let total = source.len()?;
        let player = matches!(kind, Kind::Video | Kind::Audio);
        if player || total >= RANGED {
            out = out.header(header::ACCEPT_RANGES, "bytes");
            let asked = request.headers().get(header::RANGE).and_then(|v| v.to_str().ok());
            if let Some((start, mut end)) = asked.and_then(|r| serve::range(r, total)) {
                // A player asks for the rest of a film at once and takes it in pieces
                if player {
                    end = end.min(start + serve::CHUNK - 1);
                }
                let body = source.read_at(start, (end - start + 1) as usize)?;
                return Ok(out
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{total}"))
                    .header(header::CONTENT_LENGTH, body.len())
                    .body(Cow::Owned(body))
                    .unwrap_or_default());
            }
        }
        if query(request, "encoding").as_deref() == Some("guess") {
            if let Some(label) = text::guess(&source.read_at(0, text::SAMPLE)?) {
                out = out.header("X-Vedora-Encoding", label);
            }
        }
        let body = source.read_all()?;
        Ok(out.header(header::CONTENT_LENGTH, body.len()).body(Cow::Owned(body)).unwrap_or_default())
    };
    send().unwrap_or_else(|e| plain(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

/// A picture beside a document on disk, found by the path the document gives and never outside the
/// folder the document is in.
fn beside(state: &App, id: u32, asked: &str) -> Answer {
    let Some(Some((path, kind))) = state.with(id, |d| d.path.clone().map(|p| (p, d.kind))) else { return missing() };
    let Some(found) = (matches!(kind, Kind::Md | Kind::Html)).then(|| picture_beside(Path::new(&path), asked)).flatten()
    else {
        return missing();
    };
    let name = found.to_string_lossy().into_owned();
    match Source::path(&found).read_all() {
        Ok(bytes) => Response::builder()
            .header(header::CONTENT_TYPE, mime(&name, Kind::Image))
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .body(Cow::Owned(bytes))
            .unwrap_or_default(),
        Err(_) => missing(),
    }
}

fn picture_beside(document: &Path, asked: &str) -> Option<PathBuf> {
    let asked = asked.split(['?', '#']).next()?.replace('\\', "/");
    let asked = percent_decode_str(&asked).decode_utf8_lossy().into_owned();
    let asked = Path::new(&asked);
    if !asked.components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir)) {
        return None;
    }
    let folder = document.parent()?.canonicalize().ok()?;
    let found = folder.join(asked).canonicalize().ok()?;
    // Checked after links are followed, so one cannot lead out either
    (found.starts_with(&folder) && Kind::by_name(&found.to_string_lossy(), None) == Kind::Image).then_some(found)
}

/// `/comic/<id>/pages` is how many there are, and `/comic/<id>/<n>` one of them, from nought.
fn comic(state: &App, id: u32, rest: &str) -> Answer {
    let Some((source, name, known)) = state.with(id, |d| (d.source.clone(), d.name.clone(), d.pages.clone())) else {
        return missing();
    };
    let send = || -> vedora_core::Result<Answer> {
        let pages = match known {
            Some(pages) => pages,
            None => {
                let pages = archive::comic_pages(&source, &name)?;
                state.with(id, |d| d.pages = Some(pages.clone()));
                pages
            }
        };
        if rest == "pages" {
            return Ok(plain(StatusCode::OK, pages.len().to_string()));
        }
        let Some(page) = rest.parse::<usize>().ok().and_then(|n| pages.get(n)) else { return Ok(missing()) };
        let mut bytes = archive::read(&source, page.index, None)?;
        if page.kind == Kind::Raster {
            bytes = raster::to_png(bytes, &vedora_core::kind::extension(&page.path))?;
        }
        Ok(Response::builder()
            .header(header::CONTENT_TYPE, mime(&page.path, page.kind))
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .body(Cow::Owned(bytes))
            .unwrap_or_default())
    };
    send().unwrap_or_else(|e| plain(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_stay_beside_their_document() {
        let d = tempfile::tempdir().unwrap();
        let notes = d.path().join("notes");
        std::fs::create_dir_all(notes.join("img")).unwrap();
        std::fs::write(notes.join("a.md"), "x").unwrap();
        std::fs::write(notes.join("img/one two.png"), "x").unwrap();
        std::fs::write(d.path().join("secret.png"), "x").unwrap();
        std::fs::write(notes.join("words.txt"), "x").unwrap();
        let doc = notes.join("a.md");
        assert!(picture_beside(&doc, "img/one%20two.png").is_some());
        assert!(picture_beside(&doc, "./img/one two.png?raw=1").is_some());
        assert!(picture_beside(&doc, "../secret.png").is_none());
        assert!(picture_beside(&doc, "/etc/passwd").is_none());
        assert!(picture_beside(&doc, "words.txt").is_none());
    }

    #[test]
    fn every_viewer_page_carries_the_policy() {
        for name in Viewer::iter().filter(|n| n.ends_with(".html")) {
            let html = Viewer::get(&name).unwrap();
            assert!(String::from_utf8_lossy(&html.data).contains(POLICY), "{name}");
        }
    }

    #[test]
    fn every_kind_has_its_page() {
        for name in ["a.pdf", "a.docx", "a.doc", "a.xlsx", "a.pptx", "a.md", "a.html", "a.txt", "a.epub", "a.png",
            "a.tif", "a.mp4", "a.mp3", "a.stl", "a.dxf", "a.cbz", "a.unknown"] {
            let page = Kind::by_name(name, None).page();
            assert!(Viewer::get(page).is_some(), "{name} wants {page}");
        }
    }
}
