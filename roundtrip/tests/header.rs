//! The bindings against the header text: nothing the headers define as a constant is lost, and the
//! XML keys of `ARAAudioFileChunks.h` are all there, the one its C branch omits included.

use std::fs;
use std::path::PathBuf;

fn sdk(file: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../vendor/ARA_API")
        .join(file);
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e} (git submodule update --init)", path.display()))
}

fn bindings() -> String {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../crates/tutti-ara-sys/src/bindings.rs");
    fs::read_to_string(path).unwrap()
}

/// The `constexpr auto kARAXMLName_X { "value" };` lines of the C++ branch.
fn cxx_keys() -> Vec<(String, String)> {
    sdk("ARAAudioFileChunks.h")
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("constexpr auto ")?;
            let (name, value) = rest.split_once(" { \"")?;
            Some((name.to_string(), value.strip_suffix("\" };")?.to_string()))
        })
        .collect()
}

#[test]
fn the_cxx_branch_has_thirteen_keys_and_the_c_branch_twelve() {
    let cxx = cxx_keys();
    assert_eq!(cxx.len(), 13);
    let c: Vec<String> = sdk("ARAAudioFileChunks.h")
        .lines()
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("#define kARAXMLName_")?;
            Some(format!("kARAXMLName_{}", rest.split_whitespace().next()?))
        })
        .collect();
    assert_eq!(c.len(), 12);
    let lacking: Vec<&String> = cxx
        .iter()
        .map(|(n, _)| n)
        .filter(|n| !c.contains(n))
        .collect();
    assert_eq!(lacking, ["kARAXMLName_CreateDistinctAudioModification"]);
}

#[test]
fn every_xml_key_of_the_header_is_a_constant_with_the_header_s_value() {
    let bindings = bindings();
    for (name, value) in cxx_keys() {
        let line = format!("pub const {name}: &str = {value:?};");
        assert!(bindings.contains(&line), "missing or wrong: {line}");
    }
}

#[test]
fn the_xml_keys_are_exported_with_the_values_of_the_header() {
    use tutti_ara_sys::*;
    let all = [
        (kARAXMLName_ARAVendorKeyword, "ARA"),
        (kARAXMLName_AudioSources, "audioSources"),
        (kARAXMLName_AudioSource, "audioSource"),
        (kARAXMLName_DocumentArchiveID, "documentArchiveID"),
        (kARAXMLName_OpenAutomatically, "openAutomatically"),
        (
            kARAXMLName_CreateDistinctAudioModification,
            "createDistinctAudioModification",
        ),
        (kARAXMLName_SuggestedPlugIn, "suggestedPlugIn"),
        (kARAXMLName_PersistentID, "persistentID"),
        (kARAXMLName_ArchiveData, "archiveData"),
        (kARAXMLName_PlugInName, "plugInName"),
        (kARAXMLName_LowestSupportedVersion, "lowestSupportedVersion"),
        (kARAXMLName_ManufacturerName, "manufacturerName"),
        (kARAXMLName_InformationURL, "informationURL"),
    ];
    assert_eq!(all.len(), cxx_keys().len());
    for (constant, value) in all {
        assert_eq!(constant, value);
        assert!(cxx_keys().iter().any(|(_, v)| v == value));
    }
}

/// The code lines of a header: without `//` comments and without `/* ... */` blocks.
fn code_lines(file: &str) -> Vec<String> {
    let mut in_block = false;
    let mut lines = Vec::new();
    for line in sdk(file).lines() {
        let mut code = String::new();
        let mut rest = line;
        loop {
            if in_block {
                match rest.find("*/") {
                    Some(end) => {
                        in_block = false;
                        rest = &rest[end + 2..];
                    }
                    None => break,
                }
            } else {
                match rest.find("/*") {
                    Some(start) => {
                        code.push_str(&rest[..start]);
                        in_block = true;
                        rest = &rest[start + 2..];
                    }
                    None => {
                        code.push_str(rest);
                        break;
                    }
                }
            }
        }
        lines.push(code.split("//").next().unwrap().trim().to_string());
    }
    lines
}

/// `ARA_ADDENDUM(2_0_Final)`, `ARA_DEPRECATED(2_0_Draft)` and `ARA_DRAFT` take no part in what a line defines.
fn without_generation_marks(line: &str) -> String {
    let mut line = line.replace("ARA_DRAFT", "");
    for mark in ["ARA_ADDENDUM(", "ARA_DEPRECATED("] {
        while let Some(start) = line.find(mark) {
            let end = line[start..]
                .find(')')
                .map_or(line.len(), |i| start + i + 1);
            line.replace_range(start..end, "");
        }
    }
    line
}

/// The names a code line defines as constants: an enumerator (`kName = value`), a `constexpr` (`kName
/// { value }`) or an object-like `#define kName`.
fn defined_constants(code: &str) -> Vec<String> {
    let code = without_generation_marks(code);
    let is_name_char = |c: char| c.is_alphanumeric() || c == '_';
    if let Some(rest) = code.trim().strip_prefix("#define ") {
        let name: String = rest.chars().take_while(|c| is_name_char(*c)).collect();
        let function_like = rest[name.len()..].starts_with('(');
        let is_k_name =
            name.starts_with('k') && name.chars().nth(1).is_some_and(char::is_uppercase);
        return if function_like || !is_k_name {
            vec![]
        } else {
            vec![name]
        };
    }
    let mut names = Vec::new();
    let mut start = 0;
    while start < code.len() {
        let rest = &code[start..];
        let Some(offset) = rest.find(|c: char| is_name_char(c)) else {
            break;
        };
        let word_start = start + offset;
        let word: String = code[word_start..]
            .chars()
            .take_while(|c| is_name_char(*c))
            .collect();
        start = word_start + word.len();
        let after = code[start..].trim_start();
        let alone = code.trim() == word || code.trim() == format!("{word},");
        let defines =
            after.starts_with('{') || (after.starts_with('=') && !after.starts_with("==")) || alone;
        if word.starts_with('k') && word.chars().nth(1).is_some_and(char::is_uppercase) && defines {
            names.push(word);
        }
    }
    names
}

/// Every constant the headers define (an enumerator, a `constexpr` number, a `#define kName`) is a
/// constant of the bindings: one the generator loses silently is a failure here.
#[test]
fn every_constant_of_the_headers_is_a_constant_of_the_bindings() {
    let bindings = bindings();
    let mut seen = 0;
    for file in ["ARAInterface.h", "ARAAudioUnit.h", "ARACLAP.h"] {
        for code in code_lines(file) {
            for name in defined_constants(&code) {
                // `kARAXMLName_...` of the chunk header are tested apart; CLAP's are `CLAP_...`.
                seen += 1;
                assert!(
                    bindings.contains(&format!("pub const {name}:")),
                    "{file}: `{code}` defines {name}, which is not a constant of the bindings"
                );
            }
        }
    }
    for line in sdk("ARACLAP.h").lines() {
        let code = line.trim();
        if let Some(rest) = code.strip_prefix("#define CLAP_PLUGIN_FEATURE_") {
            let name = format!(
                "CLAP_PLUGIN_FEATURE_{}",
                rest.split_whitespace().next().unwrap()
            );
            seen += 1;
            assert!(bindings.contains(&format!("pub const {name}:")), "{name}");
        }
        if let Some(rest) = code.split("CLAP_CONSTEXPR const char ").nth(1) {
            let name = rest.split('[').next().unwrap();
            seen += 1;
            assert!(bindings.contains(&format!("pub const {name}:")), "{name}");
        }
    }
    // The headers define over a hundred: a scan that finds few is a broken scan.
    assert!(seen > 100, "only {seen} constants found in the headers");
}

#[test]
fn the_scan_finds_what_each_spelling_defines() {
    assert_eq!(defined_constants("kARATrue = 1,"), ["kARATrue"]);
    assert_eq!(
        defined_constants(
            "ARA_ADDENDUM(2_0_Final) constexpr ARAByte kARAChordIntervalUsed { 0xFF };"
        ),
        ["kARAChordIntervalUsed"]
    );
    assert_eq!(
        defined_constants("#define kARATrue  ((ARABool)1)"),
        ["kARATrue"]
    );
    assert_eq!(
        defined_constants(
            "enum { kARAFactoryMinSize = ARA_IMPLEMENTED_STRUCT_SIZE(ARAFactory, x) };"
        ),
        ["kARAFactoryMinSize"]
    );
    assert_eq!(
        defined_constants("kARAContentTypeSheetChords"),
        ["kARAContentTypeSheetChords"]
    );
    assert!(defined_constants("#define ARA_REF(RefType) struct RefType").is_empty());
    assert!(defined_constants("if (kARATrue == x) return kARAFalse;").is_empty());
}
