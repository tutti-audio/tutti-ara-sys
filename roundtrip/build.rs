//! Compiles the C99 test plug-in and the generated layout table with the platform's C compiler, against
//! the ARA headers as vendored (`vendor/ARA_API`, read in place) and the generator's stand-ins for
//! the platform headers the SDK names (`crates/tutti-ara-sys/include/stubs`).

use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let sdk = manifest.join("../vendor/ARA_API");
    assert!(
        sdk.join("ARAInterface.h").exists(),
        "{} is empty: run `git submodule update --init`",
        sdk.display()
    );

    let mut build = cc::Build::new();
    build
        .include(&sdk)
        .include(manifest.join("../crates/tutti-ara-sys/include/stubs"))
        .file("c/test_plugin.c")
        .file("c/layout_table.c")
        .warnings(false);
    // MSVC's C compiler takes the language level of its own default; every other compiler is asked
    // for the C99 the headers are written in.
    if !build.get_compiler().is_like_msvc() {
        build.std("c99");
    }
    build.compile("ara_test_plugin");

    println!("cargo:rerun-if-changed=c/test_plugin.c");
    println!("cargo:rerun-if-changed=c/layout_table.c");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../vendor/ARA_API");
    println!("cargo:rerun-if-changed=../generator/stubs");
}
