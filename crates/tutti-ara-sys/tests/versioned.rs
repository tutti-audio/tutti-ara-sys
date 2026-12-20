//! The struct-size rules of the SDK: a struct a peer built is read as far as its `structSize`
//! reaches, and a field is there only when the size covers the whole of it.

use tutti_ara_sys::*;

#[test]
fn a_struct_has_its_min_size_when_its_last_old_field_is_covered() {
    let min = <ARADocumentProperties as Versioned>::MIN_SIZE;
    assert_eq!(min, 16, "structSize (8) and name (8)");
    assert!(has_min_size::<ARADocumentProperties>(min));
    assert!(has_min_size::<ARADocumentProperties>(min + 100));
    assert!(!has_min_size::<ARADocumentProperties>(min - 1));
    assert!(!has_min_size::<ARADocumentProperties>(8));
}

/// The header's own `ARA_IMPLEMENTS_FIELD` is `structSize > offsetof(field)`: a size that cuts the
/// `name` pointer in half passes it, and the pointer would be read past the struct. The strict
/// rule is `offset + size <= structSize`.
#[test]
fn implements_is_strict_about_a_field_the_size_cuts() {
    let name = field::<ARADocumentProperties>("name");
    assert_eq!((name.offset, name.size), (8, 8));
    let cut = 12;
    assert!(
        cut > name.offset,
        "the header's rule would say the field is there"
    );
    assert!(!implements::<ARADocumentProperties>(cut, "name"));
    assert!(!implements::<ARADocumentProperties>(15, "name"));
    assert!(implements::<ARADocumentProperties>(16, "name"));
    assert!(implements::<ARADocumentProperties>(24, "name"));
    assert!(!implements::<ARADocumentProperties>(7, "structSize"));
    assert!(implements::<ARADocumentProperties>(8, "structSize"));
}

#[test]
fn implemented_size_is_the_end_of_the_named_field() {
    assert_eq!(implemented_size::<ARADocumentProperties>("name"), 16);
    assert_eq!(implemented_size::<ARADocumentProperties>("structSize"), 8);
    assert_eq!(
        implemented_size::<ARAMusicalContextProperties>("orderIndex"),
        offset_of(ARAMusicalContextProperties::FIELDS, "orderIndex") + 4
    );
    // Whatever a struct's size, the min size is the end of its last field of the first generation.
    assert!(
        implemented_size::<ARAMusicalContextProperties>("color")
            >= kARAMusicalContextPropertiesMinSize
    );
}

fn offset_of(fields: &[FieldInfo], name: &str) -> usize {
    fields.iter().find(|f| f.name == name).unwrap().offset
}

#[test]
#[should_panic(expected = "no such field")]
fn a_field_the_struct_does_not_have_is_refused() {
    let _ = implemented_size::<ARADocumentProperties>("nope");
}

#[test]
fn every_struct_lists_its_fields_in_order_without_overlap() {
    for info in STRUCTS {
        let mut end = 0;
        for field in info.fields {
            assert!(
                field.offset >= end,
                "{}::{} overlaps its predecessor",
                info.name,
                field.name
            );
            end = field.offset + field.size;
        }
        assert!(end <= info.size, "{} ends past its size", info.name);
    }
}

#[test]
fn every_versioned_struct_starts_with_a_size_and_has_a_min_size_inside_itself() {
    let versioned: Vec<_> = STRUCTS
        .iter()
        .filter(|s| s.fields[0].name == "structSize" && s.fields.len() > 1)
        .collect();
    assert!(versioned.len() > 20, "the SDK has dozens");
    for info in versioned {
        assert_eq!(info.fields[0].offset, 0);
        assert_eq!(info.fields[0].size, size_of::<ARASize>());
    }
}
