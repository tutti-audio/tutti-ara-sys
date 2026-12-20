//! The packing of `ARAInterface.h`, as the headers state it: `#pragma pack(push, 1)` on x86 and
//! `pack(8)` on ARM. The figures are worked out from the member lists, not read from the bindings.

use core::mem::{align_of, offset_of, size_of};

use tutti_ara_sys::*;

#[cfg(target_arch = "x86_64")]
const PACK: usize = 1;
#[cfg(target_arch = "aarch64")]
const PACK: usize = 8;

#[test]
fn a_packed_struct_is_aligned_to_the_pack_at_most() {
    assert_eq!(align_of::<ARAMusicalContextProperties>(), PACK);
    assert_eq!(align_of::<ARAFactory>(), PACK);
    assert_eq!(align_of::<ARAContentTimeRange>(), PACK);
    // Four bytes of float, under the pack of 8 on ARM: the pack does not raise an alignment.
    assert_eq!(align_of::<ARAColor>(), PACK.min(4));
}

/// `ARAMusicalContextProperties` is `structSize` (8), `name` (8), `orderIndex` (4), `color` (8, a
/// pointer): 28 bytes with no padding (pack 1), 32 when `color` is padded to its natural 8.
#[test]
fn the_musical_context_properties_have_the_size_the_pack_gives_them() {
    #[cfg(target_arch = "x86_64")]
    {
        assert_eq!(size_of::<ARAMusicalContextProperties>(), 28);
        assert_eq!(offset_of!(ARAMusicalContextProperties, color), 20);
    }
    #[cfg(target_arch = "aarch64")]
    {
        assert_eq!(size_of::<ARAMusicalContextProperties>(), 32);
        assert_eq!(offset_of!(ARAMusicalContextProperties, color), 24);
    }
    assert_eq!(offset_of!(ARAMusicalContextProperties, name), 8);
    assert_eq!(offset_of!(ARAMusicalContextProperties, orderIndex), 16);
}

/// A `MinSize` is the end of the last member the first API generation has: the musical context's
/// is its `structSize` alone, and what follows is optional. The end of a member depends on the pack:
/// `color` ends at 28 on x86 and at 32 on ARM.
#[test]
fn the_min_size_constants_follow_the_members_they_name() {
    assert_eq!(kARAMusicalContextPropertiesMinSize, 8);
    assert_eq!(<ARAMusicalContextProperties as Versioned>::MIN_SIZE, 8);
    #[cfg(target_arch = "x86_64")]
    assert_eq!(implemented_size::<ARAMusicalContextProperties>("color"), 28);
    #[cfg(target_arch = "aarch64")]
    assert_eq!(implemented_size::<ARAMusicalContextProperties>("color"), 32);
    // A document's `name` is a member of its first generation.
    assert_eq!(kARADocumentPropertiesMinSize, 16);
}

/// The struct of `ARACLAP.h` and `ARAAudioUnit.h` are not under the pragma: natural alignment on
/// every target.
#[test]
fn the_clap_and_audio_unit_structs_are_not_packed() {
    assert_eq!(align_of::<clap_ara_factory>(), align_of::<usize>());
    assert_eq!(align_of::<clap_ara_plugin_extension>(), align_of::<usize>());
}

#[test]
fn a_field_is_read_by_value_from_a_packed_struct() {
    let mut properties = ARAMusicalContextProperties::default();
    write_field!(properties, orderIndex, -5);
    write_field!(properties, structSize, 1234);
    assert_eq!(read_field!(properties, orderIndex), -5);
    assert_eq!(read_field!(properties, structSize), 1234);
    // The by-value copy is the only way the derived `Debug` shows it, too.
    let shown = format!("{properties:?}");
    assert!(shown.contains("orderIndex: -5"), "{shown}");
}

#[test]
fn the_default_is_all_zero() {
    let properties = ARAFactory::default();
    // SAFETY: an `ARAFactory` is plain data (integers, pointers and optional function pointers),
    // and a zeroed one is a valid value.
    let zeroed: ARAFactory = unsafe { core::mem::zeroed() };
    // SAFETY: both values are plain data of the same size.
    let (a, b) = unsafe {
        (
            core::slice::from_raw_parts(
                (&raw const properties).cast::<u8>(),
                size_of::<ARAFactory>(),
            ),
            core::slice::from_raw_parts((&raw const zeroed).cast::<u8>(), size_of::<ARAFactory>()),
        )
    };
    assert_eq!(a, b);
    assert!(read_field!(properties, createDocumentControllerWithDocument).is_none());
}
