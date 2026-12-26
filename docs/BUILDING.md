# Building Vedora

## Linux

```sh
sudo apt install libwebkit2gtk-4.1-dev librsvg2-dev build-essential patchelf rpm
npm install && npm run build
```

`target/release/bundle` then has a `.deb`, an `.rpm` and an AppImage. Sound and video play through GStreamer, so a
system without `gstreamer1.0-plugins-good` and `gstreamer1.0-libav` shows a message in place of the player.

## Windows

With the Visual Studio C++ build tools, `npm install` and `npm run build` give an installer in
`target\release\bundle\nsis`. It fetches Microsoft's WebView2 if the computer does not have it, which Windows 11
always does.

From Linux, with `mingw-w64` and `nsis` installed:

```sh
rustup target add x86_64-pc-windows-gnu
npm run build -- --target x86_64-pc-windows-gnu --bundles nsis
```

### Without a setup

`--features portable` builds a Vedora that keeps its data in a `Vedora data` folder beside itself, and offers to become
the default reader. `src-tauri/src/portable.rs` has all of it.

```sh
npm run tauri -- build --target x86_64-pc-windows-gnu --no-bundle --features portable
```

Ship `vedora.exe` with the `WebView2Loader.dll` next to it. A build with Microsoft's compiler does not need that file.

`tools/make-msix.py` packs what either of them built as an MSIX. For the Microsoft Store, give it the name and publisher
that Partner Center shows for the app; its own help says more.

## Android

Install the Android SDK (platform 37, build tools 37), an NDK and a JDK (17 or later), set `ANDROID_HOME` and `NDK_HOME`,
and:

```sh
rustup target add aarch64-linux-android
npm run android -- --apk --aab --target aarch64
```

That is 64-bit ARM, which nearly every phone and tablet in use has. Each further processor adds some 7 MB to the files,
though Google Play sends a phone only its own part. For 32-bit phones add `--target armv7`, and for emulators and Intel
Chromebooks `--target x86_64`, each with its Rust target (`armv7-linux-androideabi`, `x86_64-linux-android`).

The bundle is in `src-tauri/gen/android/app/build/outputs/bundle/universalRelease`.

### Signing

A release is signed if `src-tauri/gen/android/keystore.properties` exists. Git ignores it. Never commit it or the key.

```properties
storeFile=/somewhere/safe/vedora-upload.jks
storePassword=...
keyAlias=vedora
keyPassword=...
```

### A new version

Raise `version` in both `src-tauri/tauri.conf.json` and `Cargo.toml`. Google Play goes by the version code, which Tauri works out from it: 1.2.3 is 1002003.

## Changing a dependency

Run `python3 tools/crate-licences.py` afterwards. It rewrites the list of licences shown in the app.
