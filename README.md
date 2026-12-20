# tutti-ara-sys

Rust bindings to the ARA Audio Random Access API by Celemony Software GmbH. Raw, unsafe, no
dependencies, generated from the SDK's headers (SDK 2.3, tag `releases/2.3.0`, vendored as the
submodule `vendor/ARA_API`).

"ARA Audio Random Access" is a registered trademark of Celemony Software GmbH. This crate is not
made, endorsed or certified by Celemony Software GmbH.

## What it holds

- Every struct of `ARAInterface.h`, `ARAAudioUnit.h` and `ARACLAP.h`, laid out as the headers lay
  them out: `#[repr(C, packed(1))]` on x86_64 and `packed(8)` on aarch64, as `ARAInterface.h`'s
  `#pragma pack` says. 32-bit targets are a `compile_error!`.
- Function tables as `Option<unsafe extern "C" fn(..)>`; enums as `i32` aliases with constants.
- The structure-size rules (`MIN_SIZE`, `implements`, `implemented_size`) and by-value field
  access (`read_field!`, `write_field!`), since a reference to a packed field is undefined.
- The XML keys of `ARAAudioFileChunks.h` (all thirteen, including the one its C branch lacks) and
  the plain constants of `ARACLAP.h` and `ARAVST3.h`.

## Layout

| Path | What |
| --- | --- |
| `crates/tutti-ara-sys` | the crate; `src/bindings.rs` is generated, never edited |
| `generator` | the libclang generator (`cargo run -p tutti-ara-sys-generator -- vendor/ARA_API crates/tutti-ara-sys/src/bindings.rs roundtrip/c/layout_table.c`) |
| `roundtrip` | tests against the platform C compiler: a C99 plug-in driven through the bindings, and the layout of every struct as `cc` lays it out |
| `vendor/ARA_API` | the SDK, a submodule, pinned in `sdk-pin.txt` |

## Checks

- `cargo test --workspace`: the C round trip, the layout against the platform compiler, the header
  scans, the SDK pin, the notices.
- Layout assertions for six targets (x86_64 and aarch64 on Linux, macOS and Windows MSVC) are
  generated from clang's layout of the headers, never from the Rust output, and compiled into the
  crate as `const` assertions.
- CI regenerates the bindings and fails on any diff.

## Licence

Our own code is MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`). The generated `bindings.rs`
is derived from the ARA SDK, and the published crate carries the SDK headers unmodified in
`include/ARA_API`; both are Copyright Celemony Software GmbH, under the Apache License 2.0
(`LICENSE-APACHE`, the SDK's own `LICENSE.txt`). The crate's licence is therefore
`(MIT OR Apache-2.0) AND Apache-2.0`; see `NOTICE`.
