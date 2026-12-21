//! Embeds the app icon in the Windows exe. Needs the Windows SDK's resource compiler
//! (installed with the Visual Studio C++ build tools that Rust's MSVC toolchain uses).

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/zerodot.rc");
    println!("cargo:rerun-if-changed=assets/icon/zerodot.ico");
    // On other targets this does nothing; on Windows a missing compiler fails the build.
    embed_resource::compile("assets/icon/zerodot.rc", embed_resource::NONE)
        .manifest_required()
        .expect("embedding the app icon");
}
