//! The part of Vedora that knows about files and nothing about windows: what a file is, how its
//! bytes are read, what is inside an archive, which code page a text is written in, and what is
//! remembered between openings. It has no user interface and no Tauri in it, so it is tested on
//! its own with `cargo test -p vedora-core`.

pub mod archive;
pub mod kind;
pub mod library;
pub mod listing;
pub mod raster;
pub mod serve;
pub mod source;
pub mod text;

pub use kind::Kind;
pub use source::Source;

/// Everything that can go wrong while reading a file, worded for the person reading it.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("The file could not be read: {0}")]
    Io(#[from] std::io::Error),
    #[error("This archive needs a password")]
    PasswordNeeded,
    #[error("That password did not work")]
    PasswordWrong,
    #[error("The archive is damaged or uses a feature Vedora cannot read: {0}")]
    Archive(String),
    #[error("The picture could not be read: {0}")]
    Picture(String),
    #[error("It is too large to open here ({0} MB)")]
    TooLarge(u64),
    #[error("It is no longer there")]
    Missing,
}

pub type Result<T> = std::result::Result<T, Error>;
