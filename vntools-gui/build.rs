//! Puts the icon and the version in the Windows program.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/vntools.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resources = winresource::WindowsResource::new();
    resources
        .set_icon("assets/vntools.ico")
        .set("ProductName", "VNTools")
        .set("FileDescription", "VNTools")
        .set("LegalCopyright", "Yamato6, MIT license");
    if let Err(e) = resources.compile() {
        panic!("could not put the resources in the program: {e}");
    }
}
