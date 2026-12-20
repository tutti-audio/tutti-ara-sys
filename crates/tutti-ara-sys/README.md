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

Licence: MIT for our own code, Apache-2.0 for the generated `bindings.rs` (derived from the SDK,
Copyright Celemony Software GmbH).
