//! The repository's own invariants: the vendored SDK is the one the pin names, the notices name it,
//! and a 32-bit build is refused.

use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn pin(key: &str) -> String {
    read("sdk-pin.txt")
        .lines()
        .find_map(|line| line.strip_prefix(key)?.strip_prefix(' '))
        .unwrap_or_else(|| panic!("sdk-pin.txt has no {key}"))
        .trim()
        .to_string()
}

fn git(args: &[&str]) -> String {
    let out = Command::new("git")
        .args(args)
        .current_dir(root())
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// The commit the repository records for `vendor/ARA_API` (the gitlink) is the pinned one, and so
/// is the checkout: a submodule moved without the pin, or the pin without the submodule, fails.
#[test]
fn the_submodule_is_pinned_to_the_release_commit() {
    let commit = pin("commit");
    assert_eq!(commit.len(), 40);
    let tree = git(&["ls-tree", "HEAD", "vendor/ARA_API"]);
    assert!(
        tree.starts_with("160000 commit "),
        "vendor/ARA_API is not a gitlink: {tree}"
    );
    assert!(
        tree.contains(&commit),
        "the gitlink {tree} is not the pinned {commit}"
    );
    assert_eq!(
        git(&["-C", "vendor/ARA_API", "rev-parse", "HEAD"]),
        commit,
        "checkout"
    );
    assert_eq!(pin("tag"), format!("releases/{}", pin("version")));
}

#[test]
fn the_notices_name_the_pinned_sdk() {
    let (tag, commit) = (pin("tag"), pin("commit"));
    for file in [
        "NOTICE",
        "crates/tutti-ara-sys/NOTICE",
        "crates/tutti-ara-sys/src/bindings.rs",
    ] {
        let text = read(file);
        assert!(text.contains(&tag), "{file} does not name {tag}");
        assert!(text.contains(&commit), "{file} does not name {commit}");
    }
}

#[test]
fn the_bindings_carry_the_sdk_licence_notice_in_their_header() {
    let header: String = read("crates/tutti-ara-sys/src/bindings.rs")
        .lines()
        .take_while(|line| line.starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(header.contains("Copyright"), "{header}");
    assert!(header.contains("Celemony Software GmbH"));
    assert!(header.contains("Apache License, Version 2.0"));
    assert!(header.contains("MODIFIED") || header.contains("modified"));
}

#[test]
fn the_licence_copies_in_the_crate_are_the_ones_at_the_root() {
    for file in ["LICENSE-APACHE", "LICENSE-MIT", "NOTICE"] {
        assert_eq!(
            read(file),
            read(&format!("crates/tutti-ara-sys/{file}")),
            "{file}"
        );
    }
}

#[test]
fn the_headers_the_crate_ships_are_the_submodules() {
    for file in [
        "ARAAudioFileChunks.h",
        "ARAAudioUnit.h",
        "ARACLAP.h",
        "ARAInterface.h",
        "ARAVST3.h",
    ] {
        assert_eq!(
            std::fs::read(root().join("vendor/ARA_API").join(file)).unwrap(),
            std::fs::read(
                root()
                    .join("crates/tutti-ara-sys/include/ARA_API")
                    .join(file)
            )
            .unwrap(),
            "{file}"
        );
    }
}

#[test]
fn the_readme_says_what_it_may_and_nothing_more() {
    for file in ["README.md", "crates/tutti-ara-sys/README.md"] {
        let text = read(file);
        assert!(text.contains(
            "Rust bindings to the ARA Audio Random Access API by Celemony Software GmbH"
        ));
        assert!(text.contains("trademark of Celemony Software GmbH"));
        let lower = text.to_lowercase();
        for banned in [
            "ara compatible",
            "ara-compatible",
            "ara certified",
            "ara-certified",
            "![",
            "<img",
        ] {
            assert!(!lower.contains(banned), "{file} says `{banned}`");
        }
    }
}

/// A 32-bit target is refused with a message, not given wrong layouts. Needs the target installed
/// (`rust-toolchain.toml` lists it) and runs `cargo check` of the crate for it.
#[test]
fn a_32_bit_build_is_refused() {
    let target_dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("wasm32-check");
    let out = Command::new(env!("CARGO"))
        .args([
            "check",
            "-p",
            "tutti-ara-sys",
            "--target",
            "wasm32-unknown-unknown",
            "--offline",
        ])
        .env("CARGO_TARGET_DIR", &target_dir)
        .current_dir(root())
        .output()
        .expect("cargo runs");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "a 32-bit build must fail:\n{stderr}");
    assert!(
        stderr.contains("64-bit"),
        "the failure is the crate's own message:\n{stderr}"
    );
    assert!(
        !stderr.contains("can't find crate for `core`"),
        "the target is not installed:\n{stderr}"
    );
}
