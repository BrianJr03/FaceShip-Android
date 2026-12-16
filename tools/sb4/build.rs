//! Puts a release's source inside `sb4` when `SB4_SETUP_SOURCE` names a zip of it (made with
//! `git archive --format=zip <tag>`): that program is then the release's setup program, and
//! started with nothing it unpacks and builds Starship (`src/setup.rs`). Built without it, `sb4`
//! is the checkout's own tool, as it always was.

fn main() {
    println!("cargo::rustc-check-cfg=cfg(setup_source)");
    println!("cargo::rerun-if-env-changed=SB4_SETUP_SOURCE");
    let Some(source) = std::env::var_os("SB4_SETUP_SOURCE").filter(|s| !s.is_empty()) else { return };
    let source = std::path::PathBuf::from(source);
    println!("cargo::rerun-if-changed={}", source.display());
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("cargo sets OUT_DIR")).join("source.zip");
    std::fs::copy(&source, &out).unwrap_or_else(|e| panic!("SB4_SETUP_SOURCE: {}: {e}", source.display()));
    println!("cargo::rustc-cfg=setup_source");
}
