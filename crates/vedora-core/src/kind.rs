//! What a file is, and which viewer page draws it: by its extension first, by the type another
//! app gave it second, and by its first bytes when neither says.
//!
//! The routing follows Gander's FileKind.kt and ReadsAsText.kt, widened with the desktop's
//! formats and with signatures for files that arrive with no name worth having.

use serde::{Deserialize, Serialize};

use crate::Source;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Pdf,
    /// Word's zipped formats
    Docx,
    /// .doc, .odt, .rtf and PowerPoint 97-2003
    Prose,
    Xlsx,
    Pptx,
    Md,
    Html,
    Text,
    Epub,
    Image,
    /// A picture no browser draws, turned into a PNG on the way
    Raster,
    Video,
    Audio,
    Model,
    Drawing,
    /// A comic: an archive of pictures, read in order
    Comic,
    Archive,
    Unsupported,
}

const WORD: &[&str] = &["docx", "docm", "dotx", "dotm"];
const OLD_DECK: &[&str] = &["ppt", "pps", "pot"];
const PROSE: &[&str] = &["odt", "ott", "fodt", "rtf", "doc", "dot", "ppt", "pps", "pot"];
const SHEET: &[&str] = &["xlsx", "xls", "xlsm", "xlsb", "xltx", "xltm", "xlt", "csv", "tsv", "ods", "fods"];
const SLIDES: &[&str] = &["pptx", "ppsx", "pptm", "potx", "potm", "ppsm"];
const IMAGE: &[&str] = &["jpg", "jpeg", "jpe", "jfif", "png", "apng", "webp", "bmp", "gif", "svg", "avif", "ico"];
const RASTER: &[&str] = &["tif", "tiff", "tga", "qoi", "ppm", "pgm", "pbm", "pnm", "pam", "dds", "hdr", "exr", "ff"];
const VIDEO: &[&str] = &["mp4", "m4v", "mov", "mkv", "webm", "3gp", "3g2", "m2ts", "mts", "avi", "flv", "ogv"];
const AUDIO: &[&str] = &["mp3", "m4a", "aac", "flac", "wav", "ogg", "oga", "opus", "amr"];
const ARCHIVE: &[&str] = &["zip", "7z", "tar", "tgz", "gz", "jar", "apk"];
const COMIC: &[&str] = &["cbz", "cb7", "cbt"];
const TEXT: &[&str] = &[
    "txt", "text", "log", "json", "jsonl", "ndjson", "geojson", "xml", "xsd", "xsl", "yaml", "yml", "kt", "kts", "java",
    "py", "pyw", "ipynb", "js", "mjs", "cjs", "jsx", "ts", "tsx", "css", "scss", "less", "vue", "svelte", "sh", "zsh",
    "bash", "fish", "bat", "cmd", "ps1", "c", "cc", "cpp", "cxx", "h", "hh", "hpp", "cs", "rs", "go", "rb", "php",
    "pl", "lua", "sql", "swift", "m", "mm", "scala", "clj", "ex", "exs", "erl", "hs", "ml", "jl", "nim", "zig", "dart",
    "gradle", "properties", "toml", "ini", "cfg", "conf", "env", "tex", "bib", "r", "srt", "vtt", "ass", "m3u", "m3u8",
    "nfo", "v", "vh", "sv", "svh", "vhd", "vhdl", "gv", "diff", "patch", "ics", "vcf", "eml", "las", "asc", "rst",
    "adoc", "org", "lock", "gitignore", "editorconfig", "dockerfile", "makefile", "cmake", "proto", "graphql",
];

impl Kind {
    /// The page in `viewer/` that shows it. Archives are listed by the app itself.
    pub fn page(self) -> &'static str {
        match self {
            Kind::Pdf => "pdf.html",
            Kind::Docx => "docx.html",
            Kind::Prose => "prose.html",
            Kind::Xlsx => "xlsx.html",
            Kind::Pptx => "pptx.html",
            Kind::Md => "md.html",
            Kind::Html => "html.html",
            Kind::Text => "text.html",
            Kind::Epub => "epub.html",
            Kind::Image | Kind::Raster => "image.html",
            Kind::Video | Kind::Audio => "media.html",
            Kind::Model => "model.html",
            Kind::Drawing => "drawing.html",
            Kind::Comic => "comic.html",
            Kind::Archive => "",
            Kind::Unsupported => "unsupported.html",
        }
    }

    /// What it is called in the list of files.
    pub fn label(self, ext: &str) -> &'static str {
        match self {
            Kind::Pdf => "PDF",
            Kind::Docx => "Word document",
            Kind::Prose if OLD_DECK.contains(&ext) => "Presentation",
            Kind::Prose => "Document",
            Kind::Xlsx => "Spreadsheet",
            Kind::Pptx => "Presentation",
            Kind::Md => "Markdown",
            Kind::Html => "Web page",
            Kind::Text => "Text",
            Kind::Epub => "Book",
            Kind::Image | Kind::Raster => "Picture",
            Kind::Video => "Video",
            Kind::Audio => "Audio",
            Kind::Model => "3D model",
            Kind::Drawing => "CAD drawing",
            Kind::Comic => "Comic",
            Kind::Archive => "Archive",
            Kind::Unsupported => "File",
        }
    }

    /// By extension and then by type, without opening the file. What a list of files goes by.
    pub fn by_name(name: &str, mime: Option<&str>) -> Kind {
        let ext = extension(name);
        let mime = mime.unwrap_or("").to_ascii_lowercase();
        // TypeScript, unless whoever sent it says it is a video
        if ext == "ts" && mime.starts_with("video/") {
            return Kind::Video;
        }
        by_ext(&ext).or_else(|| by_mime(&mime)).unwrap_or(Kind::Unsupported)
    }

    /// The same, and then by the first bytes: for a file no name or type places, and for the
    /// extensions that more than one format goes by.
    pub fn detect(name: &str, mime: Option<&str>, source: &Source) -> Kind {
        let ext = extension(name);
        let named = Kind::by_name(name, mime);
        let Ok(head) = source.head() else { return named };
        match named {
            Kind::Unsupported => sniff(&head, source.len().unwrap_or(0)),
            // Word can save a document as one XML file holding every part of a .docx, and the
            // files of 97-2003 are often a newer format, or Rich Text, under the old name
            Kind::Prose if OLD_DECK.contains(&ext.as_str()) && head.starts_with(b"PK\x03\x04") => Kind::Pptx,
            Kind::Prose if ext == "doc" && zip_holds(&head, b"word/") => Kind::Docx,
            Kind::Prose if is_word_xml_package(&head) => Kind::Docx,
            // Graphviz graphs and gettext templates share these with Word and PowerPoint
            Kind::Prose if matches!(ext.as_str(), "dot" | "pot") && is_text(&head) && !starts_as_prose(&head) => {
                Kind::Text
            }
            // A mislabelled download: the bytes are surer than the name for these
            Kind::Pdf | Kind::Docx | Kind::Epub | Kind::Image if !head.is_empty() => match by_signature(&head) {
                Some(found) if found != named && !(named == Kind::Docx && found == Kind::Archive)
                    && !(named == Kind::Epub && found == Kind::Archive) => found,
                _ => named,
            },
            _ => named,
        }
    }
}

/// The part after the last dot, in lower case; the whole name for one like `Makefile`.
pub fn extension(name: &str) -> String {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name).to_ascii_lowercase();
    match name.rsplit_once('.') {
        Some((_, ext)) => ext.trim().to_string(),
        None if TEXT.contains(&name.as_str()) || matches!(name.as_str(), "readme" | "license") => "txt".into(),
        None => String::new(),
    }
}

fn by_ext(ext: &str) -> Option<Kind> {
    let is = |list: &[&str]| list.contains(&ext);
    Some(match ext {
        "pdf" => Kind::Pdf,
        "md" | "markdown" | "mdown" | "mkd" => Kind::Md,
        "html" | "htm" | "xhtml" => Kind::Html,
        "stl" => Kind::Model,
        "dxf" => Kind::Drawing,
        "epub" => Kind::Epub,
        _ if is(WORD) => Kind::Docx,
        _ if is(PROSE) => Kind::Prose,
        _ if is(SHEET) => Kind::Xlsx,
        _ if is(SLIDES) => Kind::Pptx,
        _ if is(IMAGE) => Kind::Image,
        _ if is(RASTER) => Kind::Raster,
        _ if is(VIDEO) => Kind::Video,
        _ if is(AUDIO) => Kind::Audio,
        _ if is(COMIC) => Kind::Comic,
        _ if is(ARCHIVE) => Kind::Archive,
        _ if is(TEXT) => Kind::Text,
        _ => return None,
    })
}

fn by_mime(mime: &str) -> Option<Kind> {
    const OOXML: &str = "application/vnd.openxmlformats-officedocument.";
    const ODF: &str = "application/vnd.oasis.opendocument.";
    Some(match mime {
        "" | "application/octet-stream" => return None,
        "application/pdf" => Kind::Pdf,
        "application/epub+zip" => Kind::Epub,
        "application/msword" | "application/rtf" | "text/rtf" | "application/vnd.ms-powerpoint" => Kind::Prose,
        "text/markdown" => Kind::Md,
        "text/html" => Kind::Html,
        "text/csv" | "text/tab-separated-values" => Kind::Xlsx,
        "application/zip" | "application/x-zip-compressed" | "application/x-7z-compressed" | "application/x-tar"
        | "application/gzip" => Kind::Archive,
        "application/vnd.comicbook+zip" | "application/x-cbz" => Kind::Comic,
        "model/stl" | "model/x.stl-binary" | "model/x.stl-ascii" | "application/sla" | "application/vnd.ms-pki.stl" => {
            Kind::Model
        }
        "image/vnd.dxf" | "image/x-dxf" | "application/dxf" | "application/x-dxf" => Kind::Drawing,
        "image/tiff" => Kind::Raster,
        "application/json" | "application/xml" | "application/x-subrip" | "application/javascript"
        | "audio/x-mpegurl" | "audio/mpegurl" => Kind::Text,
        m if m.starts_with("application/vnd.ms-excel") => Kind::Xlsx,
        m if m.starts_with("application/vnd.ms-word") => Kind::Docx,
        m if m.starts_with("application/vnd.ms-powerpoint.") => Kind::Pptx,
        m if m.starts_with(OOXML) && m.contains("wordprocessingml") => Kind::Docx,
        m if m.starts_with(OOXML) && m.contains("spreadsheetml") => Kind::Xlsx,
        m if m.starts_with(OOXML) && m.contains("presentationml") => Kind::Pptx,
        m if m.starts_with(ODF) && m.contains("spreadsheet") => Kind::Xlsx,
        m if m.starts_with(ODF) && m.contains("text") => Kind::Prose,
        m if m.starts_with("image/") => Kind::Image,
        m if m.starts_with("video/") => Kind::Video,
        m if m.starts_with("audio/") => Kind::Audio,
        m if m.starts_with("text/") => Kind::Text,
        _ => return None,
    })
}

/// Where a file goes that neither its name nor its type places.
fn sniff(head: &[u8], len: u64) -> Kind {
    if let Some(kind) = by_signature(head) {
        return kind;
    }
    if is_binary_stl(head, len) || starts_as_text_stl(head) {
        Kind::Model
    } else if starts_as_dxf(head) {
        Kind::Drawing
    } else if is_text(head) {
        Kind::Text
    } else {
        Kind::Unsupported
    }
}

/// The formats whose first bytes leave no doubt.
fn by_signature(head: &[u8]) -> Option<Kind> {
    let at = |i: usize, s: &[u8]| head.get(i..i + s.len()) == Some(s);
    // A PDF may have a little of something else in front of it
    if head[..head.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        return Some(Kind::Pdf);
    }
    Some(if at(0, b"\x89PNG\r\n\x1a\n") || at(0, b"\xFF\xD8\xFF") || at(0, b"GIF8") || (at(0, b"RIFF") && at(8, b"WEBP"))
        || at(4, b"ftypavif") {
        Kind::Image
    } else if at(0, b"II*\0") || at(0, b"MM\0*") {
        Kind::Raster
    } else if at(0, b"RIFF") && at(8, b"WAVE") || at(0, b"ID3") || at(0, b"fLaC") || at(0, b"OggS") || at(4, b"ftypM4A") {
        Kind::Audio
    } else if at(0, b"\x1A\x45\xDF\xA3") || at(0, b"RIFF") && at(8, b"AVI ")
        || [b"ftypisom", b"ftypmp42", b"ftypmp41", b"ftypavc1", b"ftypqt  ", b"ftypM4V "].iter().any(|s| at(4, *s)) {
        Kind::Video
    } else if at(0, b"{\\rtf") || at(0, b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1") {
        // The second is every Office 97-2003 file, whose text names the program further in
        let wide = |s: &str| {
            let w: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
            head.windows(w.len()).any(|h| h == w)
        };
        if wide("Workbook") { Kind::Xlsx } else { Kind::Prose }
    } else if at(0, b"PK\x03\x04") {
        if at(30, b"mimetypeapplication/epub+zip") {
            Kind::Epub
        } else if at(30, b"mimetypeapplication/vnd.oasis.opendocument.spreadsheet") {
            Kind::Xlsx
        } else if at(30, b"mimetypeapplication/vnd.oasis.opendocument.text") {
            Kind::Prose
        } else if zip_holds(head, b"word/") {
            Kind::Docx
        } else if zip_holds(head, b"xl/") {
            Kind::Xlsx
        } else if zip_holds(head, b"ppt/") {
            Kind::Pptx
        } else {
            Kind::Archive
        }
    } else if at(0, b"7z\xBC\xAF\x27\x1C") || at(0, b"\x1F\x8B") || at(257, b"ustar") {
        Kind::Archive
    } else {
        return None;
    })
}

/// Whether a zip's first bytes list an entry in `folder`, from the local headers in them.
fn zip_holds(head: &[u8], folder: &[u8]) -> bool {
    head.starts_with(b"PK\x03\x04")
        && head.windows(4).enumerate().any(|(i, w)| {
            w == b"PK\x03\x04" && head.get(i + 30..i + 30 + folder.len()) == Some(folder)
        })
}

/// Text has no zero byte in it and nearly everything else has one early, which is how git tells.
/// UTF-16 is half zeros and still text, so its byte order mark counts.
pub fn is_text(head: &[u8]) -> bool {
    let head = &head[..head.len().min(8000)];
    head.starts_with(b"\xFF\xFE") || head.starts_with(b"\xFE\xFF") || !head.contains(&0)
}

fn past_mark(head: &[u8]) -> &[u8] {
    head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head)
}

fn starts_as_prose(head: &[u8]) -> bool {
    let text = past_mark(head);
    let from = text.iter().take(64).position(|b| !b" \t\r\n".contains(b)).unwrap_or(0);
    [&b"{\\rtf"[..], b"<?xml", b"<office:document"].iter().any(|s| text[from..].starts_with(s))
}

fn is_word_xml_package(head: &[u8]) -> bool {
    const NS: &[u8] = b"http://schemas.microsoft.com/office/2006/xmlPackage";
    starts_as_prose(head) && head.windows(NS.len()).any(|w| w == NS)
}

/// A binary STL is exactly as long as its own count of triangles says, and nothing else tells.
fn is_binary_stl(head: &[u8], len: u64) -> bool {
    let Some(count) = head.get(80..84) else { return false };
    let count = u32::from_le_bytes([count[0], count[1], count[2], count[3]]) as u64;
    count > 0 && len == 84 + 50 * count
}

fn starts_as_text_stl(head: &[u8]) -> bool {
    let text = String::from_utf8_lossy(&past_mark(head)[..past_mark(head).len().min(2000)]).to_ascii_lowercase();
    let mut lines = text.trim_start().lines();
    lines.next().is_some_and(|l| l.starts_with("solid"))
        && lines.next().is_some_and(|l| l.split_whitespace().take(2).eq(["facet", "normal"]))
}

fn starts_as_dxf(head: &[u8]) -> bool {
    if head.starts_with(b"AutoCAD Binary DXF") {
        return true;
    }
    let text = String::from_utf8_lossy(past_mark(head));
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let mut pairs = lines.chunks_exact(2).skip_while(|p| p[0] == "999");
    pairs.next().is_some_and(|p| p == ["0", "SECTION"]) && pairs.next().is_some_and(|p| p[0] == "2")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(name: &str, bytes: &[u8]) -> Kind {
        Kind::detect(name, None, &Source::bytes(bytes.to_vec()))
    }

    #[test]
    fn names_decide_first() {
        assert_eq!(Kind::by_name("Report.PDF", None), Kind::Pdf);
        assert_eq!(Kind::by_name("a.b.docx", None), Kind::Docx);
        assert_eq!(Kind::by_name("Makefile", None), Kind::Text);
        assert_eq!(Kind::by_name("clip.ts", None), Kind::Text);
        assert_eq!(Kind::by_name("clip.ts", Some("video/mp2t")), Kind::Video);
        assert_eq!(Kind::by_name("content", Some("application/PDF")), Kind::Pdf);
        assert_eq!(
            Kind::by_name("x", Some("application/vnd.ms-word.document.macroEnabled.12")),
            Kind::Docx
        );
        assert_eq!(Kind::by_name("mystery.xyz", None), Kind::Unsupported);
    }

    #[test]
    fn bytes_decide_when_names_do_not() {
        assert_eq!(of("noname", b"%PDF-1.7\n"), Kind::Pdf);
        assert_eq!(of("noname", b"plain words"), Kind::Text);
        assert_eq!(of("noname", b"\x00\x01\x02"), Kind::Unsupported);
        assert_eq!(of("noname", b"solid part\n  facet normal 0 0 1\n"), Kind::Model);
        assert_eq!(of("noname", b"solid advice\nfor writers\n"), Kind::Text);
        assert_eq!(of("noname", b"999\nmade by\n  0\nSECTION\n  2\nHEADER\n"), Kind::Drawing);
        assert_eq!(of("graph.dot", b"digraph { a -> b }"), Kind::Text);
        assert_eq!(of("memo.dot", b"{\\rtf1 hello}"), Kind::Prose);
        assert_eq!(of("empty", b""), Kind::Text);
    }

    #[test]
    fn a_wrong_name_gives_way_to_a_clear_signature() {
        assert_eq!(of("photo.pdf", b"\x89PNG\r\n\x1a\n...."), Kind::Image);
        assert_eq!(of("scan.jpg", b"%PDF-1.4"), Kind::Pdf);
        // A damaged file keeps its name's viewer, which says what is wrong with it
        assert_eq!(of("broken.pdf", b"not one"), Kind::Pdf);
    }
}
