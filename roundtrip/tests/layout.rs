//! The generated layout of every struct against the platform's own C compiler, which lays the same
//! structs out from the real headers (`c/layout_table.c`, written by the generator from the model
//! and compiled here by `cc`): size, alignment, and the name, offset and size of every field.
//! The assertions inside `bindings.rs` are clang's per-target numbers; this is the other oracle,
//! on whatever OS and CPU runs the test.

use std::collections::BTreeMap;
use std::ffi::CStr;

use roundtrip::{CStructLayout, ara_layout_count, ara_layouts};
use tutti_ara_sys::STRUCTS;

fn c_structs() -> &'static [CStructLayout] {
    // SAFETY: `ara_layouts` is a C array of `ara_layout_count` entries, immutable and static.
    unsafe { core::slice::from_raw_parts(ara_layouts.as_ptr(), ara_layout_count) }
}

fn name(pointer: *const core::ffi::c_char) -> String {
    // SAFETY: every name in the table is a string literal.
    unsafe { CStr::from_ptr(pointer) }
        .to_str()
        .unwrap()
        .to_string()
}

#[test]
fn every_struct_has_the_layout_the_c_compiler_gives_it() {
    let c = c_structs();
    assert_eq!(c.len(), STRUCTS.len(), "the same set of structs");
    let rust: BTreeMap<&str, _> = STRUCTS.iter().map(|s| (s.name, s)).collect();
    for c_struct in c {
        let struct_name = name(c_struct.name);
        let rust_struct = rust
            .get(struct_name.as_str())
            .unwrap_or_else(|| panic!("{struct_name} is in the C table and not in STRUCTS"));
        assert_eq!(rust_struct.size, c_struct.size, "size of {struct_name}");
        assert_eq!(
            rust_struct.align, c_struct.align,
            "alignment of {struct_name}"
        );
        assert_eq!(
            rust_struct.fields.len(),
            c_struct.field_count,
            "field count of {struct_name}"
        );
        // SAFETY: `fields` points at `field_count` entries.
        let c_fields =
            unsafe { core::slice::from_raw_parts(c_struct.fields, c_struct.field_count) };
        for (c_field, rust_field) in c_fields.iter().zip(rust_struct.fields) {
            let field_name = name(c_field.name);
            assert_eq!(rust_field.name, field_name, "field order of {struct_name}");
            assert_eq!(
                rust_field.offset, c_field.offset,
                "offset of {struct_name}::{field_name}"
            );
            assert_eq!(
                rust_field.size, c_field.size,
                "size of {struct_name}::{field_name}"
            );
        }
    }
}

/// `ARAInterface.h` packs by 1 on x86 and by 8 on ARM, `ARAAudioUnit.h` and `ARACLAP.h` not at
/// all: the alignment the C compiler reports says which.
#[test]
fn the_packing_is_the_one_the_header_declares() {
    let align = |wanted: &str| {
        c_structs()
            .iter()
            .find(|s| name(s.name) == wanted)
            .unwrap()
            .align
    };
    let packed = if cfg!(target_arch = "x86_64") { 1 } else { 4 };
    assert_eq!(align("ARAColor"), packed);
    assert_eq!(
        align("ARAFactory"),
        if cfg!(target_arch = "x86_64") { 1 } else { 8 }
    );
    // Not packed: natural alignment of a pointer.
    assert_eq!(align("clap_ara_factory"), 8);
    assert_eq!(align("ARAAudioUnitFactory"), 8);
}
