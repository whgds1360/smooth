//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    // Cargo stores the optional fourth Windows component as numeric build metadata.
    let version = env!("CARGO_PKG_VERSION").replace('+', ".");
    println!("cargo:rustc-env=SMOOTH_VERSION={version}");
    let mut parts = version.split('.');
    let number = (0..4).fold(0u64, |n, _| (n << 16) | u64::from(parts.next().unwrap_or("0").parse::<u16>().unwrap()));
    r.set("FileVersion", &version).set("ProductVersion", &version)
        .set_version_info(winresource::VersionInfo::FILEVERSION, number)
        .set_version_info(winresource::VersionInfo::PRODUCTVERSION, number);
    r.set_icon("res/smooth.ico").set_manifest_file("res/smooth.manifest").set("ProductName", "Smooth").set("FileDescription", "Smooth").set("LegalCopyright", "Smooth contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
