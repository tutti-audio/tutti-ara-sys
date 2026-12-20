# tutti-ara-sys

Rust bindings to the ARA Audio Random Access API by Celemony Software GmbH. Raw, unsafe, no
dependencies, generated from the SDK's headers (SDK 2.3, tag `releases/2.3.0`).

"ARA Audio Random Access" is a registered trademark of Celemony Software GmbH. This crate is not
made, endorsed or certified by Celemony Software GmbH.

Structs are `#[repr(C, packed(1))]` on x86_64 and `packed(8)` on aarch64, as the SDK's
`#pragma pack` says; never take a reference to a field, use `read_field!` and `write_field!`.
Function tables are `Option<unsafe extern "C" fn(..)>`, enums are `i32` aliases with constants, and
`MIN_SIZE`, `implements` and `implemented_size` carry the SDK's structure-size rules. 32-bit targets
do not compile.

The repository (generator, C round-trip tests, SDK submodule) has the details; `NOTICE` names the
SDK tag and commit.

Licence: our own code is MIT OR Apache-2.0. The generated `bindings.rs` (derived from the SDK) and
the SDK headers in `include/ARA_API` (unmodified) are Copyright Celemony Software GmbH, under the
Apache License 2.0. So the crate as a whole is `(MIT OR Apache-2.0) AND Apache-2.0`; see `NOTICE`.
