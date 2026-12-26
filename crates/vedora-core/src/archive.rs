//! Archives, listed and read in place: nothing is ever unpacked to the disk.

use std::io::Read;

use serde::Serialize;

use crate::kind::Kind;
use crate::{text, Error, Result, Source};

/// More entries than this and the list is cut, so a crafted archive cannot choke the app.
pub const MOST_ENTRIES: usize = 100_000;

/// The largest entry opened, since it is held in memory while it is on screen.
pub const MOST_ENTRY: u64 = 512 * 1024 * 1024;

#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    /// Its place in the archive, which it is opened by
    pub index: usize,
    pub path: String,
    pub size: u64,
    pub encrypted: bool,
    pub kind: Kind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    Zip,
    SevenZ,
    Tar,
    TarGz,
    /// One file, compressed on its own
    Gz,
}

fn format(source: &Source) -> Result<Format> {
    let head = source.head()?;
    if head.starts_with(b"7z\xBC\xAF\x27\x1C") {
        return Ok(Format::SevenZ);
    }
    if head.starts_with(b"\x1F\x8B") {
        let mut inner = Vec::new();
        let _ = flate2::read::MultiGzDecoder::new(source.reader()?).take(512).read_to_end(&mut inner);
        return Ok(if is_tar(&inner) { Format::TarGz } else { Format::Gz });
    }
    if is_tar(&head) && !head.starts_with(b"PK") {
        return Ok(Format::Tar);
    }
    Ok(Format::Zip)
}

/// By ustar's mark, or failing that by the header's checksum, which tars older than it have too.
fn is_tar(head: &[u8]) -> bool {
    let Some(block) = head.get(..512) else { return false };
    if &block[257..262] == b"ustar" {
        return true;
    }
    let said = std::str::from_utf8(&block[148..156]).ok().map(|s| s.trim_matches(['\0', ' ']));
    let said = said.and_then(|s| u32::from_str_radix(s, 8).ok());
    let sum: u32 = block.iter().enumerate().map(|(i, b)| if (148..156).contains(&i) { 32 } else { *b as u32 }).sum();
    said == Some(sum) && block[0] != 0
}

/// A path as the list shows it: forward slashes, and never a way out of the archive.
fn tidy(path: &str) -> String {
    path.replace('\\', "/")
        .split('/')
        .filter(|p| !p.is_empty() && *p != "." && *p != "..")
        .collect::<Vec<_>>()
        .join("/")
}

fn entry(index: usize, path: &str, size: u64, encrypted: bool) -> Option<Entry> {
    let path = tidy(path);
    // What macOS adds to every zip it makes, which nobody means to open
    if path.is_empty() || path.starts_with("__MACOSX/") || path.ends_with(".DS_Store") {
        return None;
    }
    let kind = Kind::by_name(&path, None);
    Some(Entry { index, path, size, encrypted, kind })
}

/// The files in the archive called `name`. `names` is the code page of their names, where the
/// reader has said, and `password` the one a 7z that hides its list needs.
pub fn list(source: &Source, name: &str, names: Option<&str>, password: Option<&str>) -> Result<Vec<Entry>> {
    let mut out = Vec::new();
    match format(source)? {
        Format::Zip => {
            let mut zip = zip::ZipArchive::new(source.reader()?).map_err(zip_error)?;
            let count = zip.len().min(MOST_ENTRIES);
            let mut raw = Vec::with_capacity(count);
            let mut rest = Vec::with_capacity(count);
            for i in 0..count {
                let f = zip.by_index_raw(i).map_err(zip_error)?;
                if f.is_dir() || f.is_symlink() {
                    continue;
                }
                raw.push(f.name_raw().to_vec());
                rest.push((i, f.size(), f.encrypted()));
            }
            for (name, (i, size, locked)) in text::decode_names(&raw, names).iter().zip(rest) {
                out.extend(entry(i, name, size, locked));
            }
        }
        Format::SevenZ => {
            let archive = sevenz_rust2::Archive::read(&mut source.reader()?, &password.unwrap_or("").into())
                .map_err(|e| seven_error(e, password.is_some()))?;
            for (i, f) in archive.files.iter().take(MOST_ENTRIES).enumerate() {
                if !f.is_directory && !f.is_anti_item {
                    out.extend(entry(i, &f.name, f.size, false));
                }
            }
        }
        form @ (Format::Tar | Format::TarGz) => {
            let mut raw = Vec::new();
            let mut rest = Vec::new();
            let mut tar = tar::Archive::new(tar_reader(source, form)?);
            for (i, f) in tar.entries()?.take(MOST_ENTRIES).enumerate() {
                let f = f?;
                if f.header().entry_type().is_file() {
                    raw.push(f.path_bytes().into_owned());
                    rest.push((i, f.size()));
                }
            }
            for (name, (i, size)) in text::decode_names(&raw, names).iter().zip(rest) {
                out.extend(entry(i, name, size, false));
            }
        }
        Format::Gz => {
            let inner = name.strip_suffix(".gz").or_else(|| name.strip_suffix(".GZ")).unwrap_or(name);
            out.extend(entry(0, inner, 0, false));
        }
    }
    Ok(out)
}

/// One file out of the archive, whole.
pub fn read(source: &Source, index: usize, password: Option<&str>) -> Result<Vec<u8>> {
    match format(source)? {
        Format::Zip => {
            let mut zip = zip::ZipArchive::new(source.reader()?).map_err(zip_error)?;
            let locked = zip.by_index_raw(index).map_err(zip_error)?.encrypted();
            if locked {
                let Some(password) = password else { return Err(Error::PasswordNeeded) };
                let file = zip.by_index_decrypt(index, password.as_bytes()).map_err(zip_error)?;
                // ZipCrypto's own check passes one wrong password in 256, and the checksum at the
                // end of the file catches the rest
                bounded(file).map_err(|e| if matches!(e, Error::Io(_)) { Error::PasswordWrong } else { e })
            } else {
                bounded(zip.by_index(index).map_err(zip_error)?)
            }
        }
        Format::SevenZ => {
            let given = password.is_some();
            let key = sevenz_rust2::Password::from(password.unwrap_or(""));
            let mut seven = sevenz_rust2::ArchiveReader::new(source.reader()?, key).map_err(|e| seven_error(e, given))?;
            let name = seven.archive().files.get(index).ok_or(Error::Missing)?.name.clone();
            let mut out = None;
            seven
                .for_each_entries(|f, r| {
                    if out.is_none() && f.name == name {
                        out = Some(bounded(&mut *r));
                    } else if out.is_none() {
                        // A solid archive's later files are packed against its earlier ones
                        std::io::copy(r, &mut std::io::sink())?;
                    }
                    Ok(out.is_none())
                })
                .or_else(|e| if matches!(out, Some(Ok(_))) { Ok(()) } else { Err(e) })
                .map_err(|e| seven_error(e, given))?;
            match out {
                Some(Err(Error::Io(_))) => Err(if given { Error::PasswordWrong } else { Error::PasswordNeeded }),
                Some(done) => done,
                None => Err(Error::Missing),
            }
        }
        form @ (Format::Tar | Format::TarGz) => {
            let mut tar = tar::Archive::new(tar_reader(source, form)?);
            let file = tar.entries()?.nth(index).ok_or(Error::Missing)??;
            bounded(file)
        }
        Format::Gz => bounded(flate2::read::MultiGzDecoder::new(source.reader()?)),
    }
}

fn tar_reader(source: &Source, form: Format) -> Result<Box<dyn Read>> {
    let r = source.reader()?;
    Ok(if form == Format::TarGz { Box::new(flate2::read::MultiGzDecoder::new(r)) } else { Box::new(r) })
}

/// Read to the end but never past the limit, whatever size the archive claims.
fn bounded(r: impl Read) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    r.take(MOST_ENTRY + 1).read_to_end(&mut out)?;
    if out.len() as u64 > MOST_ENTRY {
        return Err(Error::TooLarge(MOST_ENTRY >> 20));
    }
    Ok(out)
}

fn zip_error(e: zip::result::ZipError) -> Error {
    use zip::result::ZipError as Z;
    match e {
        Z::InvalidPassword => Error::PasswordWrong,
        Z::Io(e) => Error::Io(e),
        Z::FileNotFound => Error::Missing,
        other => Error::Archive(other.to_string()),
    }
}

fn seven_error(e: sevenz_rust2::Error, given: bool) -> Error {
    use sevenz_rust2::Error as S;
    match e {
        S::PasswordRequired => Error::PasswordNeeded,
        S::MaybeBadPassword(_) if given => Error::PasswordWrong,
        S::MaybeBadPassword(_) => Error::PasswordNeeded,
        other => Error::Archive(other.to_string()),
    }
}

/// The pictures of a comic in reading order: by name, with the numbers in it read as numbers.
pub fn comic_pages(source: &Source, name: &str) -> Result<Vec<Entry>> {
    let mut pages = list(source, name, None, None)?;
    pages.retain(|e| matches!(e.kind, Kind::Image | Kind::Raster));
    pages.sort_by(|a, b| crate::listing::natural(&a.path, &b.path));
    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> Source {
        Source::path(format!("{}/../../tests/fixtures/files/{name}", env!("CARGO_MANIFEST_DIR")))
    }

    #[test]
    fn a_zip_lists_and_reads() {
        let zip = fixture("archive.zip");
        let all = list(&zip, "archive.zip", None, None).unwrap();
        assert!(!all.is_empty());
        for e in all.iter().filter(|e| !e.encrypted) {
            let got = read(&zip, e.index, None);
            // Stored bytes under LZMA's number, put there to be refused
            if e.path == "private/table.dat" {
                assert!(got.is_err());
            } else {
                assert_eq!(got.unwrap().len() as u64, e.size, "{}", e.path);
            }
        }
    }

    #[test]
    fn deflate64_reads() {
        let zip = fixture("deflate64.zip");
        for e in list(&zip, "", None, None).unwrap() {
            assert_eq!(read(&zip, e.index, None).unwrap().len() as u64, e.size);
        }
    }

    #[test]
    fn a_locked_entry_asks_and_refuses() {
        let zip = fixture("locked.zip");
        let all = list(&zip, "", None, None).unwrap();
        let locked = all.iter().find(|e| e.encrypted).expect("an encrypted entry");
        assert!(matches!(read(&zip, locked.index, None), Err(Error::PasswordNeeded)));
        assert!(matches!(read(&zip, locked.index, Some("surely wrong")), Err(Error::PasswordWrong)));
    }

    #[test]
    fn names_in_old_code_pages_read_as_names() {
        for (file, script) in [("names-gbk.zip", '\u{4e00}'..='\u{9fff}'), ("names-cp866.zip", '\u{400}'..='\u{4ff}')] {
            let all = list(&fixture(file), "", None, None).unwrap();
            assert!(all.iter().any(|e| e.path.chars().any(|c| script.contains(&c))), "{file}: {all:?}");
        }
    }

    #[test]
    fn tar_and_gzip_read() {
        let mut b = tar::Builder::new(Vec::new());
        let mut h = tar::Header::new_gnu();
        h.set_size(5);
        h.set_mode(0o644);
        h.set_cksum();
        b.append_data(&mut h, "notes/hello.txt", &b"hello"[..]).unwrap();
        let tar = b.into_inner().unwrap();
        let gz = |bytes: &[u8]| {
            let mut z = flate2::read::GzEncoder::new(bytes, flate2::Compression::fast());
            let mut out = Vec::new();
            z.read_to_end(&mut out).unwrap();
            out
        };
        for bytes in [tar.clone(), gz(&tar)] {
            let s = Source::bytes(bytes);
            let all = list(&s, "a.tgz", None, None).unwrap();
            assert_eq!(all[0].path, "notes/hello.txt");
            assert_eq!(read(&s, all[0].index, None).unwrap(), b"hello");
        }
        let s = Source::bytes(gz(b"just one"));
        assert_eq!(list(&s, "log.txt.gz", None, None).unwrap()[0].path, "log.txt");
        assert_eq!(read(&s, 0, None).unwrap(), b"just one");
    }

    #[test]
    fn seven_zip_reads_and_locks() {
        use sevenz_rust2::{encoder_options::AesEncoderOptions, ArchiveEntry, ArchiveWriter, EncoderMethod};
        let make = |locked: bool| {
            let mut out = std::io::Cursor::new(Vec::new());
            let mut w = ArchiveWriter::new(&mut out).unwrap();
            if locked {
                w.set_content_methods(vec![AesEncoderOptions::new("key".into()).into(), EncoderMethod::LZMA2.into()]);
            }
            for (n, t) in [("a.txt", "first"), ("b/c.md", "second")] {
                w.push_archive_entry(ArchiveEntry::new_file(n), Some(t.as_bytes())).unwrap();
            }
            w.finish().unwrap();
            Source::bytes(out.into_inner())
        };
        let open = make(false);
        let all = list(&open, "", None, None).unwrap();
        assert_eq!(all[1].path, "b/c.md");
        assert_eq!(read(&open, all[1].index, None).unwrap(), b"second");
        let locked = make(true);
        // The list is hidden along with the files
        let i = list(&locked, "", None, Some("key")).unwrap()[1].index;
        assert_eq!(read(&locked, i, Some("key")).unwrap(), b"second");
        assert!(matches!(read(&locked, i, None), Err(Error::PasswordNeeded)));
        assert!(matches!(read(&locked, i, Some("no")), Err(Error::PasswordWrong)));
    }

    #[test]
    fn paths_never_climb_out() {
        assert_eq!(tidy("../../etc/passwd"), "etc/passwd");
        assert_eq!(tidy("a\\b//./c"), "a/b/c");
    }

    #[test]
    fn damage_is_an_error_and_not_a_panic() {
        let whole = std::fs::read(match fixture("archive.zip") { Source::Path(p) => p, _ => unreachable!() }).unwrap();
        for cut in (0..whole.len()).step_by(37) {
            let s = Source::bytes(whole[..cut].to_vec());
            if let Ok(all) = list(&s, "", None, None) {
                for e in all { let _ = read(&s, e.index, None); }
            }
        }
    }
}
