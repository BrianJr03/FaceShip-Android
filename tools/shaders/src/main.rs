//! Compiles `crates/render/shaders/*.wgsl` to SPIR-V next to the source.
//!
//! The renderer embeds the compiled `.spv`, so building the game needs no shader compiler.
//! Run `cargo run -p sb4-shaders` after editing a shader; `cargo test -p sb4-shaders` fails
//! while a compiled shader is out of date.

use std::path::{Path, PathBuf};

pub fn shader_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../crates/render/shaders")
}

/// The shaders: WGSL source and the SPIR-V file compiled from it.
pub fn shaders() -> Vec<(PathBuf, PathBuf)> {
    let dir = shader_dir();
    ["uber", "copy"].iter().map(|name| (dir.join(format!("{name}.wgsl")), dir.join(format!("{name}.spv")))).collect()
}

pub fn compile(source: &str) -> Result<Vec<u8>, String> {
    let module = naga::front::wgsl::parse_str(source).map_err(|e| e.emit_to_string(source))?;
    let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
        .validate(&module)
        .map_err(|e| e.emit_to_string(source))?;
    let options = naga::back::spv::Options {
        lang_version: (1, 3),
        // No automatic y flip: the shader writes Vulkan clip space itself.
        flags: naga::back::spv::WriterFlags::FORCE_POINT_SIZE | naga::back::spv::WriterFlags::LABEL_VARYINGS,
        // Use the group/binding numbers written in the shader.
        fake_missing_bindings: true,
        ..Default::default()
    };
    let words = naga::back::spv::write_vec(&module, &info, &options, None).map_err(|e| e.to_string())?;
    Ok(words.iter().flat_map(|w| w.to_le_bytes()).collect())
}

fn main() {
    let mut failed = false;
    for (wgsl, spv) in shaders() {
        let source = std::fs::read_to_string(&wgsl).unwrap_or_else(|e| panic!("{}: {e}", wgsl.display()));
        match compile(&source) {
            Ok(bytes) => {
                std::fs::write(&spv, &bytes).unwrap_or_else(|e| panic!("{}: {e}", spv.display()));
                println!("{} -> {} ({} bytes)", wgsl.display(), spv.display(), bytes.len());
            }
            Err(e) => {
                eprintln!("{}:\n{e}", wgsl.display());
                failed = true;
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiled_shaders_are_up_to_date() {
        for (wgsl, spv) in shaders() {
            let source = std::fs::read_to_string(&wgsl).unwrap();
            let fresh = compile(&source).unwrap();
            let saved = std::fs::read(&spv).unwrap_or_default();
            assert!(fresh == saved, "{} is stale: run `cargo run -p sb4-shaders`", spv.display());
        }
    }
}
