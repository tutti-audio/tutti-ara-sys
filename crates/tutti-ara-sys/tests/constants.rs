//! Enums are `int32` aliases with constants, never Rust enums; function tables are optional
//! `extern "C"` pointers.

use core::mem::size_of;

use tutti_ara_sys::*;

#[test]
fn an_enum_is_the_integer_alias_the_header_typedefs() {
    let generation: ARAAPIGeneration = 6;
    let as_int: i32 = generation;
    assert_eq!(as_int, kARAAPIGeneration_2_3_Final);
    // An out-of-range value is a legal value of the type: the host may send what the plug-in has
    // never heard of.
    let unknown: ARAContentType = 9999;
    assert_ne!(unknown, kARAContentTypeNotes);
    assert_eq!(size_of::<ARAAPIGeneration>(), 4);
    assert_eq!(size_of::<ARAContentType>(), 4);
}

#[test]
fn the_generations_count_up_and_the_old_ones_are_x86_only() {
    assert_eq!(kARAAPIGeneration_2_0_Final, 4);
    assert_eq!(kARAAPIGeneration_2_3_Final, 6);
    #[cfg(target_arch = "x86_64")]
    {
        assert_eq!(kARAAPIGeneration_1_0_Draft, 1);
        assert_eq!(kARAAPIGeneration_1_0_Final, 2);
        assert_eq!(kARAAPIGeneration_2_0_Draft, 3);
    }
}

#[test]
fn the_bool_constants_are_the_header_s() {
    assert_eq!((kARAFalse, kARATrue), (0, 1));
}

#[test]
fn a_function_table_slot_is_an_optional_unsafe_extern_c_pointer() {
    // A slot is as large as a pointer, and an empty one is `None` (the null pointer).
    assert_eq!(
        size_of::<Option<unsafe extern "C" fn()>>(),
        size_of::<usize>()
    );
    let table = ARAPlaybackControllerInterface::default();
    assert!(read_field!(table, requestStartPlayback).is_none());
    static CALLED_WITH: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
    unsafe extern "C" fn start(host_ref: ARAPlaybackControllerHostRef) {
        CALLED_WITH.store(host_ref as usize, core::sync::atomic::Ordering::SeqCst);
    }
    let mut table = table;
    table.requestStartPlayback = Some(start);
    // The slot's type is the `Option<unsafe extern "C" fn(ref)>` of the header's signature.
    let slot: Option<unsafe extern "C" fn(ARAPlaybackControllerHostRef)> =
        read_field!(table, requestStartPlayback);
    // Calling it through the slot reaches the function with the host ref as the first argument.
    // SAFETY: `start` only records its argument.
    unsafe { slot.unwrap()(0x1234 as ARAPlaybackControllerHostRef) };
    assert_eq!(
        CALLED_WITH.load(core::sync::atomic::Ordering::SeqCst),
        0x1234
    );
}

#[test]
fn the_string_constants_are_c_strings_and_the_ids_four_words() {
    assert_eq!(
        kARAMainFactoryClass.to_str().unwrap(),
        "ARA Main Factory Class"
    );
    assert_eq!(
        CLAP_EXT_ARA_FACTORY.to_str().unwrap(),
        "org.ara-audio.ara.factory/2"
    );
    assert_eq!(
        CLAP_EXT_ARA_PLUGINEXTENSION.to_str().unwrap(),
        "org.ara-audio.ara.pluginextension/2"
    );
    assert_eq!(
        IMainFactory_iid,
        [0xDB2A1669, 0xFAFD42A5, 0xA82F864F, 0x7B6872EA]
    );
    assert_eq!(
        IPlugInEntryPoint_iid,
        [0x12814E54, 0xA1CE4076, 0x82B96813, 0x16950BD6]
    );
    assert_eq!(
        IPlugInEntryPoint2_iid,
        [0xCD9A5913, 0xC9EB46D7, 0x96CA53AD, 0xD1DB89F5]
    );
}
