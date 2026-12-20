//! The C99 test plug-in and the generated layout table, as Rust declares them.
//!
//! Never published: it holds what the tests of `tutti-ara-sys` call across the C boundary. The
//! structs the C side hands over are the generated ones.

#![allow(missing_docs, unreachable_pub)]

use core::ffi::{c_char, c_int, c_void};

use tutti_ara_sys::*;

/// One field of a struct, as the platform's C compiler lays it out (`layout_table.c`).
#[repr(C)]
#[derive(Debug)]
pub struct CFieldLayout {
    pub name: *const c_char,
    pub offset: usize,
    pub size: usize,
}

/// One struct, as the platform's C compiler lays it out.
#[repr(C)]
#[derive(Debug)]
pub struct CStructLayout {
    pub name: *const c_char,
    pub size: usize,
    pub align: usize,
    pub field_count: usize,
    pub fields: *const CFieldLayout,
}

unsafe extern "C" {
    pub static ara_layouts: [CStructLayout; 0];
    pub static ara_layout_count: usize;

    pub fn ara_test_factory() -> *const ARAFactory;
    pub fn ara_test_slot(table: *const c_char, field: *const c_char) -> *const c_void;
    pub fn ara_test_bind(
        controller: ARADocumentControllerRef,
        known: ARAPlugInInstanceRoleFlags,
        assigned: ARAPlugInInstanceRoleFlags,
    ) -> *const ARAPlugInExtensionInstance;
    pub fn ara_test_seen_config_size() -> ARASize;
    pub fn ara_test_seen_generation() -> ARAAPIGeneration;
    pub fn ara_test_seen_host_size() -> ARASize;
    pub fn ara_test_seen_document_name() -> *const c_char;
    pub fn ara_test_seen_context_name() -> *const c_char;
    pub fn ara_test_seen_order_index() -> ARAInt32;
    pub fn ara_test_seen_color(rgb: *mut f32) -> c_int;
    pub fn ara_test_raise_assert(
        category: ARAAssertCategory,
        argument: *const c_void,
        text: *const c_char,
    );
    pub fn ara_test_exercise_host() -> c_int;
}
