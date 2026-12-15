//! A debug build compiles Rune's uber shader from WGSL, and Naga's WGSL parser is recursive.
//! Windows gives the main thread 1 MiB of stack, which the parser can exceed before reaching its
//! own recursion limit, so the binary asks the MSVC linker for a 64 MiB main-thread reserve.
//! Rune's own workers use the same size for the same reason.
//!
//! A thread with a big stack is not an alternative: winit panics when the event loop is created
//! outside the main thread, so the main thread itself has to be big enough.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/STACK:67108864");
    }
}
