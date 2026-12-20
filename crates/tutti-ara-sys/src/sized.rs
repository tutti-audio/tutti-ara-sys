//! The versioned structs: what the host may say about a struct it is given or builds.
//!
//! Each struct of the API that starts with `structSize` grows by addenda in later API
//! generations: its first revision is `MIN_SIZE`, and the `structSize` a side writes says how
//! much of the struct it has. A host reads a plug-in's struct only as far as the plug-in's
//! `structSize` covers, and writes the `structSize` of the part it implements, never
//! `size_of::<T>()`, which grows when the headers do.
//!
//! The header's own `ARA_IMPLEMENTS_FIELD` answers `structSize > offsetof(field)`, which is
//! `true` for a `structSize` that ends inside the field. [`implements`] is stricter: the field
//! must lie wholly inside `structSize`.

/// A field of a versioned struct: its name, offset and size in the layout of the target.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FieldInfo {
    /// The name the header gives the field.
    pub name: &'static str,
    /// The byte offset of the field in the struct (clang's, asserted by the bindings).
    pub offset: usize,
    /// The size of the field in bytes.
    pub size: usize,
}

impl FieldInfo {
    /// The first byte after the field: the least `structSize` that covers it.
    pub const fn end(&self) -> usize {
        self.offset + self.size
    }
}

/// A struct of the headers: its name and the layout of its fields on this target.
///
/// Implemented by the generated bindings for each struct; never implement it for another type.
pub trait Struct: Copy + 'static {
    /// The struct's name in the header.
    const NAME: &'static str;
    /// Every field, in declaration order, with its offset and size on this target.
    const FIELDS: &'static [FieldInfo];
}

/// A struct that starts with `structSize` (ARA's "versioned structs").
///
/// Implemented by the generated bindings for each of them; never implement it for another type.
pub trait Versioned: Struct {
    /// The `structSize` of the first revision of the struct: the header's `k...MinSize`. A struct
    /// that claims less is malformed.
    const MIN_SIZE: usize;
}

/// A struct with its size, alignment and fields on this target: one entry of [`STRUCTS`](crate::STRUCTS).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StructInfo {
    /// The struct's name in the header.
    pub name: &'static str,
    /// `size_of` the struct.
    pub size: usize,
    /// `align_of` the struct.
    pub align: usize,
    /// Its fields, in declaration order.
    pub fields: &'static [FieldInfo],
}

const fn same_name(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// The field `name` of `T`.
///
/// # Panics
///
/// Panics (in a `const` context, fails to compile) when `T` has no field of that name.
pub const fn field<T: Struct>(name: &str) -> &'static FieldInfo {
    let mut i = 0;
    while i < T::FIELDS.len() {
        if same_name(T::FIELDS[i].name, name) {
            return &T::FIELDS[i];
        }
        i += 1;
    }
    panic!("the struct has no such field");
}

/// Whether a struct whose `structSize` is `struct_size` holds the whole of the field `field`:
/// `offset + size <= structSize`.
///
/// # Panics
///
/// Panics when `T` has no field named `field`.
pub const fn implements<T: Struct>(struct_size: usize, field_name: &str) -> bool {
    field::<T>(field_name).end() <= struct_size
}

/// The `structSize` a side that implements `T` up to and including `last_field` writes: the end of
/// that field (the header's `ARA_IMPLEMENTED_STRUCT_SIZE`).
///
/// # Panics
///
/// Panics when `T` has no field named `last_field`.
pub const fn implemented_size<T: Struct>(last_field: &str) -> usize {
    field::<T>(last_field).end()
}

/// Whether `struct_size` is at least the first revision of `T`.
pub const fn has_min_size<T: Versioned>(struct_size: usize) -> bool {
    struct_size >= T::MIN_SIZE
}

/// Reads a field of a struct (or of a place such as `*pointer`) by value.
///
/// The bindings' structs are `packed` on x86_64, so a field may be unaligned and **a reference to
/// one is a compile error** (E0793). A by-value copy is the one way to read it; this macro is
/// that copy, named so a reader sees what it is for.
///
/// ```
/// use tutti_ara_sys::{ARADocumentProperties, read_field};
///
/// let properties = ARADocumentProperties::default();
/// let size = read_field!(properties, structSize);
/// assert_eq!(size, 0);
/// ```
///
/// A reference does not compile on a packed struct:
///
/// ```compile_fail,E0793
/// # #[cfg(target_arch = "x86_64")]
/// # {
/// let properties = tutti_ara_sys::ARADocumentProperties::default();
/// let _reference = &properties.structSize;
/// # }
/// # #[cfg(not(target_arch = "x86_64"))]
/// # compile_error!("E0793: only the x86_64 layout is packed to 1");
/// ```
#[macro_export]
macro_rules! read_field {
    ($place:expr, $field:ident) => {{ $place.$field }};
}

/// Writes a field of a struct (or of a place such as `*pointer`) by value, the twin of
/// [`read_field!`].
///
/// ```
/// use tutti_ara_sys::{ARADocumentProperties, read_field, write_field};
///
/// let mut properties = ARADocumentProperties::default();
/// write_field!(properties, structSize, 16);
/// assert_eq!(read_field!(properties, structSize), 16);
/// ```
#[macro_export]
macro_rules! write_field {
    ($place:expr, $field:ident, $value:expr) => {{
        $place.$field = $value;
    }};
}
