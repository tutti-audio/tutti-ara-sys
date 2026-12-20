//! Tells the crates that depend on this one where the ARA headers are, for a build that compiles C
//! against them (a test plug-in, a C shim): `DEP_ARA_INCLUDE` is the directory holding
//! `ARAInterface.h`, and `DEP_ARA_STUBS` the directory with stand-ins for the platform headers the SDK
//! names (`MacTypes.h`, CLAP's `clap.h`, `stddef.h` and `stdint.h` under `system/`), which a C compiler
//! that lacks them needs on its include path.

use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("cargo sets it"));
    println!(
        "cargo::metadata=include={}",
        manifest.join("include/ARA_API").display()
    );
    println!(
        "cargo::metadata=stubs={}",
        manifest.join("include/stubs").display()
    );
    println!("cargo::rerun-if-changed=include");
    println!("cargo::rerun-if-changed=build.rs");
}
