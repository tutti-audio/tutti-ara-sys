//! Raw, `unsafe` Rust bindings to the ARA Audio Random Access API by Celemony Software GmbH
//! (SDK 2.3), generated from the SDK's headers.
//!
//! "ARA Audio Random Access" is a registered trademark of Celemony Software GmbH. This crate is
//! a binding to that API: it is not made, endorsed or certified by Celemony Software GmbH, and
//! says nothing about whether software built on it is compatible with ARA hosts or plug-ins.
//!
//! These bindings are the C ABI and nothing else. The safe host binding built on them is
//! `tutti-ara` in [tutti-plugin-formats](https://github.com/tutti-audio/tutti-plugin-formats).
//!
//! The bindings are generated and committed (`src/bindings.rs`), from the SDK headers vendored
//! unmodified at the release commit recorded in `NOTICE`; building this crate needs no SDK and no
//! libclang, and it has no dependencies. The generated file carries Celemony's copyright and
//! Apache-2.0 notice in its header and says that it was modified.
//!
//! # What is here
//!
//! * `ARAInterface.h`: every type, struct, enum constant and function-pointer table. Names are
//!   the header's.
//! * `ARAAudioFileChunks.h`: the XML element names (`kARAXMLName_...`), all thirteen. The header
//!   defines twelve of them for C and the thirteenth, `kARAXMLName_CreateDistinctAudioModification`,
//!   only for C++: the generator reads the C++ branch.
//! * `ARACLAP.h`: the extension ids and plug-in feature strings as `&CStr`, and the two function
//!   tables, over an opaque [`clap_plugin`].
//! * `ARAVST3.h`: the interface ids (`IMainFactory_iid`, ... as the four words of
//!   `DECLARE_CLASS_IID`) and `kARAMainFactoryClass`. The header's C++ interface classes are
//!   the VST3 glue's concern.
//! * `ARAAudioUnit.h`: its constants and two structs (`OSType` is a `u32`).
//!
//! # Packing
//!
//! `ARAInterface.h` packs its structs with `#pragma pack(1)` on x86 and `#pragma pack(8)` on ARM.
//! The structs are `#[repr(C, packed(1))]` on `x86_64` and `#[repr(C, packed(8))]` on `aarch64`,
//! selected by `cfg(target_arch)`. Every struct carries compile-time assertions of its size,
//! alignment and field offsets, taken from clang's layout of the header for each supported
//! target: x86_64 and aarch64, on Linux, macOS and Windows (MSVC). Any other target, 32-bit ones
//! included, fails with a `compile_error!`.
//!
//! A reference to a field of a packed struct does not compile (E0793), so read and write fields
//! by value: [`read_field!`] and [`write_field!`], or a plain `{ s.field }`. The structs'
//! [`Debug`](core::fmt::Debug) impls copy fields out for the same reason. [`Default`] is all
//! zero: integers `0`, pointers and function pointers null.
//!
//! # Function tables
//!
//! A table's entries are `Option<unsafe extern "C" fn(..)>`: `None` is a null pointer. `ARA_CALL`
//! is `__cdecl` on MSVC and nothing elsewhere, which is the C convention on x86_64 and arm64.
//!
//! # Enums
//!
//! The header's enums are `ARAInt32` aliases with constants beside them (`ARAAPIGeneration`,
//! `kARAAPIGeneration_2_3_Final`, ...), never Rust enums: the other side may hand over a value
//! the header does not list. A constant the header defines on some CPUs only (the 1.x and draft
//! generations exist `#if !ARA_CPU_ARM`) is defined on those targets only.
//!
//! # Versioned structs
//!
//! A struct that starts with `structSize` implements [`Versioned`]: [`Versioned::MIN_SIZE`] is the
//! header's `k...MinSize`, [`Struct::FIELDS`] the offset and size of each field. A host writes
//! `structSize` with [`implemented_size`] (never `size_of`), and reads a plug-in's struct only as
//! far as [`implements`] says. [`implements`] is stricter than the header's `ARA_IMPLEMENTS_FIELD`:
//! a `structSize` that ends inside a field does not implement it.

#![no_std]
#![allow(clippy::all)]

#[cfg(not(target_pointer_width = "64"))]
compile_error!(
    "tutti-ara-sys is 64-bit only: ARA's first generations exist only on x86, and the packing and \
     layout assertions are for x86_64 and aarch64"
);

// Written by the generator and checked by regenerating, not by rustfmt.
#[rustfmt::skip]
#[allow(
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    missing_docs,
    missing_debug_implementations,
    unreachable_pub,
    rustdoc::broken_intra_doc_links
)]
mod bindings;
mod sized;

pub use bindings::*;
pub use sized::*;
