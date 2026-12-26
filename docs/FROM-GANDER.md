# What came from Gander

Vedora is based on [Gander](https://github.com/mokshablr/gander) by Arjun Maniyani, under the MIT licence in
[GANDER-LICENSE](GANDER-LICENSE), at commit `a7d23bc442332d4c330205339bef27df0db36184`.

Gander is an Android app in Kotlin. Its document pages, in `viewer/`, are the part Vedora builds on. The app around
them is new, and in Rust.

| | Gander | Vedora |
| --- | --- | --- |
| Platforms | Android | Android, Linux and Windows |
| App | Kotlin | Rust, with Tauri |
| Archives, comics, file kinds, text encodings | Kotlin | Rust, in `crates/vedora-core` |
| PDF, Word, Excel, PowerPoint, EPUB, Markdown, HTML, models, drawings | `viewer/` | the same pages, changed as below |
| Pictures, audio, video, comics | Android views | new pages: `image`, `media`, `comic` |

## Changes to Gander's pages

- They are served from an origin of their own, by `src-tauri/src/protocol.rs`, rather than from an Android asset loader.
- Zoom, printing, links and shortcuts are in the new `vedora.js`, since a desktop web view does not pinch a page for them.
- PDF pages are laid out at one width and scaled, so zoom works with a mouse wheel, a trackpad, buttons and fingers.
- PDF night mode has a second way to turn a page over, for WebKit on Linux, whose canvas has no filters.
- Names, colours and the few words on screen are Vedora's.
- The simple PDF view for very old Android web views is gone, since Vedora starts at Android 8.
