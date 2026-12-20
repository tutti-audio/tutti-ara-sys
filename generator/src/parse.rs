// Adapted from `tutti-vst3-sys`'s generator, itself adapted from `com-scrape`
// (https://github.com/coupler-rs/vst3-rs), Copyright (c) Micah Johnston, MIT OR Apache-2.0; see
// NOTICE. Changes: C headers (typedefs, plain structs, anonymous enums, function pointers) and
// the layout clang gives each record.

//! Reads the declarations of a translation unit into the model, for one target.

use std::error::Error;

use crate::clang::{self, *};
use crate::model::*;
use crate::model::{Location, Type};

/// A string the headers name an XML element with, found in `ARAAudioFileChunks.h`.
#[derive(Clone, Debug, PartialEq)]
pub struct XmlKey {
    pub name: String,
    pub value: String,
    pub location: Location,
}

/// What a translation unit holds.
#[derive(Debug)]
pub struct Parsed {
    pub model: Model,
    /// The `#define`d keys of `ARAAudioFileChunks.h` (its C branch).
    pub c_keys: Vec<XmlKey>,
    /// The values of the probes of the C branch: `static const T __probe_kName = kName;` for each
    /// constant the C++ branch defines.
    pub c_probes: Vec<(String, Value)>,
}

/// A numeric constant the C++ branch of `ARAInterface.h` defines (`constexpr T kName { value };`),
/// which its C branch defines as a macro.
#[derive(Clone, Debug, PartialEq)]
pub struct CxxConstant {
    pub name: String,
    pub type_: Type,
    pub value: Value,
    pub location: Location,
}

/// The prefix of the C probe variables the generator appends to read the C branch's macros.
pub const PROBE_PREFIX: &str = "__probe_";

/// What the C++ branches of the headers define that their C branches define as macros or not at
/// all.
#[derive(Debug)]
pub struct CxxBranch {
    /// The `kARAXMLName_...` constants of `ARAAudioFileChunks.h`.
    pub keys: Vec<XmlKey>,
    /// The `constexpr` numbers of `ARAInterface.h` (`kARATrue`, `kARAInvalidPitchNumber`,
    /// `kARAChordDiatonicDegree1`, ...).
    pub constants: Vec<CxxConstant>,
}

/// The header whose strings are XML names, not C strings: its keys are read from the C++ branch.
pub const CHUNKS_HEADER: &str = "ARAAudioFileChunks.h";

/// The header whose records sit under its `#pragma pack`: `ARAInterface.h` pushes the packing
/// before its first record and pops it after its last, and the generator checks the layout
/// clang gives each record against it. The records of the other headers have natural alignment.
pub const PACKED_HEADER: &str = "ARAInterface.h";

/// Constants of the header that are sizes (`k...MinSize`), not members of the enum before them.
const MIN_SIZE_SUFFIX: &str = "MinSize";

/// The type of an anonymous enum's constants that follow no integer typedef, by header.
fn default_constant_type(file: &str) -> Type {
    match file {
        "ARAAudioUnit.h" => Type::Typedef("OSType".to_string()),
        _ => Type::Typedef("ARAInt32".to_string()),
    }
}

pub fn parse(cursor: &Cursor, target: TargetId) -> Result<Parsed, Box<dyn Error>> {
    let mut parser = Parser {
        target,
        model: Model::new(),
        c_keys: Vec::new(),
        c_probes: Vec::new(),
        previous_typedef: None,
    };
    cursor.visit_children(|cursor| parser.visit(cursor))?;
    // Different versions of clang may visit definitions in different orders. Sort all of them
    // so that the output is the same on every machine.
    parser.model.sort();
    parser.c_keys.sort_by(|a, b| a.location.cmp(&b.location));
    Ok(Parsed {
        model: parser.model,
        c_keys: parser.c_keys,
        c_probes: parser.c_probes,
    })
}

/// What a C++ translation unit of the headers defines in its C++ branches.
pub fn parse_cxx(cursor: &Cursor) -> Result<CxxBranch, Box<dyn Error>> {
    let mut branch = CxxBranch {
        keys: Vec::new(),
        constants: Vec::new(),
    };
    let mut parser = Parser {
        target: 0,
        model: Model::new(),
        c_keys: Vec::new(),
        c_probes: Vec::new(),
        previous_typedef: None,
    };
    // The headers put their constants in `namespace ARA { extern "C" { ... } }`: look through
    // every nesting.
    fn walk(
        cursor: &Cursor,
        parser: &mut Parser,
        branch: &mut CxxBranch,
    ) -> Result<(), Box<dyn Error>> {
        cursor.visit_children(|cursor| -> Result<(), Box<dyn Error>> {
            if cursor.is_in_system_header() {
                return Ok(());
            }
            if cursor.kind() == CursorKind::VarDecl {
                let name = cursor.name().to_str().unwrap().to_string();
                if name.starts_with("kARAXMLName_") {
                    // `constexpr auto kARAXMLName_X { "text" };`
                    let spellings = token_strings(&cursor.tokens());
                    let literal =
                        spellings
                            .iter()
                            .find(|t| t.starts_with('"'))
                            .ok_or_else(|| {
                                format!("error at {}: {name} has no string", cursor.location())
                            })?;
                    branch.keys.push(XmlKey {
                        value: unquote(literal).map_err(|e| format!("{name}: {e}"))?,
                        location: location_of(cursor),
                        name,
                    });
                } else if name.starts_with("kARA") {
                    // `constexpr ARABool kARATrue { 1 };`
                    let value = match cursor.evaluate() {
                        EvalResult::Int(value) => Value::Int(value),
                        EvalResult::Float(value) => Value::Float(value),
                        EvalResult::Other(_) => {
                            return Err(format!(
                                "error at {}: the constant {name} is not a number clang evaluates",
                                cursor.location()
                            )
                            .into());
                        }
                    };
                    let type_ = parser.parse_type(cursor.type_().unwrap(), &[], cursor)?;
                    branch.constants.push(CxxConstant {
                        type_,
                        value,
                        location: location_of(cursor),
                        name,
                    });
                }
            }
            walk(cursor, parser, branch)
        })
    }
    walk(cursor, &mut parser, &mut branch)?;
    branch.keys.sort_by(|a, b| a.location.cmp(&b.location));
    branch.constants.sort_by(|a, b| a.location.cmp(&b.location));
    Ok(branch)
}

struct Parser {
    target: TargetId,
    model: Model,
    c_keys: Vec<XmlKey>,
    c_probes: Vec<(String, Value)>,
    /// The typedef the previous declaration was, when it names an integer: the anonymous enum that
    /// follows is its constants (`typedef ARAInt32 Name; enum { kName_... };`).
    previous_typedef: Option<String>,
}

fn location_of(cursor: &Cursor) -> Location {
    let location = cursor.location().file_location();
    let file = location
        .file_name()
        .map(|f| {
            f.to_str()
                .unwrap()
                .rsplit(['/', '\\'])
                .next()
                .unwrap()
                .to_string()
        })
        .unwrap_or_default();
    Location {
        file,
        line: location.line(),
    }
}

fn token_strings(tokens: &Tokens) -> Vec<String> {
    (0..tokens.len())
        .map(|i| {
            tokens
                .get(i)
                .unwrap()
                .spelling()
                .to_str()
                .unwrap()
                .to_string()
        })
        .collect()
}

/// The text of a string literal token, with its escapes resolved.
fn unquote(literal: &str) -> Result<String, String> {
    let text = literal
        .strip_prefix('"')
        .and_then(|t| t.strip_suffix('"'))
        .ok_or_else(|| format!("{literal} is not a string literal"))?;
    let mut value = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            value.push(c);
            continue;
        }
        value.push(match chars.next() {
            Some('n') => '\n',
            Some('r') => '\r',
            Some('t') => '\t',
            Some('\\') => '\\',
            Some('"') => '"',
            other => {
                return Err(format!(
                    "the string {literal} has the escape {other:?}; translate it in generator/src/parse.rs"
                ));
            }
        });
    }
    Ok(value)
}

impl Parser {
    fn single<T: Clone + PartialEq>(&self, value: T) -> Variants<T> {
        Variants::single(self.target, value)
    }

    fn visit(&mut self, cursor: &Cursor) -> Result<(), Box<dyn Error>> {
        if cursor.is_in_system_header() {
            return Ok(());
        }

        // The typedef the previous declaration was: the next declaration's, unless it is a macro
        // (the preprocessing record puts expansions between declarations) or another declaration.
        let previous_typedef = match cursor.kind() {
            CursorKind::Other | CursorKind::MacroDefinition => return self.visit_other(cursor),
            _ => self.previous_typedef.take(),
        };

        match cursor.kind() {
            CursorKind::TypedefDecl => {
                let name = cursor.name().to_str().unwrap().to_string();
                let underlying = cursor.typedef_underlying_type().unwrap();
                // `typedef struct X {..} X;` and `typedef struct X X;`: the record carries the name.
                if let Some(record) = record_name(&underlying)
                    && record == name
                {
                    return Ok(());
                }
                let names = parameter_names(cursor);
                let type_ = self.parse_type(underlying, &names, cursor)?;
                if is_integer(&underlying.canonical_type()) {
                    self.previous_typedef = Some(name.clone());
                }
                self.model.typedefs.push(Typedef {
                    name,
                    type_,
                    location: location_of(cursor),
                });
            }
            CursorKind::EnumDecl => {
                if !cursor.is_anonymous() {
                    return Err(format!(
                        "error at {}: the enum {} is named; the headers' enums are anonymous \
                         constants beside an integer typedef",
                        cursor.location(),
                        cursor.name().to_str().unwrap()
                    )
                    .into());
                }
                let file = location_of(cursor).file;
                let follows = previous_typedef.map(Type::Typedef);
                cursor.visit_children(|constant| -> Result<(), Box<dyn Error>> {
                    if constant.kind() != CursorKind::EnumConstantDecl {
                        return Ok(());
                    }
                    let name = constant.name().to_str().unwrap().to_string();
                    let type_ = if name.ends_with(MIN_SIZE_SUFFIX) {
                        Type::Usize
                    } else {
                        follows
                            .clone()
                            .unwrap_or_else(|| default_constant_type(&file))
                    };
                    self.model.constants.push(Constant {
                        type_,
                        value: self.single(Value::Int(constant.enum_constant_value().unwrap())),
                        location: location_of(constant),
                        name,
                    });
                    Ok(())
                })?;
            }
            CursorKind::VarDecl => self.visit_variable(cursor)?,
            CursorKind::StructDecl => {
                let name = cursor.name().to_str().unwrap().to_string();
                if cursor.is_definition() {
                    if cursor.is_anonymous() {
                        return Err(format!(
                            "error at {}: an unnamed struct is not supported",
                            cursor.location()
                        )
                        .into());
                    }
                    let record = self.parse_record(cursor)?;
                    self.model.records.push(record);
                } else if !cursor.has_definition() {
                    self.model.opaque.push(Opaque {
                        name,
                        location: location_of(cursor),
                    });
                }
            }
            CursorKind::UnionDecl => {
                return Err(format!(
                    "error at {}: unions are not supported (the headers have none)",
                    cursor.location()
                )
                .into());
            }
            _ => {}
        }

        Ok(())
    }

    /// A cursor that is no declaration: a macro definition (a string macro is a constant), or an
    /// expansion or inclusion, which says nothing and changes nothing.
    fn visit_other(&mut self, cursor: &Cursor) -> Result<(), Box<dyn Error>> {
        if cursor.kind() == CursorKind::MacroDefinition {
            self.visit_macro(cursor)?;
        }
        Ok(())
    }

    fn parse_record(&mut self, decl: &Cursor) -> Result<Record, Box<dyn Error>> {
        let name = decl.name().to_str().unwrap().to_string();
        let record_type = decl.type_().unwrap();
        let size = record_type
            .size()
            .ok_or_else(|| format!("record {name} has no size"))?;
        let align = record_type
            .align()
            .ok_or_else(|| format!("record {name} has no alignment"))?;

        let mut fields = Vec::new();
        let mut offsets = Vec::new();
        let mut field_align = 1;
        decl.visit_children(|cursor| -> Result<(), Box<dyn Error>> {
            match cursor.kind() {
                CursorKind::FieldDecl => {
                    let field_name = cursor.name().to_str().unwrap().to_string();
                    if cursor.is_bit_field() {
                        return Err(format!(
                            "error at {}: {name}::{field_name} is a bit-field; none is supported",
                            cursor.location()
                        )
                        .into());
                    }
                    let offset = cursor
                        .field_offset_bits()
                        .ok_or_else(|| format!("no offset for field {name}::{field_name}"))?;
                    if !offset.is_multiple_of(8) {
                        return Err(
                            format!("field {name}::{field_name} is not byte aligned").into()
                        );
                    }
                    let names = parameter_names(cursor);
                    let field_type = cursor.type_().unwrap();
                    field_align = field_align.max(field_type.align().unwrap_or(1));
                    let type_ = self.parse_type(field_type, &names, cursor)?;
                    fields.push(Field {
                        name: field_name,
                        type_,
                    });
                    offsets.push(offset / 8);
                }
                CursorKind::StructDecl | CursorKind::UnionDecl | CursorKind::EnumDecl
                    if cursor.is_anonymous() =>
                {
                    return Err(format!(
                        "error at {}: {name} has an unnamed member type",
                        cursor.location()
                    )
                    .into());
                }
                _ => {}
            }
            Ok(())
        })?;

        let location = location_of(decl);
        Ok(Record {
            name,
            fields,
            packed: location.file == PACKED_HEADER,
            location,
            layout: self.single(Layout {
                size,
                align,
                offsets,
                field_align,
            }),
        })
    }

    /// A string macro of the headers: `#define NAME "text"`. Any other macro (a number, a
    /// function-like macro, an attribute) is not a constant of the ABI and is left to the C
    /// preprocessor.
    fn visit_macro(&mut self, cursor: &Cursor) -> Result<(), Box<dyn Error>> {
        if cursor.is_macro_function_like() {
            return Ok(());
        }
        let tokens = cursor.tokens();
        let spellings = token_strings(&tokens);
        let [name, literal] = spellings.as_slice() else {
            return Ok(());
        };
        if !literal.starts_with('"') {
            return Ok(());
        }
        let value = unquote(literal).map_err(|e| format!("error at {}: {e}", cursor.location()))?;
        let location = location_of(cursor);
        if location.file == CHUNKS_HEADER {
            self.c_keys.push(XmlKey {
                name: name.clone(),
                value,
                location,
            });
        } else {
            self.model.constants.push(Constant {
                name: name.clone(),
                type_: Type::Void,
                value: self.single(Value::CStr(value)),
                location,
            });
        }
        Ok(())
    }

    /// A `static const char NAME[] = "text"`.
    fn visit_variable(&mut self, cursor: &Cursor) -> Result<(), Box<dyn Error>> {
        let name = cursor.name().to_str().unwrap().to_string();
        if let Some(probed) = name.strip_prefix(PROBE_PREFIX) {
            let value = match cursor.evaluate() {
                EvalResult::Int(value) => Value::Int(value),
                EvalResult::Float(value) => Value::Float(value),
                EvalResult::Other(_) => {
                    return Err(format!(
                        "error at {}: the macro {probed} is not a number clang evaluates",
                        cursor.location()
                    )
                    .into());
                }
            };
            self.c_probes.push((probed.to_string(), value));
            return Ok(());
        }
        let type_ = cursor.type_().unwrap();
        let canonical = type_.canonical_type();
        // libclang answers the qualifier of an array only in its spelling.
        let is_const = type_.name().to_str().unwrap().starts_with("const ")
            || canonical.array_element_type().is_some_and(|e| e.is_const());
        let is_string = canonical.kind() == TypeKind::ConstantArray
            && is_const
            && canonical.array_element_type().is_some_and(|e| {
                matches!(
                    e.canonical_type().kind(),
                    TypeKind::Char_S | TypeKind::Char_U
                )
            });
        // `static const char NAME[] = "text";`: the initializer is the one string literal.
        let spellings = token_strings(&cursor.tokens());
        let literals: Vec<&String> = spellings.iter().filter(|t| t.starts_with('"')).collect();
        let [literal] = literals.as_slice() else {
            return Err(format!(
                "error at {}: cannot translate the variable {name}; only a `const char` array \
                 initialized by one string is a constant of the headers",
                cursor.location()
            )
            .into());
        };
        if !is_string {
            return Err(format!(
                "error at {}: cannot translate the variable {name}; only a `const char` array \
                 initialized by one string is a constant of the headers",
                cursor.location()
            )
            .into());
        }
        let text = unquote(literal).map_err(|e| format!("error at {}: {e}", cursor.location()))?;
        self.model.constants.push(Constant {
            name,
            type_: Type::Void,
            value: self.single(Value::CStr(text)),
            location: location_of(cursor),
        });
        Ok(())
    }

    /// Reads a type. `names` are the parameter names of the function type the declaration holds
    /// (the pointer to function a field or a typedef is), which libclang only gives on the
    /// declaration's cursor.
    fn parse_type(
        &mut self,
        type_: clang::Type,
        names: &[String],
        at: &Cursor,
    ) -> Result<Type, Box<dyn Error>> {
        match type_.kind() {
            TypeKind::Void => Ok(Type::Void),
            TypeKind::Char_U | TypeKind::Char_S => Ok(Type::Char),
            TypeKind::SChar => Ok(Type::SChar),
            TypeKind::UChar => Ok(Type::UChar),
            TypeKind::Short => Ok(Type::Short),
            TypeKind::UShort => Ok(Type::UShort),
            TypeKind::Int => Ok(Type::Int),
            TypeKind::UInt => Ok(Type::UInt),
            TypeKind::Long => Ok(Type::Long),
            TypeKind::ULong => Ok(Type::ULong),
            TypeKind::LongLong => Ok(Type::LongLong),
            TypeKind::ULongLong => Ok(Type::ULongLong),
            TypeKind::Float => Ok(Type::Float),
            TypeKind::Double => Ok(Type::Double),
            TypeKind::Pointer => {
                let pointee = type_.pointee().unwrap();
                if pointee.kind() == TypeKind::FunctionProto {
                    return Ok(Type::FnPointer(Box::new(
                        self.parse_function(&pointee, names, at)?,
                    )));
                }
                Ok(Type::Pointer {
                    is_const: pointee.is_const(),
                    pointee: Box::new(self.parse_type(pointee, &[], at)?),
                })
            }
            TypeKind::Record => {
                let decl = type_.declaration();
                if decl.is_anonymous() {
                    return Err(
                        format!("error at {}: an unnamed record type", at.location()).into(),
                    );
                }
                Ok(Type::Record(decl.name().to_str().unwrap().to_string()))
            }
            TypeKind::Typedef => {
                let name = type_.typedef_name().unwrap().to_str().unwrap().to_string();
                if type_.declaration().is_in_system_header() {
                    // The fixed-width integers and `size_t` of the stand-in system headers.
                    return match name.as_str() {
                        "int8_t" => Ok(Type::Signed(1)),
                        "int16_t" => Ok(Type::Signed(2)),
                        "int32_t" => Ok(Type::Signed(4)),
                        "int64_t" => Ok(Type::Signed(8)),
                        "uint8_t" => Ok(Type::Unsigned(1)),
                        "uint16_t" => Ok(Type::Unsigned(2)),
                        "uint32_t" => Ok(Type::Unsigned(4)),
                        "uint64_t" => Ok(Type::Unsigned(8)),
                        "size_t" => Ok(Type::Usize),
                        _ => Err(format!(
                            "error at {}: the system type {name} is not known to the generator",
                            at.location()
                        )
                        .into()),
                    };
                }
                Ok(Type::Typedef(name))
            }
            TypeKind::ConstantArray => {
                let size = type_.array_size().unwrap();
                let element = self.parse_type(type_.array_element_type().unwrap(), &[], at)?;
                Ok(Type::Array(size, Box::new(element)))
            }
            TypeKind::Elaborated => self.parse_type(type_.named_type().unwrap(), names, at),
            kind => Err(format!(
                "error at {}: unhandled type kind {kind:?} ({})",
                at.location(),
                type_.name().to_str().unwrap()
            )
            .into()),
        }
    }

    fn parse_function(
        &mut self,
        function: &clang::Type,
        names: &[String],
        at: &Cursor,
    ) -> Result<FunctionType, Box<dyn Error>> {
        if function.is_variadic() {
            return Err(format!("error at {}: a variadic function type", at.location()).into());
        }
        let count = function
            .num_arg_types()
            .ok_or("a function type without a parameter count")?;
        let mut params = Vec::new();
        for index in 0..count {
            let param = function.arg_type(index).unwrap();
            // An array parameter is a pointer to its element (libclang answers the written type).
            let type_ = match param.kind() {
                TypeKind::IncompleteArray | TypeKind::ConstantArray => {
                    let element = param.array_element_type().unwrap();
                    Type::Pointer {
                        is_const: element.is_const(),
                        pointee: Box::new(self.parse_type(element, &[], at)?),
                    }
                }
                _ => self.parse_type(param, &[], at)?,
            };
            params.push(Param {
                name: names
                    .get(index)
                    .cloned()
                    .unwrap_or_else(|| format!("arg{index}")),
                type_,
            });
        }
        Ok(FunctionType {
            params,
            result: self.parse_type(function.result_type().unwrap(), &[], at)?,
        })
    }
}

/// The names of the parameters a declaration of a pointer to function holds.
fn parameter_names(cursor: &Cursor) -> Vec<String> {
    let mut names = Vec::new();
    let _ = cursor.visit_children(|child| -> Result<(), ()> {
        if child.kind() == CursorKind::ParmDecl {
            names.push(child.name().to_str().unwrap().to_string());
        }
        Ok(())
    });
    names
}

/// The name of the record a type names, looking through `struct` elaboration.
fn record_name(type_: &clang::Type) -> Option<String> {
    match type_.kind() {
        TypeKind::Elaborated => record_name(&type_.named_type()?),
        TypeKind::Record => Some(type_.declaration().name().to_str().unwrap().to_string()),
        _ => None,
    }
}

fn is_integer(canonical: &clang::Type) -> bool {
    matches!(
        canonical.kind(),
        TypeKind::SChar
            | TypeKind::UChar
            | TypeKind::Short
            | TypeKind::UShort
            | TypeKind::Int
            | TypeKind::UInt
            | TypeKind::Long
            | TypeKind::ULong
            | TypeKind::LongLong
            | TypeKind::ULongLong
            | TypeKind::Char_S
            | TypeKind::Char_U
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_string_literal_loses_its_quotes_and_escapes() {
        assert_eq!(unquote("\"a\\\\b\"").unwrap(), "a\\b");
        assert!(unquote("a").is_err());
        assert!(unquote("\"\\x\"").is_err());
    }

    /// These tests run libclang over a snippet (they need libclang, found as the generator finds
    /// it: `LIBCLANG_PATH`).
    mod snippets {
        use super::*;
        use crate::clang::{Language, TranslationUnit};
        use crate::targets::TARGETS;

        fn parse_for(source: &str, target: usize) -> Result<Parsed, String> {
            clang_sys::load().expect("libclang is installed (set LIBCLANG_PATH)");
            let unit = TranslationUnit::new(source, Language::C, &[], &[], TARGETS[target].clang)
                .map_err(|e| e.to_string())?;
            parse(&unit.cursor(), target).map_err(|e| e.to_string())
        }

        fn parse_all(source: &str) -> Result<Model, String> {
            let mut all: Option<Model> = None;
            for target in 0..TARGETS.len() {
                let parsed = parse_for(source, target)?.model;
                match &mut all {
                    None => all = Some(parsed),
                    Some(all) => all.merge(parsed)?,
                }
            }
            Ok(all.unwrap())
        }

        #[test]
        fn a_packed_record_has_clangs_layout_for_each_target() {
            let all = parse_all(
                "#pragma pack(push, 1)\nstruct S { char a; int b; double c; };\n#pragma pack(pop)",
            )
            .unwrap();
            let groups = all.records[0].layout.groups();
            assert_eq!(groups.len(), 1);
            assert_eq!(
                groups[0].1,
                Layout {
                    size: 13,
                    align: 1,
                    offsets: vec![0, 1, 5],
                    // The alignment of the widest field's type, whatever the packing.
                    field_align: 8
                }
            );
        }

        #[test]
        fn the_layout_follows_the_pack_value() {
            let all = parse_all(
                "#pragma pack(push, 8)\nstruct S { char a; int b; double c; };\n#pragma pack(pop)",
            )
            .unwrap();
            assert_eq!(
                all.records[0].layout.groups()[0].1,
                Layout {
                    size: 16,
                    align: 8,
                    offsets: vec![0, 4, 8],
                    field_align: 8
                }
            );
        }

        #[test]
        fn a_typedef_beside_an_anonymous_enum_types_its_constants() {
            let all = parse_all("typedef int Kind; enum { kA = 1, kB = -2 };").unwrap();
            let kinds: Vec<_> = all
                .constants
                .iter()
                .map(|c| (c.name.as_str(), c.type_.clone()))
                .collect();
            assert_eq!(
                kinds,
                vec![
                    ("kA", Type::Typedef("Kind".to_string())),
                    ("kB", Type::Typedef("Kind".to_string()))
                ]
            );
        }

        #[test]
        fn a_function_pointer_field_keeps_its_parameter_names_and_typedefs() {
            let all = parse_all(
                "typedef int Flag; typedef struct T { void (*f)(Flag on, const int list[]); } T;",
            )
            .unwrap();
            let Type::FnPointer(function) = &all.records[0].fields[0].type_ else {
                panic!("not a function pointer")
            };
            assert_eq!(function.params[0].name, "on");
            assert_eq!(function.params[0].type_, Type::Typedef("Flag".to_string()));
            assert_eq!(
                function.params[1].type_,
                Type::Pointer {
                    is_const: true,
                    pointee: Box::new(Type::Int)
                }
            );
        }

        #[test]
        fn a_union_is_refused() {
            let error = parse_all("union U { int a; float b; };").unwrap_err();
            assert!(error.contains("unions"), "{error}");
        }

        #[test]
        fn a_bit_field_is_refused_by_name() {
            let error = parse_all("struct S { unsigned a : 3; };").unwrap_err();
            assert!(error.contains("S::a"), "{error}");
        }

        #[test]
        fn a_mutable_global_is_an_error_naming_it() {
            let error = parse_all("static int kCounter = 3;").unwrap_err();
            assert!(error.contains("kCounter"), "{error}");
        }

        #[test]
        fn a_difference_between_targets_that_is_not_a_layout_or_value_is_an_error() {
            // A field present on one OS only changes the record's shape, not just its layout.
            let error =
                parse_all("struct S {\n#ifdef __APPLE__\n int a;\n#else\n int b;\n#endif\n};")
                    .unwrap_err();
            assert!(error.contains('S'), "{error}");
        }

        #[test]
        fn a_constant_on_one_architecture_only_keeps_its_targets() {
            let all = parse_all(
                "typedef int G;\nenum {\n#if defined(__x86_64__) || defined(_M_X64)\n kOnlyX86 = 1,\n#endif\n kBoth = 2 };",
            )
            .unwrap();
            let only = all.constants.iter().find(|c| c.name == "kOnlyX86").unwrap();
            assert_eq!(only.value.groups()[0].0, vec![0, 2, 4]);
        }

        #[test]
        fn string_macros_and_const_char_arrays_are_constants() {
            let parsed = parse_for(
                "#define kName \"Name\"\nstatic const char kId[] = \"a/2\";\n#define kNumber 3\n",
                0,
            )
            .unwrap();
            let values: Vec<_> = parsed
                .model
                .constants
                .iter()
                .map(|c| c.value.groups()[0].1.clone())
                .collect();
            assert_eq!(
                values,
                vec![
                    Value::CStr("Name".to_string()),
                    Value::CStr("a/2".to_string())
                ]
            );
        }
    }
}
