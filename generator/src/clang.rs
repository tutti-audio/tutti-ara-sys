// Adapted from `com-scrape` (https://github.com/coupler-rs/vst3-rs), Copyright (c) Micah Johnston,
// MIT OR Apache-2.0; see NOTICE. Changes: no search for a system toolchain, a C99 mode beside the
// C++ one (the SDK's headers are plain C), function types, alignment and offset queries.

//! A small safe layer over libclang: the cursor and type queries the parser needs.

use std::any::Any;
use std::error::Error;
use std::ffi::{CStr, CString, c_char, c_int, c_longlong, c_uint, c_ulong, c_void};
use std::fmt::Display;
use std::marker::PhantomData;
use std::mem::MaybeUninit;
use std::ops::Deref;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::PathBuf;
use std::ptr::NonNull;
use std::{fmt, ptr, slice};

use clang_sys::*;

macro_rules! c_str {
    ($str:literal) => {
        concat!($str, "\0").as_ptr() as *const c_char
    };
}

pub struct TranslationUnit {
    index: CXIndex,
    unit: CXTranslationUnit,
}

/// The language a translation unit is parsed as.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum Language {
    /// C99, as the SDK's headers are written.
    C,
    /// C++14: only for the one header whose C++ branch holds what its C branch lacks.
    Cxx,
}

impl TranslationUnit {
    /// Parses `source` as `language` for the clang triple `target`. No system header is read:
    /// `system_include_paths` hold the stand-ins for the C library's `stddef.h` and `stdint.h`, so
    /// the result does not depend on the host. `include_paths` hold the SDK's headers and the
    /// generator's stand-ins for the platform headers they name.
    pub fn new(
        source: &str,
        language: Language,
        include_paths: &[PathBuf],
        system_include_paths: &[PathBuf],
        target: &str,
    ) -> Result<TranslationUnit, Box<dyn Error>> {
        let mut args: Vec<String> = match language {
            Language::C => vec!["-x", "c", "-std=c99"],
            Language::Cxx => vec!["-x", "c++", "-std=c++14", "-nostdinc++"],
        }
        .into_iter()
        .map(str::to_string)
        .collect();
        args.extend(
            ["-nostdinc", "-target", target]
                .into_iter()
                .map(str::to_string),
        );

        for path in system_include_paths {
            args.push("-isystem".to_string());
            args.push(path.to_str().unwrap().to_string());
        }

        for include_path in include_paths {
            args.push("-I".to_string());
            args.push(include_path.to_str().unwrap().to_string());
        }

        let args_cstrs = args
            .iter()
            .map(|s| CString::new(&**s).unwrap())
            .collect::<Vec<_>>();
        let args_ptrs = args_cstrs.iter().map(|s| s.as_ptr()).collect::<Vec<_>>();

        unsafe {
            let index = clang_createIndex(0, 0);

            let filename = c_str!("header.h");
            let mut sources = [CXUnsavedFile {
                Filename: filename,
                Contents: source.as_ptr() as *const c_char,
                Length: source.len() as c_ulong,
            }];

            let mut unit = MaybeUninit::uninit();
            let result = clang_parseTranslationUnit2(
                index,
                filename,
                args_ptrs.as_ptr(),
                args_ptrs.len() as c_int,
                sources.as_mut_ptr(),
                sources.len() as u32,
                CXTranslationUnit_DetailedPreprocessingRecord,
                unit.as_mut_ptr(),
            );
            let unit = unit.assume_init();

            if result != CXError_Success {
                clang_disposeIndex(index);
                return Err("error building translation unit".into());
            }

            let mut has_error = false;
            let mut error = String::new();
            let num_diagnostics = clang_getNumDiagnostics(unit) as usize;
            for i in 0..num_diagnostics {
                let diagnostic = clang_getDiagnostic(unit, i as c_uint);
                if clang_getDiagnosticSeverity(diagnostic) >= CXDiagnostic_Error {
                    has_error = true;

                    let opts = clang_defaultDiagnosticDisplayOptions();
                    let str = StringRef::from_raw(clang_formatDiagnostic(diagnostic, opts));
                    error.push_str(str.to_str().unwrap());
                    error.push('\n');
                }
            }
            if has_error {
                clang_disposeIndex(index);
                return Err(error.into());
            }

            Ok(TranslationUnit { index, unit })
        }
    }

    pub fn cursor(&self) -> Cursor<'_> {
        unsafe { Cursor::from_raw(clang_getTranslationUnitCursor(self.unit)) }
    }
}

impl Drop for TranslationUnit {
    fn drop(&mut self) {
        unsafe {
            clang_disposeTranslationUnit(self.unit);
            clang_disposeIndex(self.index);
        }
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum CursorKind {
    TypedefDecl,
    EnumDecl,
    EnumConstantDecl,
    VarDecl,
    StructDecl,
    UnionDecl,
    FieldDecl,
    ParmDecl,
    MacroDefinition,
    Other,
}

pub struct Cursor<'a> {
    cursor: CXCursor,
    _marker: PhantomData<&'a ()>,
}

impl<'a> Cursor<'a> {
    unsafe fn from_raw(cursor: CXCursor) -> Cursor<'a> {
        Cursor {
            cursor,
            _marker: PhantomData,
        }
    }

    pub fn kind(&self) -> CursorKind {
        #[allow(non_upper_case_globals)]
        match unsafe { clang_getCursorKind(self.cursor) } {
            CXCursor_TypedefDecl => CursorKind::TypedefDecl,
            CXCursor_EnumDecl => CursorKind::EnumDecl,
            CXCursor_EnumConstantDecl => CursorKind::EnumConstantDecl,
            CXCursor_VarDecl => CursorKind::VarDecl,
            CXCursor_StructDecl => CursorKind::StructDecl,
            CXCursor_UnionDecl => CursorKind::UnionDecl,
            CXCursor_FieldDecl => CursorKind::FieldDecl,
            CXCursor_ParmDecl => CursorKind::ParmDecl,
            CXCursor_MacroDefinition => CursorKind::MacroDefinition,
            _ => CursorKind::Other,
        }
    }

    pub fn name(&self) -> StringRef<'a> {
        unsafe { StringRef::from_raw(clang_getCursorSpelling(self.cursor)) }
    }

    pub fn is_anonymous(&self) -> bool {
        unsafe { clang_Cursor_isAnonymous(self.cursor) != 0 }
    }

    pub fn location(&self) -> Location<'a> {
        unsafe { Location::from_raw(clang_getCursorLocation(self.cursor)) }
    }

    pub fn is_in_system_header(&self) -> bool {
        unsafe {
            let location = clang_getCursorLocation(self.cursor);
            clang_Location_isInSystemHeader(location) != 0
        }
    }

    pub fn is_definition(&self) -> bool {
        unsafe { clang_equalCursors(self.cursor, clang_getCursorDefinition(self.cursor)) != 0 }
    }

    /// The definition of what the cursor declares, if there is one. (`Type::declaration` may
    /// answer a forward declaration.)
    pub fn has_definition(&self) -> bool {
        unsafe {
            clang_equalCursors(
                clang_getNullCursor(),
                clang_getCursorDefinition(self.cursor),
            ) == 0
        }
    }

    pub fn type_(&self) -> Option<Type<'a>> {
        let type_ = unsafe { clang_getCursorType(self.cursor) };
        if type_.kind == CXType_Invalid {
            None
        } else {
            Some(unsafe { Type::from_raw(type_) })
        }
    }

    pub fn typedef_underlying_type(&self) -> Option<Type<'a>> {
        let type_ = unsafe { clang_getTypedefDeclUnderlyingType(self.cursor) };
        if type_.kind == CXType_Invalid {
            None
        } else {
            Some(unsafe { Type::from_raw(type_) })
        }
    }

    pub fn enum_constant_value(&self) -> Option<c_longlong> {
        if self.kind() == CursorKind::EnumConstantDecl {
            unsafe { Some(clang_getEnumConstantDeclValue(self.cursor)) }
        } else {
            None
        }
    }

    /// The offset of a field within its record, in bits, as clang lays the record out.
    pub fn field_offset_bits(&self) -> Option<usize> {
        let offset = unsafe { clang_Cursor_getOffsetOfField(self.cursor) };
        usize::try_from(offset).ok()
    }

    pub fn is_bit_field(&self) -> bool {
        unsafe { clang_Cursor_isBitField(self.cursor) != 0 }
    }

    pub fn is_macro_function_like(&self) -> bool {
        unsafe { clang_Cursor_isMacroFunctionLike(self.cursor) != 0 }
    }

    pub fn evaluate(&self) -> EvalResult<'a> {
        unsafe { EvalResult::from_raw(clang_Cursor_Evaluate(self.cursor)) }
    }

    pub fn tokens(&self) -> Tokens<'a> {
        unsafe {
            let unit = clang_Cursor_getTranslationUnit(self.cursor);

            let extent = clang_getCursorExtent(self.cursor);
            let start = Location::from_raw(clang_getRangeStart(extent)).file_location();
            let end = Location::from_raw(clang_getRangeEnd(extent)).file_location();

            let physical_start = clang_getLocationForOffset(unit, start.file, start.offset);
            let physical_end = clang_getLocationForOffset(unit, end.file, end.offset);
            let physical_extent = clang_getRange(physical_start, physical_end);

            let mut ptr = NonNull::dangling().as_ptr();
            let mut len = 0;
            clang_tokenize(unit, physical_extent, &mut ptr, &mut len);

            Tokens::from_raw(unit, ptr, len as usize)
        }
    }

    pub fn visit_children<F, E>(&self, mut callback: F) -> Result<(), E>
    where
        F: FnMut(&Cursor) -> Result<(), E>,
    {
        extern "C" fn visitor<E>(
            cursor: CXCursor,
            _parent: CXCursor,
            client_data: CXClientData,
        ) -> CXChildVisitResult {
            let data_ptr = client_data as *mut Data<E>;

            // If a re-entrant call to visit_children panicked, continue unwinding
            let data = unsafe { &*data_ptr };
            if data.panic.is_some() {
                return CXChildVisit_Break;
            }

            let result = catch_unwind(AssertUnwindSafe(|| unsafe {
                let data = &mut *data_ptr;
                (data.callback)(&Cursor::from_raw(cursor))
            }));

            match result {
                Ok(res) => match res {
                    Ok(()) => CXChildVisit_Continue,
                    Err(err) => {
                        let data = unsafe { &mut *data_ptr };
                        data.result = Err(err);
                        CXChildVisit_Break
                    }
                },
                Err(panic) => {
                    let data = unsafe { &mut *data_ptr };
                    data.panic = Some(panic);

                    CXChildVisit_Break
                }
            }
        }

        struct Data<'c, E> {
            callback: &'c mut dyn FnMut(&Cursor) -> Result<(), E>,
            result: Result<(), E>,
            panic: Option<Box<dyn Any + Send + 'static>>,
        }
        let mut data = Data {
            callback: &mut callback,
            result: Ok(()),
            panic: None,
        };

        unsafe {
            clang_visitChildren(
                self.cursor,
                visitor::<E>,
                &mut data as *mut Data<E> as *mut c_void,
            );
        }

        if let Some(panic) = data.panic {
            resume_unwind(panic);
        }

        data.result
    }
}

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub enum TypeKind {
    Void,
    Bool,
    #[allow(non_camel_case_types)]
    Char_U,
    UChar,
    UShort,
    UInt,
    ULong,
    ULongLong,
    #[allow(non_camel_case_types)]
    Char_S,
    SChar,
    Short,
    Int,
    Long,
    LongLong,
    Float,
    Double,
    Pointer,
    Record,
    Enum,
    Typedef,
    ConstantArray,
    Elaborated,
    FunctionProto,
    FunctionNoProto,
    IncompleteArray,
    Other,
}

#[derive(Clone, Copy)]
pub struct Type<'a> {
    type_: CXType,
    _marker: PhantomData<&'a ()>,
}

impl<'a> Type<'a> {
    unsafe fn from_raw(type_: CXType) -> Type<'a> {
        Type {
            type_,
            _marker: PhantomData,
        }
    }

    pub fn kind(&self) -> TypeKind {
        #[allow(non_upper_case_globals)]
        match self.type_.kind {
            CXType_Void => TypeKind::Void,
            CXType_Bool => TypeKind::Bool,
            CXType_Char_U => TypeKind::Char_U,
            CXType_UChar => TypeKind::UChar,
            CXType_UShort => TypeKind::UShort,
            CXType_UInt => TypeKind::UInt,
            CXType_ULong => TypeKind::ULong,
            CXType_ULongLong => TypeKind::ULongLong,
            CXType_Char_S => TypeKind::Char_S,
            CXType_SChar => TypeKind::SChar,
            CXType_Short => TypeKind::Short,
            CXType_Int => TypeKind::Int,
            CXType_Long => TypeKind::Long,
            CXType_LongLong => TypeKind::LongLong,
            CXType_Float => TypeKind::Float,
            CXType_Double => TypeKind::Double,
            CXType_Pointer => TypeKind::Pointer,
            CXType_Record => TypeKind::Record,
            CXType_Enum => TypeKind::Enum,
            CXType_Typedef => TypeKind::Typedef,
            CXType_ConstantArray => TypeKind::ConstantArray,
            CXType_Elaborated => TypeKind::Elaborated,
            CXType_FunctionProto => TypeKind::FunctionProto,
            CXType_FunctionNoProto => TypeKind::FunctionNoProto,
            CXType_IncompleteArray => TypeKind::IncompleteArray,
            _ => TypeKind::Other,
        }
    }

    pub fn is_const(&self) -> bool {
        unsafe { clang_isConstQualifiedType(self.type_) != 0 }
    }

    /// The size in bytes, if the type is complete.
    pub fn size(&self) -> Option<usize> {
        usize::try_from(unsafe { clang_Type_getSizeOf(self.type_) }).ok()
    }

    /// The alignment in bytes, if the type is complete.
    pub fn align(&self) -> Option<usize> {
        usize::try_from(unsafe { clang_Type_getAlignOf(self.type_) }).ok()
    }

    pub fn name(&self) -> StringRef<'a> {
        unsafe { StringRef::from_raw(clang_getTypeSpelling(self.type_)) }
    }

    /// The result type of a function type.
    pub fn result_type(&self) -> Option<Type<'a>> {
        let result = unsafe { clang_getResultType(self.type_) };
        if result.kind == CXType_Invalid {
            None
        } else {
            Some(unsafe { Type::from_raw(result) })
        }
    }

    /// The number of parameters of a function type.
    pub fn num_arg_types(&self) -> Option<usize> {
        usize::try_from(unsafe { clang_getNumArgTypes(self.type_) }).ok()
    }

    /// The type of parameter `index` of a function type, as the type of the function has it
    /// (an array parameter has decayed to a pointer).
    pub fn arg_type(&self, index: usize) -> Option<Type<'a>> {
        let arg = unsafe { clang_getArgType(self.type_, index as c_uint) };
        if arg.kind == CXType_Invalid {
            None
        } else {
            Some(unsafe { Type::from_raw(arg) })
        }
    }

    pub fn is_variadic(&self) -> bool {
        unsafe { clang_isFunctionTypeVariadic(self.type_) != 0 }
    }

    pub fn declaration(&self) -> Cursor<'a> {
        unsafe { Cursor::from_raw(clang_getTypeDeclaration(self.type_)) }
    }

    pub fn canonical_type(&self) -> Type<'a> {
        unsafe { Type::from_raw(clang_getCanonicalType(self.type_)) }
    }

    pub fn pointee(&self) -> Option<Type<'a>> {
        let pointee = unsafe { clang_getPointeeType(self.type_) };
        if pointee.kind == CXType_Invalid {
            None
        } else {
            Some(unsafe { Type::from_raw(pointee) })
        }
    }

    pub fn typedef_name(&self) -> Option<StringRef<'a>> {
        let name = unsafe { StringRef::from_raw(clang_getTypedefName(self.type_)) };
        if name.to_bytes().is_empty() {
            None
        } else {
            Some(name)
        }
    }

    pub fn array_size(&self) -> Option<usize> {
        let size = unsafe { clang_getArraySize(self.type_) };
        if size == -1 {
            None
        } else {
            Some(size as usize)
        }
    }

    pub fn array_element_type(&self) -> Option<Type<'a>> {
        let element_type = unsafe { clang_getArrayElementType(self.type_) };
        if element_type.kind == CXType_Invalid {
            None
        } else {
            Some(unsafe { Type::from_raw(element_type) })
        }
    }

    pub fn named_type(&self) -> Option<Type<'a>> {
        let named_type = unsafe { clang_Type_getNamedType(self.type_) };
        if named_type.kind == CXType_Invalid {
            None
        } else {
            Some(unsafe { Type::from_raw(named_type) })
        }
    }
}

pub struct Location<'a> {
    location: CXSourceLocation,
    _marker: PhantomData<&'a ()>,
}

impl<'a> Location<'a> {
    unsafe fn from_raw(location: CXSourceLocation) -> Location<'a> {
        Location {
            location,
            _marker: PhantomData,
        }
    }

    pub fn file_location(&self) -> FileLocation<'a> {
        let mut file = ptr::null_mut();
        let mut line = 0;
        let mut column = 0;
        let mut offset = 0;
        unsafe {
            clang_getFileLocation(
                self.location,
                &mut file,
                &mut line,
                &mut column,
                &mut offset,
            );
        }

        FileLocation {
            file,
            line,
            column,
            offset,
            _marker: PhantomData,
        }
    }
}

impl<'a> Display for Location<'a> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> Result<(), fmt::Error> {
        let file_location = self.file_location();

        if let Some(filename) = file_location.file_name() {
            write!(
                f,
                "{}:{}:{}",
                filename.to_str().unwrap(),
                file_location.line(),
                file_location.column()
            )?;
        } else {
            write!(f, "<unknown location>")?;
        }

        Ok(())
    }
}

pub struct FileLocation<'a> {
    file: CXFile,
    line: c_uint,
    column: c_uint,
    offset: c_uint,
    _marker: PhantomData<&'a ()>,
}

impl<'a> FileLocation<'a> {
    pub fn file_name(&self) -> Option<StringRef<'a>> {
        if self.file.is_null() {
            return None;
        }

        unsafe { Some(StringRef::from_raw(clang_getFileName(self.file))) }
    }

    pub fn line(&self) -> c_uint {
        self.line
    }

    pub fn column(&self) -> c_uint {
        self.column
    }
}

pub struct StringRef<'a> {
    string: CXString,
    _marker: PhantomData<&'a ()>,
}

impl<'a> StringRef<'a> {
    unsafe fn from_raw(string: CXString) -> StringRef<'a> {
        StringRef {
            string,
            _marker: PhantomData,
        }
    }
}

impl<'a> Deref for StringRef<'a> {
    type Target = CStr;

    fn deref(&self) -> &CStr {
        unsafe { CStr::from_ptr(clang_getCString(self.string)) }
    }
}

impl<'a> Drop for StringRef<'a> {
    fn drop(&mut self) {
        unsafe {
            clang_disposeString(self.string);
        }
    }
}

pub enum EvalResult<'a> {
    Int(i64),
    Float(f64),
    Other(PhantomData<&'a ()>),
}

impl<'a> EvalResult<'a> {
    #[allow(non_upper_case_globals)]
    unsafe fn from_raw(result: CXEvalResult) -> EvalResult<'a> {
        // SAFETY: `result` is what libclang answered for the cursor, and is disposed here.
        unsafe {
            let value = if result.is_null() {
                EvalResult::Other(PhantomData)
            } else {
                match clang_EvalResult_getKind(result) {
                    CXEval_Int if clang_EvalResult_isUnsignedInt(result) == 0 => {
                        EvalResult::Int(clang_EvalResult_getAsLongLong(result))
                    }
                    CXEval_Int => match i64::try_from(clang_EvalResult_getAsUnsigned(result)) {
                        Ok(value) => EvalResult::Int(value),
                        Err(_) => EvalResult::Other(PhantomData),
                    },
                    CXEval_Float => EvalResult::Float(clang_EvalResult_getAsDouble(result)),
                    _ => EvalResult::Other(PhantomData),
                }
            };
            clang_EvalResult_dispose(result);
            value
        }
    }
}

pub struct Tokens<'a> {
    unit: CXTranslationUnit,
    ptr: *mut CXToken,
    len: usize,
    _marker: PhantomData<&'a ()>,
}

impl<'a> Tokens<'a> {
    unsafe fn from_raw(unit: CXTranslationUnit, ptr: *mut CXToken, len: usize) -> Tokens<'a> {
        Tokens {
            unit,
            ptr,
            len,
            _marker: PhantomData,
        }
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn get(&self, index: usize) -> Option<Token<'a>> {
        unsafe {
            let slice = slice::from_raw_parts(self.ptr, self.len);
            slice.get(index).map(|t| Token::from_raw(self.unit, *t))
        }
    }
}

impl<'a> Drop for Tokens<'a> {
    fn drop(&mut self) {
        unsafe {
            clang_disposeTokens(self.unit, self.ptr, self.len.try_into().unwrap());
        }
    }
}

pub struct Token<'a> {
    unit: CXTranslationUnit,
    token: CXToken,
    _marker: PhantomData<&'a ()>,
}

impl<'a> Token<'a> {
    unsafe fn from_raw(unit: CXTranslationUnit, token: CXToken) -> Token<'a> {
        Token {
            unit,
            token,
            _marker: PhantomData,
        }
    }

    pub fn spelling(&self) -> StringRef<'a> {
        unsafe { StringRef::from_raw(clang_getTokenSpelling(self.unit, self.token)) }
    }
}

/// The version string of the loaded libclang, as `clang version 22.1.8`.
pub fn clang_version() -> String {
    // SAFETY: libclang is loaded; the string is disposed by `StringRef`.
    unsafe {
        StringRef::from_raw(clang_getClangVersion())
            .to_string_lossy()
            .into_owned()
    }
}
