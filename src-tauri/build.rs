fn main() {
    // The library is only wanted by Android. MinGW builds it for Windows as well, exporting every
    // symbol there is, which is more than a DLL can hold.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows")
        && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu")
    {
        println!("cargo:rustc-link-arg-cdylib=-Wl,--exclude-all-symbols");
    }
    tauri_build::build()
}
