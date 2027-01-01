//! Gives the program its icon, its manifest and what Explorer says about it.
fn main() {
    println!("cargo:rerun-if-changed=res");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("res/fliplook.ico")
        .set_manifest_file("res/fliplook.manifest")
        .set("ProductName", "FlipLook")
        .set("FileDescription", "FlipLook")
        .set("CompanyName", "FlipLook")
        .set("OriginalFilename", "fliplook.exe")
        .set("InternalName", "fliplook")
        .set("LegalCopyright", "Based on Smooth, (C) Smooth contributors, GPL-3.0");
    if let Err(e) = r.compile() {
        // The program works without it, for those who build without the resource compiler.
        println!("cargo:warning=no icon: {e}");
    }
}
