//! Reads the plain constants of `ARAVST3.h` from its text.
//!
//! The header is C++ (interface classes over Steinberg's `FUnknown`): libclang would need the VST3
//! SDK to read it, and its classes are the VST3 glue's concern. What this crate takes from it is
//! two spellings the preprocessor handles, which the text states plainly: `DECLARE_CLASS_IID`
//! lines (the four words of an interface id) and the `#define` of the class category name.

use crate::model::*;

/// The interface ids the pinned header declares, and the class category name.
pub const EXPECTED_IIDS: [&str; 3] = ["IMainFactory", "IPlugInEntryPoint", "IPlugInEntryPoint2"];
pub const EXPECTED_CLASS_NAME: &str = "kARAMainFactoryClass";

/// What the text of `ARAVST3.h` holds, as constants valid on every target.
pub fn scan_vst3(text: &str, file: &str) -> Result<Vec<(String, Value, Location)>, String> {
    let mut found = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let location = Location {
            file: file.to_string(),
            line: (index + 1) as u32,
        };
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("DECLARE_CLASS_IID") {
            let (name, words) = parse_iid(rest).map_err(|e| format!("{location}: {e}"))?;
            found.push((format!("{name}_iid"), Value::Words(words), location));
        } else if let Some(rest) = line.strip_prefix("#define") {
            let mut parts = rest.trim().splitn(2, char::is_whitespace);
            let (Some(name), Some(body)) = (parts.next(), parts.next()) else {
                continue;
            };
            let body = body.trim();
            if body.starts_with('"') && body.ends_with('"') && body.len() >= 2 {
                let text = &body[1..body.len() - 1];
                if text.contains(['\\', '"']) {
                    return Err(format!("{location}: the string of {name} has an escape"));
                }
                found.push((name.to_string(), Value::CStr(text.to_string()), location));
            }
        }
    }

    // The pinned header declares exactly these: a different set is a header this scan was not
    // written for.
    let mut expected: Vec<String> = EXPECTED_IIDS.iter().map(|n| format!("{n}_iid")).collect();
    expected.push(EXPECTED_CLASS_NAME.to_string());
    let mut names: Vec<&String> = found.iter().map(|f| &f.0).collect();
    names.sort();
    expected.sort();
    if names != expected.iter().collect::<Vec<_>>() {
        return Err(format!(
            "{file} holds {names:?}, the generator expects {expected:?}: update generator/src/scan.rs"
        ));
    }
    Ok(found)
}

/// `(Name, 0x1, 0x2, 0x3, 0x4)`.
fn parse_iid(rest: &str) -> Result<(String, [u32; 4]), String> {
    let inner = rest
        .trim()
        .strip_prefix('(')
        .and_then(|r| r.strip_suffix(')'))
        .ok_or("DECLARE_CLASS_IID is not followed by a parenthesized list")?;
    let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
    let [name, a, b, c, d] = parts.as_slice() else {
        return Err(format!(
            "DECLARE_CLASS_IID takes a name and four words, not {parts:?}"
        ));
    };
    let mut words = [0u32; 4];
    for (word, part) in words.iter_mut().zip([a, b, c, d]) {
        let digits = part.trim_end_matches(['u', 'U']);
        let hex = digits
            .strip_prefix("0x")
            .or_else(|| digits.strip_prefix("0X"))
            .ok_or_else(|| format!("the interface id word {part} is not a hex literal"))?;
        *word = u32::from_str_radix(hex, 16)
            .map_err(|_| format!("the interface id word {part} is not a 32-bit hex literal"))?;
    }
    Ok((name.to_string(), words))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
    #define kARAMainFactoryClass \"ARA Main Factory Class\"\n\
DECLARE_CLASS_IID (IMainFactory, 0xDB2A1669, 0xFAFD42A5, 0xA82F864F, 0x7B6872EA)\n\
DECLARE_CLASS_IID (IPlugInEntryPoint, 0x12814E54, 0xA1CE4076, 0x82B96813, 0x16950BD6)\n\
DECLARE_CLASS_IID (IPlugInEntryPoint2, 0xCD9A5913, 0xC9EB46D7, 0x96CA53AD, 0xD1DB89F5)\n";

    #[test]
    fn the_words_and_the_class_name_are_read() {
        let found = scan_vst3(SAMPLE, "ARAVST3.h").unwrap();
        assert_eq!(found.len(), 4);
        let main = found.iter().find(|f| f.0 == "IMainFactory_iid").unwrap();
        assert_eq!(
            main.1,
            Value::Words([0xDB2A1669, 0xFAFD42A5, 0xA82F864F, 0x7B6872EA])
        );
        let class = found
            .iter()
            .find(|f| f.0 == "kARAMainFactoryClass")
            .unwrap();
        assert_eq!(class.1, Value::CStr("ARA Main Factory Class".to_string()));
    }

    #[test]
    fn a_header_with_another_set_of_ids_is_refused() {
        let error =
            scan_vst3("DECLARE_CLASS_IID (IOther, 0x1, 0x2, 0x3, 0x4)\n", "h.h").unwrap_err();
        assert!(
            error.contains("IOther_iid") && error.contains("scan.rs"),
            "{error}"
        );
    }

    #[test]
    fn a_word_that_is_not_hex_is_refused() {
        assert!(parse_iid("(I, 1, 0x2, 0x3, 0x4)").is_err());
        assert!(parse_iid("(I, 0x100000000, 0x2, 0x3, 0x4)").is_err());
    }
}
