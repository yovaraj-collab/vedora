//! Where a document's bytes come from: a file on disk, a file descriptor another app handed over
//! on Android, or an entry read out of an archive into memory.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use sha2::{Digest, Sha256};

use crate::{Error, Result};

/// The most that is ever read into memory in one piece.
pub const MOST_IN_MEMORY: u64 = 1024 * 1024 * 1024;

/// How much of a file its format and its fingerprint are read from.
pub const HEAD: usize = 64 * 1024;

#[derive(Clone, Debug)]
pub enum Source {
    Path(PathBuf),
    /// An open, seekable file with no path of its own, as Android hands them over.
    Open(Arc<Mutex<File>>),
    Bytes(Arc<Vec<u8>>),
}

/// Both halves of what an archive reader asks of its input.
pub trait ReadSeek: Read + Seek + Send {}
impl<T: Read + Seek + Send> ReadSeek for T {}

impl Source {
    pub fn path(path: impl AsRef<Path>) -> Self {
        Source::Path(path.as_ref().to_path_buf())
    }

    pub fn bytes(bytes: Vec<u8>) -> Self {
        Source::Bytes(Arc::new(bytes))
    }

    /// Takes over an open file. One that cannot seek, such as a pipe from an app that streams an
    /// attachment, is read into memory, since every viewer needs to go back and forth in it.
    pub fn open(mut file: File) -> Result<Self> {
        if file.seek(SeekFrom::End(0)).is_ok() && file.seek(SeekFrom::Start(0)).is_ok() {
            return Ok(Source::Open(Arc::new(Mutex::new(file))));
        }
        let mut all = Vec::new();
        file.take(MOST_IN_MEMORY + 1).read_to_end(&mut all)?;
        if all.len() as u64 > MOST_IN_MEMORY {
            return Err(Error::TooLarge(MOST_IN_MEMORY >> 20));
        }
        Ok(Source::bytes(all))
    }

    pub fn len(&self) -> Result<u64> {
        Ok(match self {
            Source::Path(p) => std::fs::metadata(p)?.len(),
            Source::Open(f) => {
                let mut f = f.lock().unwrap_or_else(|e| e.into_inner());
                f.seek(SeekFrom::End(0))?
            }
            Source::Bytes(b) => b.len() as u64,
        })
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    /// Up to `len` bytes from `start`, fewer only at the end of the file.
    pub fn read_at(&self, start: u64, len: usize) -> Result<Vec<u8>> {
        fn from(f: &mut File, start: u64, len: usize) -> Result<Vec<u8>> {
            f.seek(SeekFrom::Start(start))?;
            // Grown as it is read, so a length that is wrong does not reserve memory for it
            let mut out = Vec::with_capacity(len.min(8 << 20));
            f.take(len as u64).read_to_end(&mut out)?;
            Ok(out)
        }
        match self {
            Source::Path(p) => from(&mut File::open(p)?, start, len),
            Source::Open(f) => from(&mut f.lock().unwrap_or_else(|e| e.into_inner()), start, len),
            Source::Bytes(b) => {
                let from = (start.min(b.len() as u64)) as usize;
                let to = from.saturating_add(len).min(b.len());
                Ok(b[from..to].to_vec())
            }
        }
    }

    pub fn head(&self) -> Result<Vec<u8>> {
        self.read_at(0, HEAD)
    }

    pub fn read_all(&self) -> Result<Vec<u8>> {
        let len = self.len()?;
        if len > MOST_IN_MEMORY {
            return Err(Error::TooLarge(len >> 20));
        }
        self.read_at(0, len as usize)
    }

    /// A reader of its own over the whole file, for the archive readers.
    pub fn reader(&self) -> Result<Box<dyn ReadSeek>> {
        Ok(match self {
            Source::Path(p) => Box::new(std::io::BufReader::new(File::open(p)?)),
            Source::Open(_) => Box::new(std::io::BufReader::new(Window { source: self.clone(), at: 0 })),
            Source::Bytes(b) => Box::new(std::io::Cursor::new(Shared(b.clone()))),
        })
    }

    /// What a document is remembered by: its first bytes and its length, never its name or place,
    /// so that a file moved or renamed still opens where it was left.
    pub fn fingerprint(&self) -> Result<String> {
        let mut hash = Sha256::new();
        hash.update(self.head()?);
        hash.update(self.len()?.to_le_bytes());
        Ok(hash.finalize().iter().take(16).map(|b| format!("{b:02x}")).collect())
    }
}

/// A reader with a position of its own over a file several readers share.
struct Window {
    source: Source,
    at: u64,
}

impl Read for Window {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let got = self.source.read_at(self.at, buf.len()).map_err(std::io::Error::other)?;
        buf[..got.len()].copy_from_slice(&got);
        self.at += got.len() as u64;
        Ok(got.len())
    }
}

impl Seek for Window {
    fn seek(&mut self, to: SeekFrom) -> std::io::Result<u64> {
        let at = match to {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.at.checked_add_signed(n),
            SeekFrom::End(n) => self.source.len().map_err(std::io::Error::other)?.checked_add_signed(n),
        };
        self.at = at.ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
        Ok(self.at)
    }
}

struct Shared(Arc<Vec<u8>>);
impl AsRef<[u8]> for Shared {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn every_kind_of_source_reads_alike() {
        let mut f = tempfile::tempfile().unwrap();
        f.write_all(b"0123456789").unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, b"0123456789").unwrap();
        for s in [Source::open(f).unwrap(), Source::path(&path), Source::bytes(b"0123456789".to_vec())] {
            assert_eq!(s.len().unwrap(), 10);
            assert_eq!(s.read_at(3, 4).unwrap(), b"3456");
            assert_eq!(s.read_at(8, 40).unwrap(), b"89");
            assert_eq!(s.read_at(90, 4).unwrap(), b"");
            let mut r = s.reader().unwrap();
            r.seek(SeekFrom::End(-2)).unwrap();
            let mut end = String::new();
            r.read_to_string(&mut end).unwrap();
            assert_eq!(end, "89");
        }
    }

    #[test]
    fn a_fingerprint_follows_the_bytes_and_not_the_name() {
        let a = Source::bytes(b"same".to_vec()).fingerprint().unwrap();
        assert_eq!(a, Source::bytes(b"same".to_vec()).fingerprint().unwrap());
        assert_ne!(a, Source::bytes(b"other".to_vec()).fingerprint().unwrap());
        assert_eq!(a.len(), 32);
    }
}
