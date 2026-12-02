fn main() {
    windows_resource();
    delay_load();
}

/// WinHTTP and CNG are only used by the `--update` process: loading them on first call keeps them out of the
/// tray process. Only the MSVC linker knows `/DELAYLOAD`.
fn delay_load() {
    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    if !(windows && msvc) {
        return;
    }
    println!("cargo:rustc-link-lib=delayimp");
    println!("cargo:rustc-link-arg-bins=/DELAYLOAD:winhttp.dll");
    println!("cargo:rustc-link-arg-bins=/DELAYLOAD:bcrypt.dll");
}

/// Puts the icon and the version number into the .exe. The release workflow passes the number in
/// `APP_VERSION`; other builds use the one in Cargo.toml.
fn windows_resource() {
    println!("cargo:rerun-if-env-changed=APP_VERSION");
    println!("cargo:rerun-if-changed=assets/app.ico");
    let release = std::env::var("APP_VERSION").ok().filter(|v| !v.is_empty());
    // Lets the program know it is a release build (`option_env!("APP_VERSION")`).
    if let Some(release) = &release {
        println!("cargo:rustc-env=APP_VERSION={release}");
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let version = release.clone().unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    let mut parts = version.split('.').map(|part| part.parse::<u16>().unwrap_or_else(|_| panic!("invalid version '{version}'")));
    // Four 16-bit numbers; the missing ones are zero.
    let packed = (0..4).fold(0u64, |all, _| (all << 16) | u64::from(parts.next().unwrap_or(0)));

    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("assets/app.ico")
        .set("ProductName", "Claude Code ARGB Status")
        .set("FileDescription", "Claude Code ARGB Status")
        .set("FileVersion", &version)
        .set("ProductVersion", &version)
        .set_version_info(winresource::VersionInfo::FILEVERSION, packed)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, packed);
    if let Err(e) = resource.compile() {
        // A release must carry both; a local build may lack the GNU tools.
        let msvc = std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
        assert!(!msvc && release.is_none(), "icon and version resource: {e}");
        println!("cargo:warning=icon and version left out of the .exe: {e}");
    }
}
