<p align="center"><img src="branding/icons/png/vedora-256.png" width="112" alt=""></p>
<h1 align="center">Vedora</h1>
<p align="center"><b>Every document. One simple view.</b><br>A document reader for Android, Linux and Windows, written in Rust.</p>

Vedora opens almost any file you are sent, in one app and without a connection. It has no account, no ads and no
tracking, and on Android it does not even ask for internet access.

<p align="center"><img src="docs/images/tour.gif" width="800" alt="Opening a PDF, a spreadsheet, a presentation and a book in Vedora, one after another"></p>

## Download

| | |
| --- | --- |
| Android 8 or later, 64-bit | [APK](https://github.com/yovaraj-collab/vedora/releases/download/vedora/Vedora_1.0.4.apk) |
| Windows 10 or 11, 64-bit | [Installer](https://github.com/yovaraj-collab/vedora/releases/download/vedora/Vedora_1.0.3_windows-setup.zip) or [portable](https://github.com/yovaraj-collab/vedora/releases/download/vedora/Vedora_1.0.3_windows-portable.zip), each in a zip to extract first |
| Linux, 64-bit | [.deb](https://github.com/yovaraj-collab/vedora/releases/download/vedora/Vedora_1.0.1_amd64.deb) for Debian, Ubuntu and Mint, or [.rpm](https://github.com/yovaraj-collab/vedora/releases/download/vedora/Vedora-1.0.1-1.x86_64.rpm) for Fedora and openSUSE |

## See it work

**Read at night, and find a word.** Night mode turns the paper dark, and the search steps from one match to the next.

<p align="center"><img src="docs/images/pdf.gif" width="800" alt="A PDF turned to night mode and back, then searched for the word loans"></p>

**Zoom to the place you point at.** Pinch on a touchscreen or a Windows touchpad, or hold Ctrl and turn the wheel.

<p align="center"><img src="docs/images/word.gif" width="800" alt="Zooming into a Word document and back out"></p>

**Look inside a ZIP without unpacking it.** An archive opens like a folder, and its files open from there.

<p align="center"><img src="docs/images/zip.gif" width="800" alt="Opening notes, a spreadsheet and a 3D model from inside a ZIP archive"></p>

**Turn a 3D model, and read on your phone.**

<p align="center">
  <img src="docs/images/stl.gif" width="560" alt="Turning a 3D model of a gear">
  <img src="docs/images/android.gif" width="217" alt="Vedora on an Android phone, showing one kind of document after another">
</p>

## What it opens

| | |
| --- | --- |
| Documents | PDF, DOCX, DOC, ODT, RTF, EPUB |
| Spreadsheets | XLSX, XLS, XLSB, XLSM, ODS, CSV, TSV |
| Presentations | PPTX, PPSX, and PPT as an outline |
| Text | Markdown, HTML, JSON, XML, subtitles, logs and source code, in any common encoding |
| Pictures | PNG, JPEG, GIF, WebP, SVG, BMP, TIFF, ICO |
| Sound and video | whatever the system's web view plays, such as MP3, WAV, MP4 and WebM |
| 3D and CAD | STL and DXF |
| Archives | ZIP, 7z, TAR, TGZ and GZ, opened as folders, with passwords; CBZ comics page by page |

It also finds words in a document, remembers your page, follows a table of contents, has a night mode that leaves
photographs alone, and opens password protected PDF, Excel and ZIP files.

It does not open HEIC photographs, RAR archives, binary DXF, or books locked by a shop (DRM). It is a reader, so it
changes nothing.

## Build it

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) and
[Tauri's system packages](https://tauri.app/start/prerequisites/).

```sh
npm install
npm run dev        # run it
npm run build      # installers, in target/release/bundle
npm run android    # an APK and an AAB, with the Android SDK and NDK installed
npm test
```

[docs/BUILDING.md](docs/BUILDING.md) has the details, including signing for Google Play.

## How it is put together

| | |
| --- | --- |
| `crates/vedora-core` | Rust with no window: what a file is, archives, comics, text encodings, recent files |
| `src-tauri` | the app: commands, the protocol documents are served by, and the Android project in `gen/android` |
| `ui` | the shell: home, folders, the toolbar |
| `viewer` | one page for each kind of document, run in a frame that can reach that document and nothing else |

A document is untrusted. Its page is on another origin from the shell, has no access to Rust, is held to a strict
content policy, and is answered only for the file on screen.

## Versions

[CHANGELOG.md](CHANGELOG.md) lists what changed in each one.

## Credits

Made by [Yova](https://www.linkedin.com/in/yovaraj). Website: [yova.gamer.gd/vedora](https://yova.gamer.gd/vedora/).

Vedora is based on [Gander](https://github.com/mokshablr/gander) by Arjun Maniyani: see
[docs/FROM-GANDER.md](docs/FROM-GANDER.md) for what came from it. Every library in it is credited in
[viewer/licences.md](viewer/licences.md), which is also in the app under Settings.

[MIT licence](LICENSE) · [Privacy](PRIVACY.md) · [Terms](TERMS.md)
