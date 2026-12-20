//! Generates `tutti-ara-sys`'s bindings from the ARA SDK headers.
//!
//! ```text
//! cargo run -p tutti-ara-sys-generator -- <ARA_API dir> <out file>
//! ```
//!
//! `<ARA_API dir>` is the `Celemony/ARA_API` checkout (the directory holding `ARAInterface.h`).
//! The headers are parsed with libclang once for each target in [`targets`]: as C99, with
//! no system header: `stubs/system` stands in for `stddef.h` and `stdint.h` and `stubs/` for the
//! platform headers the SDK's name (`MacTypes.h`, CLAP's `clap.h`).

mod clang;
mod model;
mod parse;
mod print;
mod scan;
mod targets;

use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

use clang::{Language, TranslationUnit};
use model::{Constant, Location, Model, Type, Value, Variants};
use targets::TARGETS;

/// The pin of the SDK: `sdk-pin.txt` at the root of the repository, which a test and CI hold to
/// the submodule.
const SDK_PIN: &str = include_str!("../../sdk-pin.txt");

/// The value of a key of `sdk-pin.txt`.
fn pin(key: &str) -> &'static str {
    SDK_PIN
        .lines()
        .filter(|line| !line.starts_with('#'))
        .find_map(|line| line.strip_prefix(key)?.strip_prefix(' '))
        .unwrap_or_else(|| panic!("sdk-pin.txt has no `{key}`"))
        .trim()
}

/// The headers the bindings are generated from, parsed as C in this order.
const C_HEADERS: [&str; 4] = [
    "ARAInterface.h",
    "ARAAudioFileChunks.h",
    "ARAAudioUnit.h",
    "ARACLAP.h",
];
/// The header read as text for its plain constants (its classes are C++ over the VST3 SDK).
const VST3_HEADER: &str = "ARAVST3.h";

/// The libclang major version the bindings are generated with: another major may order or spell
/// things differently, so it is refused.
const LIBCLANG_MAJOR: u32 = 22;

/// The major version in a `clang version 22.1.8 (...)` string.
fn libclang_major(version: &str) -> Option<u32> {
    let rest = version.split("version ").nth(1)?;
    rest.split('.').next()?.trim().parse().ok()
}

/// The two lines of a header's `\copyright` block: the holder's notice and the co-developer's.
fn copyright_lines(header: &str) -> Result<Vec<String>, String> {
    let mut lines = header.lines();
    while let Some(line) = lines.next() {
        if let Some(copyright) = line.split("\\copyright").nth(1) {
            let mut notice = vec![copyright.trim().to_string()];
            if let Some(next) = lines.next() {
                notice.push(next.trim_start_matches(['/', '!']).trim().to_string());
            }
            return Ok(notice);
        }
    }
    Err("ARAInterface.h has no `\\copyright` line".to_string())
}

/// The keys of `ARAAudioFileChunks.h`: the C++ branch is the whole set, the C branch is checked
/// against it and may only lack keys, never differ.
fn reconcile_keys(
    c_keys: &[parse::XmlKey],
    cxx_keys: Vec<parse::XmlKey>,
) -> Result<(Vec<parse::XmlKey>, Vec<String>), String> {
    if cxx_keys.is_empty() {
        return Err("the C++ branch of ARAAudioFileChunks.h has no kARAXMLName_ key".to_string());
    }
    for key in c_keys {
        match cxx_keys.iter().find(|k| k.name == key.name) {
            Some(cxx) if cxx.value == key.value => {}
            Some(cxx) => {
                return Err(format!(
                    "{} is {:?} in the C branch and {:?} in the C++ branch",
                    key.name, key.value, cxx.value
                ));
            }
            None => {
                return Err(format!(
                    "{} is in the C branch of ARAAudioFileChunks.h and not in its C++ branch",
                    key.name
                ));
            }
        }
    }
    let lacking = cxx_keys
        .iter()
        .filter(|k| !c_keys.iter().any(|c| c.name == k.name))
        .map(|k| k.name.clone())
        .collect();
    Ok((cxx_keys, lacking))
}

fn generate(sdk: &Path) -> Result<String, Box<dyn Error>> {
    // Layouts and bit orders are read from a little-endian libclang's view of the headers;
    // every supported target is little-endian.
    if !cfg!(target_endian = "little") {
        return Err("the generator runs on a little-endian host only".into());
    }
    let (sdk_version, sdk_tag, sdk_commit) = (pin("version"), pin("tag"), pin("commit"));
    let version = fs::read_to_string(sdk.join("ARA_Version.cmake"))?;
    let [major, minor, patch] = sdk_version.split('.').collect::<Vec<_>>()[..] else {
        return Err(format!("the pinned version {sdk_version} is not major.minor.patch").into());
    };
    let expected = [
        format!("set(ARA_MAJOR_VERSION {major})"),
        format!("set(ARA_MINOR_VERSION {minor})"),
        format!("set(ARA_PATCH_VERSION {patch})"),
    ];
    if let Some(missing) = expected
        .iter()
        .find(|line| !version.contains(line.as_str()))
    {
        return Err(format!(
            "{} is not the SDK {sdk_version} ({sdk_tag}): ARA_Version.cmake has no `{missing}`",
            sdk.display()
        )
        .into());
    }
    let interface = fs::read_to_string(sdk.join("ARAInterface.h"))?;
    let copyright = copyright_lines(&interface)?;
    let vst3 = fs::read_to_string(sdk.join(VST3_HEADER))?;
    let vst3_constants = scan::scan_vst3(&vst3, VST3_HEADER)?;

    let stubs = Path::new(env!("CARGO_MANIFEST_DIR")).join("stubs");
    let include = [sdk.canonicalize()?, stubs.clone()];
    let system = [stubs.join("system")];
    let mut c_source = String::new();
    for name in C_HEADERS {
        writeln!(c_source, "#include \"{name}\"")?;
    }
    let cxx_source = "#include \"ARAAudioFileChunks.h\"\n";

    clang_sys::load()?;
    let libclang = clang::clang_version();
    if libclang_major(&libclang) != Some(LIBCLANG_MAJOR) {
        return Err(format!(
            "the bindings are generated with libclang {LIBCLANG_MAJOR}, found `{libclang}`: set \
             LIBCLANG_PATH to a libclang {LIBCLANG_MAJOR}"
        )
        .into());
    }

    let mut model: Option<Model> = None;
    let mut lacking_in_c: Vec<String> = Vec::new();
    for (id, target) in TARGETS.iter().enumerate() {
        eprintln!("parsing for {}", target.clang);
        let unit = TranslationUnit::new(&c_source, Language::C, &include, &system, target.clang)
            .map_err(|e| format!("{}: {e}", target.clang))?;
        let parsed =
            parse::parse(&unit.cursor(), id).map_err(|e| format!("{}: {e}", target.clang))?;
        let cxx_unit =
            TranslationUnit::new(cxx_source, Language::Cxx, &include, &system, target.clang)
                .map_err(|e| format!("{} (C++): {e}", target.clang))?;
        let cxx_keys = parse::parse_cxx_keys(&cxx_unit.cursor())
            .map_err(|e| format!("{} (C++): {e}", target.clang))?;
        let (keys, lacking) = reconcile_keys(&parsed.c_keys, cxx_keys)
            .map_err(|e| format!("{}: {e}", target.clang))?;
        lacking_in_c = lacking;

        let mut this = parsed.model;
        for key in keys {
            this.constants.push(Constant {
                name: key.name,
                type_: Type::Void,
                value: Variants::single(id, Value::Str(key.value)),
                location: key.location,
            });
        }
        for (name, value, location) in &vst3_constants {
            this.constants.push(Constant {
                name: name.clone(),
                type_: Type::Void,
                value: Variants::single(id, value.clone()),
                location: Location {
                    file: location.file.clone(),
                    line: location.line,
                },
            });
        }
        this.sort();
        match &mut model {
            None => model = Some(this),
            Some(model) => model
                .merge(this)
                .map_err(|e| format!("{}: {e}", target.clang))?,
        }
    }
    let model = model.expect("there is a target");
    model.validate()?;

    let mut out = String::new();
    writeln!(
        out,
        "// @generated by tutti-ara-sys-generator from the ARA SDK {sdk_version} headers"
    )?;
    writeln!(
        out,
        "// (Celemony/ARA_API, tag {sdk_tag}, commit {sdk_commit}). Do not edit: regenerate with"
    )?;
    writeln!(
        out,
        "// `cargo run -p tutti-ara-sys-generator --locked -- vendor/ARA_API crates/tutti-ara-sys/src/bindings.rs`."
    )?;
    writeln!(out, "//")?;
    writeln!(
        out,
        "// This file is a derivative of the ARA SDK headers (ARAInterface.h, ARAAudioFileChunks.h,"
    )?;
    writeln!(
        out,
        "// ARAAudioUnit.h, ARACLAP.h, ARAVST3.h), which carry this notice:"
    )?;
    writeln!(out, "//")?;
    for line in &copyright {
        writeln!(out, "//   {line}")?;
    }
    writeln!(
        out,
        "//   Licensed under the Apache License, Version 2.0 (the \"License\"); you may not use this file"
    )?;
    writeln!(
        out,
        "//   except in compliance with the License. You may obtain a copy of the License at"
    )?;
    writeln!(out, "//")?;
    writeln!(out, "//     http://www.apache.org/licenses/LICENSE-2.0")?;
    writeln!(out, "//")?;
    writeln!(
        out,
        "//   Unless required by applicable law or agreed to in writing, software distributed under the"
    )?;
    writeln!(
        out,
        "//   License is distributed on an \"AS IS\" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND,"
    )?;
    writeln!(
        out,
        "//   either express or implied. See the License for the specific language governing permissions"
    )?;
    writeln!(out, "//   and limitations under the License.")?;
    writeln!(out, "//")?;
    writeln!(
        out,
        "// MODIFIED: the declarations of those headers are translated from C and C++ to Rust (names"
    )?;
    writeln!(
        out,
        "// and layouts kept), with layout assertions, tables of fields and hand-written `Debug` and"
    )?;
    writeln!(
        out,
        "// `Default` impls added by tutti-ara-sys-generator. It is not the Celemony SDK."
    )?;
    writeln!(
        out,
        "// \"ARA Audio Random Access\" is a registered trademark of Celemony Software GmbH."
    )?;
    writeln!(out, "//")?;
    writeln!(
        out,
        "// Struct layouts are asserted against clang's for each of these targets (`ARAInterface.h`"
    )?;
    writeln!(out, "// packs its records by 1 on x86 and by 8 on ARM):")?;
    for target in &TARGETS {
        writeln!(
            out,
            "//   {} ({} {}, pack {})",
            target.clang, target.arch, target.os, target.pack
        )?;
    }
    writeln!(out, "//")?;
    writeln!(out, "// Generated with libclang {LIBCLANG_MAJOR}.")?;
    writeln!(out, "//")?;
    writeln!(
        out,
        "// ARAAudioFileChunks.h: the keys are read from its C++ branch. Its C branch lacks:"
    )?;
    if lacking_in_c.is_empty() {
        writeln!(out, "//   (nothing)")?;
    }
    for name in &lacking_in_c {
        writeln!(out, "//   {name}")?;
    }
    writeln!(out, "//")?;
    writeln!(
        out,
        "// ARAVST3.h: only the interface ids (the four words of each `DECLARE_CLASS_IID`) and the class"
    )?;
    writeln!(
        out,
        "// category name are generated; its C++ interface classes are not an ABI of this crate."
    )?;
    writeln!(
        out,
        "// MacTypes.h and CLAP's clap.h are stood in for by generator/stubs (`OSType`, the opaque"
    )?;
    writeln!(out, "// `clap_plugin`).")?;
    writeln!(out)?;
    writeln!(out, "#[cfg(not({}))]", targets::cfg_supported())?;
    writeln!(
        out,
        "compile_error!(\"tutti-ara-sys supports x86_64 and aarch64 on Linux, macOS and Windows (MSVC) only: ARA's packing and the layout assertions are for those\");"
    )?;
    print::RustPrinter::new(&mut out, &model).print()?;
    Ok(out)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [sdk, out] = args.as_slice() else {
        eprintln!("usage: tutti-ara-sys-generator <ARA_API dir> <out file>");
        return ExitCode::from(2);
    };

    match generate(Path::new(sdk)) {
        Ok(text) => {
            let written = fs::File::create(out).and_then(|mut f| f.write_all(text.as_bytes()));
            if let Err(e) = written {
                eprintln!("error: writing {out}: {e}");
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(name: &str, value: &str) -> parse::XmlKey {
        parse::XmlKey {
            name: name.to_string(),
            value: value.to_string(),
            location: Location {
                file: "h.h".to_string(),
                line: 1,
            },
        }
    }

    #[test]
    fn the_pin_names_a_release_tag_and_a_full_commit() {
        assert_eq!(pin("tag"), format!("releases/{}", pin("version")));
        let commit = pin("commit");
        assert_eq!(commit.len(), 40);
        assert!(
            commit
                .chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
    }

    #[test]
    fn the_major_version_is_read_from_libclangs_string() {
        assert_eq!(
            libclang_major("clang version 22.1.8 (Fedora 22.1.8-1)"),
            Some(22)
        );
        assert_eq!(libclang_major("Ubuntu clang version 18.1.3"), Some(18));
        assert_eq!(libclang_major("something else"), None);
    }

    #[test]
    fn a_key_the_c_branch_lacks_is_reported_not_lost() {
        let cxx = vec![key("kA", "a"), key("kB", "b")];
        let (all, lacking) = reconcile_keys(&[key("kA", "a")], cxx).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(lacking, vec!["kB".to_string()]);
    }

    #[test]
    fn a_c_key_that_differs_from_the_cxx_one_is_an_error() {
        let error = reconcile_keys(&[key("kA", "x")], vec![key("kA", "a")]).unwrap_err();
        assert!(error.contains("kA"), "{error}");
    }

    #[test]
    fn a_c_key_the_cxx_branch_lacks_is_an_error() {
        let error = reconcile_keys(&[key("kZ", "z")], vec![key("kA", "a")]).unwrap_err();
        assert!(error.contains("kZ"), "{error}");
    }

    #[test]
    fn the_copyright_is_read_from_the_header() {
        let header = "//! \\project    x\n//! \\copyright  Copyright (c) 2012-2025, Celemony Software GmbH, All Rights Reserved.\n//!             Developed in cooperation with PreSonus Software Ltd.\n";
        assert_eq!(
            copyright_lines(header).unwrap(),
            vec![
                "Copyright (c) 2012-2025, Celemony Software GmbH, All Rights Reserved.".to_string(),
                "Developed in cooperation with PreSonus Software Ltd.".to_string()
            ]
        );
    }
}
