# Changelog

What changed in each version of Vedora. Not every version came out for every system, so each one says where it did.

## 1.0.4 (2 January 2027)

For Android.

### Added

- The privacy policy can be read in the app, under Settings.

## 1.0.3 (26 December 2026)

For Windows: portable, setup and MSIX.

### Fixed

- Pinching on a laptop's touchpad zooms documents. A setting of the Windows web view could keep the pinch from them.
- A touchpad pinch keeps up with the fingers: spread to twice the distance, the document is twice the size.

### Changed

- "Open in another app" on Windows asks which app to use. Before, it could open the file in Vedora again where Vedora
  was the default. The portable version has had this since 1.0.2.

## 1.0.2 (26 December 2026)

For Android, and the first portable version for Windows.

### Added

- A portable version for Windows that needs no setup. It keeps recent files and settings in a folder beside itself.
- The portable version offers to become the default reader and opens the page of Windows Settings where you choose it.
  Its own settings can take Vedora off Windows' list again.
- Where Microsoft's WebView2 is missing, the portable version says so and offers the download.

### Changed

- The Android app is much smaller: the APK went from 52 MB to 8 MB.
- The Android app now needs a 64-bit ARM processor, which nearly every current phone has. Old 32-bit phones and Intel
  Chromebooks can no longer install it.

## 1.0.1 (26 December 2026)

For Android, Windows and Linux.

### Added

- An MSIX package for Windows.

### Fixed

- Zooming a Word document on a phone. The page follows the fingers, no longer jumps when they lift, and can be scrolled
  to its left edge.
- The same fault in PowerPoint and OpenDocument files, and in comics.

### Changed

- The Windows setup comes in a zip.

## 1.0.0 (26 December 2026)

The first version, for Android, Windows and Linux.

- Opens PDF, Word, Excel, PowerPoint, OpenDocument, RTF, EPUB, Markdown, HTML, text and code, pictures, sound, video,
  STL models, DXF drawings, ZIP, 7z and TAR archives, and CBZ comics.
- Finds words in a document, remembers your page, follows a table of contents and has a night mode.
- Opens password protected PDF, Excel and ZIP files.
- Keeps recent files and the folders you add.
- On Android, opens files from other apps through "Open with" and Share, and prints.
- Works offline, with no account, ads or tracking.
- Based on [Gander](https://github.com/mokshablr/gander) by Arjun Maniyani, with a new core in Rust.
