// Adapted from `tutti-vst3-sys`'s generator, itself adapted from `com-scrape`
// (https://github.com/coupler-rs/vst3-rs), Copyright (c) Micah Johnston, MIT OR Apache-2.0; see
// NOTICE. Changes: C records (packed by the target's pragma, a hand-written `Debug` that copies
// fields), layout assertions per target group, the versioned-struct tables, no COM.

//! Prints the model as Rust.

use std::fmt::{self, Write};

use crate::model::*;
use crate::targets::{self, TARGETS};

const RUST_KEYWORDS: [&str; 20] = [
    "type", "ref", "match", "fn", "mod", "use", "loop", "move", "box", "mut", "self", "super",
    "where", "in", "as", "impl", "trait", "struct", "enum", "static",
];

fn ident(name: &str) -> String {
    if RUST_KEYWORDS.contains(&name) {
        format!("r#{name}")
    } else {
        name.to_string()
    }
}

pub struct RustPrinter<'a> {
    out: &'a mut dyn Write,
    model: &'a Model,
}

impl<'a> RustPrinter<'a> {
    pub fn new(out: &'a mut dyn Write, model: &'a Model) -> RustPrinter<'a> {
        RustPrinter { out, model }
    }

    pub fn print(&mut self) -> fmt::Result {
        for typedef in &self.model.typedefs {
            writeln!(self.out)?;
            writeln!(self.out, "/// `{}`", typedef.location)?;
            writeln!(
                self.out,
                "pub type {} = {};",
                typedef.name,
                type_string(&typedef.type_)
            )?;
        }
        for opaque in &self.model.opaque {
            self.print_opaque(opaque)?;
        }
        for record in &self.model.records {
            self.print_record(record)?;
        }
        for constant in &self.model.constants {
            self.print_constant(constant)?;
        }
        self.print_struct_table()
    }

    fn print_opaque(&mut self, opaque: &Opaque) -> fmt::Result {
        writeln!(self.out)?;
        writeln!(
            self.out,
            "/// `{}`: declared and never defined, only ever behind a pointer.",
            opaque.location
        )?;
        writeln!(self.out, "#[repr(C)]")?;
        writeln!(self.out, "#[derive(Debug)]")?;
        writeln!(self.out, "pub struct {} {{", opaque.name)?;
        writeln!(self.out, "    _private: [u8; 0],")?;
        writeln!(self.out, "}}")
    }

    fn print_record(&mut self, record: &Record) -> fmt::Result {
        let name = &record.name;
        writeln!(self.out)?;
        writeln!(self.out, "/// `{}`", record.location)?;
        if record.packed {
            // The header packs by 1 on x86 and by 8 on ARM, by `ARA_CPU_X86` and `ARA_CPU_ARM`.
            for arch in packing_by_arch() {
                writeln!(
                    self.out,
                    "#[cfg_attr(target_arch = \"{}\", repr(C, packed({})))]",
                    arch.0, arch.1
                )?;
            }
        } else {
            writeln!(self.out, "#[repr(C)]")?;
        }
        writeln!(self.out, "#[derive(Clone, Copy)]")?;
        writeln!(self.out, "pub struct {name} {{")?;
        for field in &record.fields {
            writeln!(
                self.out,
                "    pub {}: {},",
                ident(&field.name),
                type_string(&field.type_)
            )?;
        }
        writeln!(self.out, "}}")?;

        // A reference to a field of a packed record is not allowed, and `derive(Debug)` takes
        // one: the fields are copied out.
        writeln!(self.out, "impl ::core::fmt::Debug for {name} {{")?;
        writeln!(
            self.out,
            "    fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {{"
        )?;
        writeln!(self.out, "        f.debug_struct(\"{name}\")")?;
        for field in &record.fields {
            let f = ident(&field.name);
            writeln!(
                self.out,
                "            .field(\"{}\", &{{ self.{f} }})",
                field.name
            )?;
        }
        writeln!(self.out, "            .finish()")?;
        writeln!(self.out, "    }}")?;
        writeln!(self.out, "}}")?;

        writeln!(self.out, "impl ::core::default::Default for {name} {{")?;
        writeln!(
            self.out,
            "    /// Every field zero: integers and floats `0`, pointers and function pointers null."
        )?;
        writeln!(self.out, "    fn default() -> {name} {{")?;
        writeln!(
            self.out,
            "        // SAFETY: every field is an integer, a float, an array of them, a raw pointer or an"
        )?;
        writeln!(
            self.out,
            "        // `Option` of a function pointer: all-zero bytes are a valid value of each."
        )?;
        writeln!(self.out, "        unsafe {{ ::core::mem::zeroed() }}")?;
        writeln!(self.out, "    }}")?;
        writeln!(self.out, "}}")?;

        self.print_layout(record)?;
        self.print_struct_impls(record)
    }

    /// The assertions of the record's size, alignment and field offsets, one block for each set
    /// of targets that share a layout: the numbers are clang's, the types are the Rust ones.
    fn print_layout(&mut self, record: &Record) -> fmt::Result {
        let name = &record.name;
        for (targets, layout) in record.layout.groups() {
            writeln!(self.out)?;
            if let Some(cfg) = targets::cfg_for(targets) {
                writeln!(self.out, "#[cfg({cfg})]")?;
            }
            writeln!(self.out, "const _: () = {{")?;
            writeln!(
                self.out,
                "    assert!(::core::mem::size_of::<{name}>() == {});",
                layout.size
            )?;
            writeln!(
                self.out,
                "    assert!(::core::mem::align_of::<{name}>() == {});",
                layout.align
            )?;
            for (field, offset) in record.fields.iter().zip(&layout.offsets) {
                writeln!(
                    self.out,
                    "    assert!(::core::mem::offset_of!({name}, {}) == {offset});",
                    ident(&field.name)
                )?;
            }
            writeln!(self.out, "}};")?;
        }
        Ok(())
    }

    /// The table of the record's fields (every record), and the first revision's size (a
    /// versioned one).
    fn print_struct_impls(&mut self, record: &Record) -> fmt::Result {
        let name = &record.name;
        writeln!(self.out)?;
        writeln!(self.out, "impl crate::sized::Struct for {name} {{")?;
        writeln!(self.out, "    const NAME: &'static str = \"{name}\";")?;
        writeln!(
            self.out,
            "    const FIELDS: &'static [crate::sized::FieldInfo] = &["
        )?;
        for field in &record.fields {
            writeln!(self.out, "        crate::sized::FieldInfo {{")?;
            writeln!(self.out, "            name: \"{}\",", field.name)?;
            writeln!(
                self.out,
                "            offset: ::core::mem::offset_of!({name}, {}),",
                ident(&field.name)
            )?;
            writeln!(
                self.out,
                "            size: ::core::mem::size_of::<{}>(),",
                type_string(&field.type_)
            )?;
            writeln!(self.out, "        }},")?;
        }
        writeln!(self.out, "    ];")?;
        writeln!(self.out, "}}")?;
        if record.is_versioned() {
            writeln!(self.out, "impl crate::sized::Versioned for {name} {{")?;
            writeln!(self.out, "    const MIN_SIZE: usize = k{name}MinSize;")?;
            writeln!(self.out, "}}")?;
        }
        Ok(())
    }

    /// Every record with its size, alignment and fields, for code that walks them all.
    fn print_struct_table(&mut self) -> fmt::Result {
        writeln!(self.out)?;
        writeln!(
            self.out,
            "/// Every struct of the headers (not the opaque ones), with its size, alignment and fields on this"
        )?;
        writeln!(self.out, "/// target.")?;
        writeln!(
            self.out,
            "pub const STRUCTS: &[crate::sized::StructInfo] = &["
        )?;
        for record in &self.model.records {
            let name = &record.name;
            writeln!(self.out, "    crate::sized::StructInfo {{")?;
            writeln!(self.out, "        name: \"{name}\",")?;
            writeln!(self.out, "        size: ::core::mem::size_of::<{name}>(),")?;
            writeln!(
                self.out,
                "        align: ::core::mem::align_of::<{name}>(),"
            )?;
            writeln!(
                self.out,
                "        fields: <{name} as crate::sized::Struct>::FIELDS,"
            )?;
            writeln!(self.out, "    }},")?;
        }
        writeln!(self.out, "];")
    }

    fn print_constant(&mut self, constant: &Constant) -> fmt::Result {
        for (targets, value) in constant.value.groups() {
            writeln!(self.out)?;
            writeln!(self.out, "/// `{}`", constant.location)?;
            if let Some(cfg) = targets::cfg_for(targets) {
                writeln!(self.out, "#[cfg({cfg})]")?;
            }
            let name = &constant.name;
            match value {
                Value::Int(value) => writeln!(
                    self.out,
                    "pub const {name}: {} = {value};",
                    type_string(&constant.type_)
                )?,
                Value::Float(value) => writeln!(
                    self.out,
                    "pub const {name}: {} = {value:?};",
                    type_string(&constant.type_)
                )?,
                Value::CStr(text) => writeln!(
                    self.out,
                    "pub const {name}: &::core::ffi::CStr = c{text:?};"
                )?,
                Value::Str(text) => writeln!(self.out, "pub const {name}: &str = {text:?};")?,
                Value::Words(words) => writeln!(
                    self.out,
                    "pub const {name}: [u32; 4] = [{:#010X}, {:#010X}, {:#010X}, {:#010X}];",
                    words[0], words[1], words[2], words[3]
                )?,
            }
        }
        Ok(())
    }
}

/// The C file the platform's own C compiler lays the records out with: for each record, its size,
/// alignment and the offset and size of each field, as the compiler computes them from the real
/// headers. A test compares it with the Rust layout.
pub fn c_layout_table(out: &mut dyn Write, model: &Model, headers: &[&str]) -> fmt::Result {
    writeln!(
        out,
        "/* @generated by tutti-ara-sys-generator: do not edit. */"
    )?;
    writeln!(
        out,
        "/* The layout the platform's C compiler gives each struct of the ARA headers. */"
    )?;
    writeln!(out, "#include <stddef.h>")?;
    for header in headers {
        writeln!(out, "#include \"{header}\"")?;
    }
    writeln!(out)?;
    writeln!(out, "typedef struct {{")?;
    writeln!(out, "    const char *name;")?;
    writeln!(out, "    size_t offset;")?;
    writeln!(out, "    size_t size;")?;
    writeln!(out, "}} AraFieldLayout;")?;
    writeln!(out, "typedef struct {{")?;
    writeln!(out, "    const char *name;")?;
    writeln!(out, "    size_t size;")?;
    writeln!(out, "    size_t align;")?;
    writeln!(out, "    size_t field_count;")?;
    writeln!(out, "    const AraFieldLayout *fields;")?;
    writeln!(out, "}} AraStructLayout;")?;
    writeln!(out)?;
    writeln!(
        out,
        "#define ARA_FIELD(S, f) {{ #f, offsetof(S, f), sizeof(((S *)0)->f) }}"
    )?;
    writeln!(
        out,
        "/* The alignment of S: where it lands after one char, in a struct that is not packed. */"
    )?;
    writeln!(
        out,
        "#define ARA_ALIGN(S) offsetof(struct {{ char c; S s; }}, s)"
    )?;
    for record in &model.records {
        writeln!(out)?;
        writeln!(
            out,
            "static const AraFieldLayout {}_fields[] = {{",
            record.name
        )?;
        for field in &record.fields {
            writeln!(
                out,
                "    ARA_FIELD(struct {}, {}),",
                record.name, field.name
            )?;
        }
        writeln!(out, "}};")?;
    }
    writeln!(out)?;
    writeln!(out, "const AraStructLayout ara_layouts[] = {{")?;
    for record in &model.records {
        let name = &record.name;
        writeln!(
            out,
            "    {{ \"{name}\", sizeof(struct {name}), ARA_ALIGN(struct {name}), {}, {name}_fields }},",
            record.fields.len()
        )?;
    }
    writeln!(out, "}};")?;
    writeln!(
        out,
        "const size_t ara_layout_count = sizeof(ara_layouts) / sizeof(ara_layouts[0]);"
    )
}

/// `(target_arch, pack)` for each architecture, in the order of the targets.
fn packing_by_arch() -> Vec<(&'static str, usize)> {
    let mut by_arch: Vec<(&'static str, usize)> = Vec::new();
    for target in &TARGETS {
        match by_arch.iter().find(|(arch, _)| *arch == target.arch) {
            Some((_, pack)) => assert_eq!(*pack, target.pack, "one packing for each architecture"),
            None => by_arch.push((target.arch, target.pack)),
        }
    }
    by_arch
}

fn type_string(type_: &Type) -> String {
    match type_ {
        Type::Void => "::core::ffi::c_void".to_string(),
        Type::Char => "::core::ffi::c_char".to_string(),
        Type::SChar => "::core::ffi::c_schar".to_string(),
        Type::UChar => "::core::ffi::c_uchar".to_string(),
        Type::Short => "::core::ffi::c_short".to_string(),
        Type::UShort => "::core::ffi::c_ushort".to_string(),
        Type::Int => "::core::ffi::c_int".to_string(),
        Type::UInt => "::core::ffi::c_uint".to_string(),
        Type::Long => "::core::ffi::c_long".to_string(),
        Type::ULong => "::core::ffi::c_ulong".to_string(),
        Type::LongLong => "::core::ffi::c_longlong".to_string(),
        Type::ULongLong => "::core::ffi::c_ulonglong".to_string(),
        Type::Float => "f32".to_string(),
        Type::Double => "f64".to_string(),
        Type::Signed(n) => format!("i{}", n * 8),
        Type::Unsigned(n) => format!("u{}", n * 8),
        Type::Usize => "usize".to_string(),
        Type::Pointer { is_const, pointee } => format!(
            "*{} {}",
            if *is_const { "const" } else { "mut" },
            type_string(pointee)
        ),
        Type::FnPointer(function) => {
            // `unsafe extern "C"` is `__cdecl` on MSVC (`ARA_CALL`) and the C convention
            // elsewhere: one convention on x86_64 and arm64.
            let params: Vec<String> = function
                .params
                .iter()
                .map(|p| format!("{}: {}", ident(&p.name), type_string(&p.type_)))
                .collect();
            let result = match function.result {
                Type::Void => String::new(),
                ref other => format!(" -> {}", type_string(other)),
            };
            format!(
                "Option<unsafe extern \"C\" fn({}){result}>",
                params.join(", ")
            )
        }
        Type::Record(name) | Type::Typedef(name) => name.clone(),
        Type::Array(len, element) => format!("[{}; {len}]", type_string(element)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn location() -> Location {
        Location {
            file: "h.h".to_string(),
            line: 1,
        }
    }

    /// The text printed for a record of a `u8` and a pointer that the x86_64 targets pack to 9
    /// bytes and the aarch64 ones lay out in 16.
    fn record(packed: bool) -> String {
        let x86 = Layout {
            size: 9,
            align: 1,
            offsets: vec![0, 1],
            field_align: 8,
        };
        let arm = Layout {
            size: 16,
            align: 8,
            offsets: vec![0, 8],
            field_align: 8,
        };
        let on = |target: TargetId| {
            let layout = if TARGETS[target].arch == "x86_64" {
                x86.clone()
            } else {
                arm.clone()
            };
            let mut model = Model::new();
            model.records.push(Record {
                name: "S".to_string(),
                fields: vec![
                    Field {
                        name: "a".to_string(),
                        type_: Type::UChar,
                    },
                    Field {
                        name: "type".to_string(),
                        type_: Type::Pointer {
                            is_const: true,
                            pointee: Box::new(Type::Void),
                        },
                    },
                ],
                location: location(),
                packed,
                layout: Variants::single(target, layout),
            });
            model
        };
        let mut model = on(0);
        for target in 1..TARGETS.len() {
            model.merge(on(target)).unwrap();
        }
        let mut out = String::new();
        RustPrinter::new(&mut out, &model).print().unwrap();
        out
    }

    #[test]
    fn a_packed_record_takes_the_packing_of_each_architecture() {
        let out = record(true);
        assert!(out.contains("#[cfg_attr(target_arch = \"x86_64\", repr(C, packed(1)))]"));
        assert!(out.contains("#[cfg_attr(target_arch = \"aarch64\", repr(C, packed(8)))]"));
    }

    #[test]
    fn an_unpacked_record_is_plain_repr_c() {
        let out = record(false);
        assert!(out.contains("#[repr(C)]\n#[derive(Clone, Copy)]\npub struct S"));
        assert!(!out.contains("packed"));
    }

    #[test]
    fn the_layout_is_asserted_for_each_group_of_targets() {
        let out = record(true);
        assert!(out.contains("#[cfg(target_arch = \"x86_64\")]\nconst _: () = {"));
        assert!(out.contains("#[cfg(target_arch = \"aarch64\")]\nconst _: () = {"));
        assert!(out.contains("assert!(::core::mem::size_of::<S>() == 9);"));
        assert!(out.contains("assert!(::core::mem::size_of::<S>() == 16);"));
        assert!(out.contains("assert!(::core::mem::offset_of!(S, r#type) == 8);"));
    }

    #[test]
    fn debug_copies_each_field_out_of_the_record() {
        let out = record(true);
        assert!(out.contains(".field(\"a\", &{ self.a })"));
        assert!(out.contains(".field(\"type\", &{ self.r#type })"));
    }

    #[test]
    fn a_function_pointer_is_an_optional_c_function() {
        let function = Type::FnPointer(Box::new(FunctionType {
            params: vec![Param {
                name: "ref".to_string(),
                type_: Type::Typedef("ARAInt32".to_string()),
            }],
            result: Type::Void,
        }));
        assert_eq!(
            type_string(&function),
            "Option<unsafe extern \"C\" fn(r#ref: ARAInt32)>"
        );
    }
}
