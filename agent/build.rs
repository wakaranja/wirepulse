//! On Windows, load Npcap's wpcap.dll lazily, so the agent starts (in sockets-only mode) even
//! where Npcap isn't installed, and finds the DLL in System32\Npcap where Npcap puts it.
fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    if target.ends_with("windows-msvc") {
        println!("cargo:rustc-link-arg=/DELAYLOAD:wpcap.dll");
        println!("cargo:rustc-link-lib=delayimp");
    } else if target.ends_with("windows-gnu") {
        // windows/libwpcap.a is a delay-load import library made by scripts/build-windows.sh.
        println!("cargo:rustc-link-arg=-ldelayimp");
    }
}
