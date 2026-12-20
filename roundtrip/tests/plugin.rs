//! A C99 plug-in (`c/test_plugin.c`, compiled by the platform's C compiler from the real headers)
//! driven through the generated bindings: the factory it fills, the tables it provides, the
//! structs a host hands it and the host tables it calls. Everything crosses as the headers lay it
//! out, so a wrong packing, offset or calling convention shows as a wrong value here.

use std::ffi::{CStr, c_char, c_void};
use std::sync::{Mutex, MutexGuard};

use roundtrip::*;
use tutti_ara_sys::*;

/// The C plug-in keeps its state in statics: one test at a time (nextest runs each in a process).
fn exclusive() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn text(pointer: *const c_char) -> String {
    assert!(!pointer.is_null());
    // SAFETY: the plug-in answers NUL-terminated strings that live as long as it does.
    unsafe { CStr::from_ptr(pointer) }
        .to_str()
        .unwrap()
        .to_string()
}

fn factory() -> ARAFactory {
    // SAFETY: the factory is a static of the plug-in; copying it by value reads every field.
    unsafe { *ara_test_factory() }
}

fn ref_value<T>(pointer: *mut T) -> usize {
    pointer as usize
}

// ---- the factory ----

#[test]
fn the_factory_reads_back_field_by_field() {
    let _guard = exclusive();
    let f = factory();
    assert_eq!(read_field!(f, structSize), size_of::<ARAFactory>());
    assert!(has_min_size::<ARAFactory>(read_field!(f, structSize)));
    assert!(implements::<ARAFactory>(
        read_field!(f, structSize),
        "supportsStoringAudioFileChunks"
    ));
    assert_eq!(
        read_field!(f, lowestSupportedApiGeneration),
        kARAAPIGeneration_2_0_Final
    );
    assert_eq!(
        read_field!(f, highestSupportedApiGeneration),
        kARAAPIGeneration_2_3_Final
    );
    assert_eq!(
        text(read_field!(f, factoryID)),
        "org.example.ara-test.factory.v1"
    );
    assert!(read_field!(f, initializeARAWithConfiguration).is_some());
    assert!(read_field!(f, uninitializeARA).is_some());
    assert_eq!(text(read_field!(f, plugInName)), "Test Plug-In");
    assert_eq!(text(read_field!(f, manufacturerName)), "Example Maker");
    assert_eq!(
        text(read_field!(f, informationURL)),
        "https://example.invalid/"
    );
    assert_eq!(text(read_field!(f, version)), "1.2.3");
    assert!(read_field!(f, createDocumentControllerWithDocument).is_some());
    assert_eq!(
        text(read_field!(f, documentArchiveID)),
        "org.example.ara-test.archive.v2"
    );
    assert_eq!(read_field!(f, compatibleDocumentArchiveIDsCount), 2);
    // SAFETY: the plug-in's arrays hold the counted elements.
    let compatible =
        unsafe { std::slice::from_raw_parts(read_field!(f, compatibleDocumentArchiveIDs), 2) };
    assert_eq!(text(compatible[0]), "org.example.ara-test.archive.v1");
    assert_eq!(text(compatible[1]), "org.example.ara-test.archive.v0");
    assert_eq!(read_field!(f, analyzeableContentTypesCount), 2);
    // SAFETY: as above.
    let analyzeable =
        unsafe { std::slice::from_raw_parts(read_field!(f, analyzeableContentTypes), 2) };
    assert_eq!(
        analyzeable,
        [kARAContentTypeNotes, kARAContentTypeTempoEntries]
    );
    assert_eq!(
        read_field!(f, supportedPlaybackTransformationFlags),
        kARAPlaybackTransformationTimestretch | kARAPlaybackTransformationContentBasedFadeAtTail
    );
    assert_eq!(read_field!(f, supportsStoringAudioFileChunks), kARATrue);
}

static ASSERTS: Mutex<Vec<(i32, String)>> = Mutex::new(Vec::new());

unsafe extern "C" fn on_assert(
    category: ARAAssertCategory,
    _argument: *const c_void,
    diagnosis: *const c_char,
) {
    ASSERTS.lock().unwrap().push((category, text(diagnosis)));
}

#[test]
fn a_configuration_the_host_builds_is_read_up_to_its_struct_size() {
    let _guard = exclusive();
    let f = factory();
    let initialize = read_field!(f, initializeARAWithConfiguration).unwrap();
    let mut assert_function: ARAAssertFunction = Some(on_assert);

    let mut config = ARAInterfaceConfiguration::default();
    write_field!(
        config,
        structSize,
        implemented_size::<ARAInterfaceConfiguration>("assertFunctionAddress")
    );
    write_field!(config, desiredApiGeneration, kARAAPIGeneration_2_3_Final);
    write_field!(config, assertFunctionAddress, &raw mut assert_function);
    // SAFETY: the configuration is valid for the call, and its assert function address too.
    unsafe { initialize(&config) };
    // SAFETY: plain getters of the plug-in.
    unsafe {
        assert_eq!(
            ara_test_seen_config_size(),
            kARAInterfaceConfigurationMinSize
        );
        assert_eq!(ara_test_seen_generation(), kARAAPIGeneration_2_3_Final);
        ara_test_raise_assert(
            kARAAssertInvalidState,
            std::ptr::null(),
            c"stale ref".as_ptr(),
        );
    }
    assert_eq!(
        ASSERTS.lock().unwrap().as_slice(),
        [(kARAAssertInvalidState, "stale ref".to_string())]
    );

    // A struct sized only to the generation is read to there: the plug-in finds no assert function.
    ASSERTS.lock().unwrap().clear();
    write_field!(
        config,
        structSize,
        implemented_size::<ARAInterfaceConfiguration>("desiredApiGeneration")
    );
    write_field!(config, desiredApiGeneration, kARAAPIGeneration_2_0_Final);
    // SAFETY: as above.
    unsafe {
        initialize(&config);
        assert_eq!(ara_test_seen_generation(), kARAAPIGeneration_2_0_Final);
        ara_test_raise_assert(kARAAssertInvalidThread, std::ptr::null(), c"x".as_ptr());
    }
    assert!(
        ASSERTS.lock().unwrap().is_empty(),
        "the assert function is past structSize"
    );
    // SAFETY: the factory's own function.
    unsafe { read_field!(f, uninitializeARA).unwrap()() };
}

// ---- the tables the plug-in provides ----

/// The function a table holds in a field, read as a raw pointer at the field's offset.
fn slot<T: Struct>(table: *const T, field: &FieldInfo) -> *const c_void {
    // SAFETY: the field is a pointer-sized member of the table, which the plug-in keeps alive;
    // the read is unaligned because the struct may be packed.
    unsafe {
        (table as *const u8)
            .add(field.offset)
            .cast::<*const c_void>()
            .read_unaligned()
    }
}

/// Every callback slot of a table is the function the C plug-in put in that very field.
fn assert_slots<T: Struct>(table: *const T) {
    assert!(!table.is_null());
    let (first, rest) = T::FIELDS.split_first().unwrap();
    assert_eq!(first.name, "structSize");
    // SAFETY: as above.
    let size = unsafe {
        (table as *const u8)
            .add(first.offset)
            .cast::<usize>()
            .read_unaligned()
    };
    assert_eq!(size, size_of::<T>(), "structSize of {}", T::NAME);
    for field in rest {
        let expected = {
            let table_name = std::ffi::CString::new(T::NAME).unwrap();
            let field_name = std::ffi::CString::new(field.name).unwrap();
            // SAFETY: both are NUL-terminated.
            unsafe { ara_test_slot(table_name.as_ptr(), field_name.as_ptr()) }
        };
        assert!(
            !expected.is_null(),
            "{}::{} has no expected function",
            T::NAME,
            field.name
        );
        assert_eq!(slot(table, field), expected, "{}::{}", T::NAME, field.name);
    }
}

#[test]
fn every_slot_of_the_document_controller_interface_is_the_function_in_that_field() {
    let _guard = exclusive();
    let (_host, instance) = create_controller();
    assert_eq!(
        read_field!(instance, structSize),
        size_of::<ARADocumentControllerInstance>()
    );
    assert_eq!(
        ref_value(read_field!(instance, documentControllerRef)),
        0xD0C
    );
    let table = read_field!(instance, documentControllerInterface);
    assert_slots(table);
    // 54 callbacks and the size.
    assert_eq!(ARADocumentControllerInterface::FIELDS.len(), 55);
}

#[test]
fn the_extension_instance_carries_the_refs_and_tables_of_the_assigned_roles_only() {
    let _guard = exclusive();
    let controller = 0xD0C as ARADocumentControllerRef;
    let all = kARAPlaybackRendererRole | kARAEditorRendererRole | kARAEditorViewRole;
    // SAFETY: the plug-in answers a static instance.
    let instance = unsafe { *ara_test_bind(controller, all, all) };
    assert_eq!(
        read_field!(instance, structSize),
        size_of::<ARAPlugInExtensionInstance>()
    );
    assert_eq!(ref_value(read_field!(instance, plugInExtensionRef)), 0xE17);
    assert_eq!(ref_value(read_field!(instance, playbackRendererRef)), 0xB01);
    assert_eq!(ref_value(read_field!(instance, editorRendererRef)), 0xB02);
    assert_eq!(ref_value(read_field!(instance, editorViewRef)), 0xB03);
    assert_slots(read_field!(instance, plugInExtensionInterface));
    assert_slots(read_field!(instance, playbackRendererInterface));
    assert_slots(read_field!(instance, editorRendererInterface));
    assert_slots(read_field!(instance, editorViewInterface));

    // SAFETY: as above.
    let playback_only = unsafe { *ara_test_bind(controller, all, kARAPlaybackRendererRole) };
    assert_eq!(
        ref_value(read_field!(playback_only, playbackRendererRef)),
        0xB01
    );
    assert!(!read_field!(playback_only, playbackRendererInterface).is_null());
    assert!(read_field!(playback_only, editorRendererInterface).is_null());
    assert!(read_field!(playback_only, editorViewInterface).is_null());
    assert_eq!(ref_value(read_field!(playback_only, editorViewRef)), 0);
}

// ---- structs the host hands the plug-in ----

fn create_controller() -> (Box<HostTables>, ARADocumentControllerInstance) {
    let mut tables = Box::new(HostTables::new());
    tables.pin();
    let mut properties = ARADocumentProperties::default();
    write_field!(
        properties,
        structSize,
        implemented_size::<ARADocumentProperties>("name")
    );
    write_field!(properties, name, c"My Song".as_ptr());
    let create = read_field!(factory(), createDocumentControllerWithDocument).unwrap();
    // SAFETY: the host instance and the properties are valid for the call; the host tables live in
    // `tables`, which the caller keeps for as long as it uses the controller.
    let instance = unsafe { *create(&tables.instance, &properties) };
    // SAFETY: plain getters of the plug-in.
    unsafe {
        assert_eq!(
            ara_test_seen_host_size(),
            read_field!(tables.instance, structSize)
        );
        assert_eq!(text(ara_test_seen_document_name()), "My Song");
    }
    (tables, instance)
}

#[test]
fn a_musical_context_is_read_by_the_plug_in_as_far_as_its_struct_size_goes() {
    let _guard = exclusive();
    let (_tables, instance) = create_controller();
    // SAFETY: the interface is the plug-in's static table.
    let interface = unsafe { *read_field!(instance, documentControllerInterface) };
    let create = read_field!(interface, createMusicalContext).unwrap();
    let update = read_field!(interface, updateMusicalContextProperties).unwrap();
    let get_factory = read_field!(interface, getFactory).unwrap();
    // SAFETY: the plug-in's own functions, on its own controller ref.
    let (answered, owned) = unsafe {
        (
            get_factory(read_field!(instance, documentControllerRef)),
            ara_test_factory(),
        )
    };
    assert_eq!(answered, owned);

    let color = ARAColor {
        r: 0.25,
        g: 0.5,
        b: 0.75,
    };
    let mut properties = ARAMusicalContextProperties::default();
    write_field!(
        properties,
        structSize,
        size_of::<ARAMusicalContextProperties>()
    );
    write_field!(properties, name, c"Main".as_ptr());
    write_field!(properties, orderIndex, 7);
    write_field!(properties, color, &color);
    let controller = read_field!(instance, documentControllerRef);
    let host_ref = 0x77 as ARAMusicalContextHostRef;
    // SAFETY: the properties and what they point at outlive the call.
    let reference = unsafe { create(controller, host_ref, &properties) };
    assert_eq!(ref_value(reference), 0x4D43);
    let mut rgb = [0f32; 3];
    // SAFETY: plain getters of the plug-in; `rgb` holds three floats.
    unsafe {
        assert_eq!(text(ara_test_seen_context_name()), "Main");
        assert_eq!(ara_test_seen_order_index(), 7);
        assert_eq!(ara_test_seen_color(rgb.as_mut_ptr()), 1);
    }
    assert_eq!(rgb, [0.25, 0.5, 0.75]);

    // A struct sized to `orderIndex` has no colour, though the pointer is there in the memory.
    write_field!(
        properties,
        structSize,
        implemented_size::<ARAMusicalContextProperties>("orderIndex")
    );
    write_field!(properties, orderIndex, 8);
    // SAFETY: as above.
    unsafe {
        update(controller, reference, &properties);
        assert_eq!(ara_test_seen_order_index(), 8);
        assert_eq!(ara_test_seen_color(rgb.as_mut_ptr()), 0);
    }

    // A struct size that ends inside the colour pointer: the header's own `ARA_IMPLEMENTS_FIELD`
    // would say the colour is there (`structSize > offsetof`), the strict test does not.
    let inside = offset_of(ARAMusicalContextProperties::FIELDS, "color") + 4;
    write_field!(properties, structSize, inside);
    assert!(inside > offset_of(ARAMusicalContextProperties::FIELDS, "color"));
    assert!(!implements::<ARAMusicalContextProperties>(inside, "color"));
    // SAFETY: as above.
    unsafe {
        update(controller, reference, &properties);
        assert_eq!(
            ara_test_seen_color(rgb.as_mut_ptr()),
            0,
            "the plug-in reads no half colour pointer"
        );
    }
}

fn offset_of(fields: &[FieldInfo], name: &str) -> usize {
    fields.iter().find(|f| f.name == name).unwrap().offset
}

// ---- the host tables the plug-in calls ----

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(entry: String) {
    LOG.lock().unwrap().push(entry);
}

unsafe extern "C" fn create_audio_reader(
    c: ARAAudioAccessControllerHostRef,
    source: ARAAudioSourceHostRef,
    use_64: ARABool,
) -> ARAAudioReaderHostRef {
    log(format!(
        "createAudioReaderForSource {:x} {:x} {use_64}",
        ref_value(c),
        ref_value(source)
    ));
    0xAE1 as ARAAudioReaderHostRef
}
unsafe extern "C" fn read_audio_samples(
    c: ARAAudioAccessControllerHostRef,
    reader: ARAAudioReaderHostRef,
    position: ARASamplePosition,
    count: ARASampleCount,
    buffers: *const *mut c_void,
) -> ARABool {
    log(format!(
        "readAudioSamples {:x} {:x} {position} {count}",
        ref_value(c),
        ref_value(reader)
    ));
    // SAFETY: the plug-in passes two buffers of `count` floats.
    unsafe {
        let left = (*buffers).cast::<f32>();
        let right = (*buffers.add(1)).cast::<f32>();
        *left = 0.25;
        *left.add(2) = 0.75;
        *right.add(1) = -0.5;
    }
    kARATrue
}
unsafe extern "C" fn destroy_audio_reader(
    c: ARAAudioAccessControllerHostRef,
    reader: ARAAudioReaderHostRef,
) {
    log(format!(
        "destroyAudioReader {:x} {:x}",
        ref_value(c),
        ref_value(reader)
    ));
}
unsafe extern "C" fn archive_size(
    c: ARAArchivingControllerHostRef,
    r: ARAArchiveReaderHostRef,
) -> ARASize {
    log(format!(
        "getArchiveSize {:x} {:x}",
        ref_value(c),
        ref_value(r)
    ));
    11
}
unsafe extern "C" fn read_bytes(
    c: ARAArchivingControllerHostRef,
    r: ARAArchiveReaderHostRef,
    position: ARASize,
    length: ARASize,
    buffer: *mut ARAByte,
) -> ARABool {
    log(format!(
        "readBytesFromArchive {:x} {:x} {position} {length}",
        ref_value(c),
        ref_value(r)
    ));
    // SAFETY: the plug-in's buffer holds `length` bytes.
    unsafe { std::ptr::copy_nonoverlapping(b"hello world".as_ptr(), buffer, length) };
    kARATrue
}
unsafe extern "C" fn write_bytes(
    c: ARAArchivingControllerHostRef,
    w: ARAArchiveWriterHostRef,
    position: ARASize,
    length: ARASize,
    buffer: *const ARAByte,
) -> ARABool {
    // SAFETY: the plug-in's buffer holds `length` bytes.
    let bytes = unsafe { std::slice::from_raw_parts(buffer, length) };
    log(format!(
        "writeBytesToArchive {:x} {:x} {position} {}",
        ref_value(c),
        ref_value(w),
        String::from_utf8_lossy(bytes)
    ));
    kARATrue
}
unsafe extern "C" fn archiving_progress(c: ARAArchivingControllerHostRef, value: f32) {
    log(format!(
        "notifyDocumentArchivingProgress {:x} {value}",
        ref_value(c)
    ));
}
unsafe extern "C" fn unarchiving_progress(c: ARAArchivingControllerHostRef, value: f32) {
    log(format!(
        "notifyDocumentUnarchivingProgress {:x} {value}",
        ref_value(c)
    ));
}
unsafe extern "C" fn archive_id(
    c: ARAArchivingControllerHostRef,
    r: ARAArchiveReaderHostRef,
) -> ARAPersistentID {
    log(format!(
        "getDocumentArchiveID {:x} {:x}",
        ref_value(c),
        ref_value(r)
    ));
    c"org.example.ara-test.archive.v2".as_ptr()
}
unsafe extern "C" fn context_available(
    c: ARAContentAccessControllerHostRef,
    m: ARAMusicalContextHostRef,
    t: ARAContentType,
) -> ARABool {
    log(format!(
        "isMusicalContextContentAvailable {:x} {:x} {t}",
        ref_value(c),
        ref_value(m)
    ));
    kARATrue
}
unsafe extern "C" fn context_grade(
    c: ARAContentAccessControllerHostRef,
    m: ARAMusicalContextHostRef,
    t: ARAContentType,
) -> ARAContentGrade {
    log(format!(
        "getMusicalContextContentGrade {:x} {:x} {t}",
        ref_value(c),
        ref_value(m)
    ));
    kARAContentGradeAdjusted
}
unsafe extern "C" fn context_reader(
    c: ARAContentAccessControllerHostRef,
    m: ARAMusicalContextHostRef,
    t: ARAContentType,
    range: *const ARAContentTimeRange,
) -> ARAContentReaderHostRef {
    // SAFETY: the plug-in passes a range it owns.
    let range = unsafe { *range };
    let (start, duration) = (read_field!(range, start), read_field!(range, duration));
    log(format!(
        "createMusicalContextContentReader {:x} {:x} {t} {} {}",
        ref_value(c),
        ref_value(m),
        start,
        duration
    ));
    0xC01 as ARAContentReaderHostRef
}
unsafe extern "C" fn source_available(
    c: ARAContentAccessControllerHostRef,
    s: ARAAudioSourceHostRef,
    t: ARAContentType,
) -> ARABool {
    log(format!(
        "isAudioSourceContentAvailable {:x} {:x} {t}",
        ref_value(c),
        ref_value(s)
    ));
    kARAFalse
}
unsafe extern "C" fn source_grade(
    c: ARAContentAccessControllerHostRef,
    s: ARAAudioSourceHostRef,
    t: ARAContentType,
) -> ARAContentGrade {
    log(format!(
        "getAudioSourceContentGrade {:x} {:x} {t}",
        ref_value(c),
        ref_value(s)
    ));
    kARAContentGradeApproved
}
unsafe extern "C" fn source_reader(
    c: ARAContentAccessControllerHostRef,
    s: ARAAudioSourceHostRef,
    t: ARAContentType,
    range: *const ARAContentTimeRange,
) -> ARAContentReaderHostRef {
    // SAFETY: as above.
    let range = unsafe { *range };
    let (start, duration) = (read_field!(range, start), read_field!(range, duration));
    log(format!(
        "createAudioSourceContentReader {:x} {:x} {t} {} {}",
        ref_value(c),
        ref_value(s),
        start,
        duration
    ));
    0xC02 as ARAContentReaderHostRef
}
unsafe extern "C" fn event_count(
    c: ARAContentAccessControllerHostRef,
    r: ARAContentReaderHostRef,
) -> ARAInt32 {
    log(format!(
        "getContentReaderEventCount {:x} {:x}",
        ref_value(c),
        ref_value(r)
    ));
    3
}
unsafe extern "C" fn event_data(
    c: ARAContentAccessControllerHostRef,
    r: ARAContentReaderHostRef,
    index: ARAInt32,
) -> *const c_void {
    log(format!(
        "getContentReaderDataForEvent {:x} {:x} {index}",
        ref_value(c),
        ref_value(r)
    ));
    static ENTRY: ARAContentTempoEntry = ARAContentTempoEntry {
        timePosition: 3.5,
        quarterPosition: 7.0,
    };
    (&raw const ENTRY).cast()
}
unsafe extern "C" fn destroy_reader(
    c: ARAContentAccessControllerHostRef,
    r: ARAContentReaderHostRef,
) {
    log(format!(
        "destroyContentReader {:x} {:x}",
        ref_value(c),
        ref_value(r)
    ));
}
unsafe extern "C" fn analysis_progress(
    c: ARAModelUpdateControllerHostRef,
    s: ARAAudioSourceHostRef,
    state: ARAAnalysisProgressState,
    value: f32,
) {
    log(format!(
        "notifyAudioSourceAnalysisProgress {:x} {:x} {state} {value}",
        ref_value(c),
        ref_value(s)
    ));
}
fn range_text(range: *const ARAContentTimeRange) -> String {
    if range.is_null() {
        return "null".to_string();
    }
    // SAFETY: the plug-in passes a range it owns, or null.
    let range = unsafe { *range };
    let (start, duration) = (read_field!(range, start), read_field!(range, duration));
    format!("{} {}", start, duration)
}
unsafe extern "C" fn source_changed(
    c: ARAModelUpdateControllerHostRef,
    s: ARAAudioSourceHostRef,
    range: *const ARAContentTimeRange,
    flags: ARAContentUpdateFlags,
) {
    log(format!(
        "notifyAudioSourceContentChanged {:x} {:x} {} {flags}",
        ref_value(c),
        ref_value(s),
        range_text(range)
    ));
}
unsafe extern "C" fn modification_changed(
    c: ARAModelUpdateControllerHostRef,
    m: ARAAudioModificationHostRef,
    range: *const ARAContentTimeRange,
    flags: ARAContentUpdateFlags,
) {
    log(format!(
        "notifyAudioModificationContentChanged {:x} {:x} {} {flags}",
        ref_value(c),
        ref_value(m),
        range_text(range)
    ));
}
unsafe extern "C" fn region_changed(
    c: ARAModelUpdateControllerHostRef,
    p: ARAPlaybackRegionHostRef,
    range: *const ARAContentTimeRange,
    flags: ARAContentUpdateFlags,
) {
    log(format!(
        "notifyPlaybackRegionContentChanged {:x} {:x} {} {flags}",
        ref_value(c),
        ref_value(p),
        range_text(range)
    ));
}
unsafe extern "C" fn data_changed(c: ARAModelUpdateControllerHostRef) {
    log(format!("notifyDocumentDataChanged {:x}", ref_value(c)));
}
unsafe extern "C" fn start_playback(c: ARAPlaybackControllerHostRef) {
    log(format!("requestStartPlayback {:x}", ref_value(c)));
}
unsafe extern "C" fn stop_playback(c: ARAPlaybackControllerHostRef) {
    log(format!("requestStopPlayback {:x}", ref_value(c)));
}
unsafe extern "C" fn set_position(c: ARAPlaybackControllerHostRef, position: ARATimePosition) {
    log(format!(
        "requestSetPlaybackPosition {:x} {position}",
        ref_value(c)
    ));
}
unsafe extern "C" fn set_cycle(
    c: ARAPlaybackControllerHostRef,
    start: ARATimePosition,
    duration: ARATimeDuration,
) {
    log(format!(
        "requestSetCycleRange {:x} {start} {duration}",
        ref_value(c)
    ));
}
unsafe extern "C" fn enable_cycle(c: ARAPlaybackControllerHostRef, enable: ARABool) {
    log(format!("requestEnableCycle {:x} {enable}", ref_value(c)));
}

/// The host side: the five interface tables, and the host instance that points at them, every
/// field filled.
struct HostTables {
    audio: ARAAudioAccessControllerInterface,
    archiving: ARAArchivingControllerInterface,
    content: ARAContentAccessControllerInterface,
    update: ARAModelUpdateControllerInterface,
    playback: ARAPlaybackControllerInterface,
    instance: ARADocumentControllerHostInstance,
}

impl HostTables {
    fn new() -> HostTables {
        let audio = ARAAudioAccessControllerInterface {
            structSize: implemented_size::<ARAAudioAccessControllerInterface>("destroyAudioReader"),
            createAudioReaderForSource: Some(create_audio_reader),
            readAudioSamples: Some(read_audio_samples),
            destroyAudioReader: Some(destroy_audio_reader),
        };
        let archiving = ARAArchivingControllerInterface {
            structSize: implemented_size::<ARAArchivingControllerInterface>("getDocumentArchiveID"),
            getArchiveSize: Some(archive_size),
            readBytesFromArchive: Some(read_bytes),
            writeBytesToArchive: Some(write_bytes),
            notifyDocumentArchivingProgress: Some(archiving_progress),
            notifyDocumentUnarchivingProgress: Some(unarchiving_progress),
            getDocumentArchiveID: Some(archive_id),
        };
        let content = ARAContentAccessControllerInterface {
            structSize: implemented_size::<ARAContentAccessControllerInterface>(
                "destroyContentReader",
            ),
            isMusicalContextContentAvailable: Some(context_available),
            getMusicalContextContentGrade: Some(context_grade),
            createMusicalContextContentReader: Some(context_reader),
            isAudioSourceContentAvailable: Some(source_available),
            getAudioSourceContentGrade: Some(source_grade),
            createAudioSourceContentReader: Some(source_reader),
            getContentReaderEventCount: Some(event_count),
            getContentReaderDataForEvent: Some(event_data),
            destroyContentReader: Some(destroy_reader),
        };
        let update = ARAModelUpdateControllerInterface {
            structSize: implemented_size::<ARAModelUpdateControllerInterface>(
                "notifyDocumentDataChanged",
            ),
            notifyAudioSourceAnalysisProgress: Some(analysis_progress),
            notifyAudioSourceContentChanged: Some(source_changed),
            notifyAudioModificationContentChanged: Some(modification_changed),
            notifyPlaybackRegionContentChanged: Some(region_changed),
            notifyDocumentDataChanged: Some(data_changed),
        };
        let playback = ARAPlaybackControllerInterface {
            structSize: implemented_size::<ARAPlaybackControllerInterface>("requestEnableCycle"),
            requestStartPlayback: Some(start_playback),
            requestStopPlayback: Some(stop_playback),
            requestSetPlaybackPosition: Some(set_position),
            requestSetCycleRange: Some(set_cycle),
            requestEnableCycle: Some(enable_cycle),
        };
        let mut tables = HostTables {
            audio,
            archiving,
            content,
            update,
            playback,
            instance: ARADocumentControllerHostInstance::default(),
        };
        // The pointers to the tables are set by `pin`, once the tables sit where they stay.
        tables.instance = ARADocumentControllerHostInstance {
            structSize: implemented_size::<ARADocumentControllerHostInstance>(
                "playbackControllerInterface",
            ),
            audioAccessControllerHostRef: 0xAA as ARAAudioAccessControllerHostRef,
            audioAccessControllerInterface: std::ptr::null(),
            archivingControllerHostRef: 0xAB as ARAArchivingControllerHostRef,
            archivingControllerInterface: std::ptr::null(),
            contentAccessControllerHostRef: 0xAC as ARAContentAccessControllerHostRef,
            contentAccessControllerInterface: std::ptr::null(),
            modelUpdateControllerHostRef: 0xAD as ARAModelUpdateControllerHostRef,
            modelUpdateControllerInterface: std::ptr::null(),
            playbackControllerHostRef: 0xAE as ARAPlaybackControllerHostRef,
            playbackControllerInterface: std::ptr::null(),
        };
        tables
    }

    /// Points the host instance at the tables where they now live.
    fn pin(self: &mut Box<HostTables>) {
        self.instance.audioAccessControllerInterface = &raw const self.audio;
        self.instance.archivingControllerInterface = &raw const self.archiving;
        self.instance.contentAccessControllerInterface = &raw const self.content;
        self.instance.modelUpdateControllerInterface = &raw const self.update;
        self.instance.playbackControllerInterface = &raw const self.playback;
    }
}

#[test]
fn the_plug_in_calls_every_callback_of_the_five_host_tables() {
    let _guard = exclusive();
    LOG.lock().unwrap().clear();
    let (_tables, _instance) = create_controller();
    // SAFETY: the plug-in calls the tables of the host instance given to `createDocumentController`,
    // which `_tables` keeps alive.
    let wrong = unsafe { ara_test_exercise_host() };
    assert_eq!(
        wrong, 0,
        "results the Rust host answered that the C plug-in did not expect"
    );
    let log = LOG.lock().unwrap().clone();
    let expected = [
        "createAudioReaderForSource aa a51 1",
        "readAudioSamples aa ae1 1234567890123 3",
        "destroyAudioReader aa ae1",
        "getArchiveSize ab ac1",
        "readBytesFromArchive ab ac1 0 11",
        "writeBytesToArchive ab ac2 5 abc",
        "notifyDocumentArchivingProgress ab 0.25",
        "notifyDocumentUnarchivingProgress ab 0.75",
        "getDocumentArchiveID ab ac1",
        "isMusicalContextContentAvailable ac c71 20",
        "getMusicalContextContentGrade ac c71 20",
        "createMusicalContextContentReader ac c71 20 1.5 2.5",
        "isAudioSourceContentAvailable ac a51 10",
        "getAudioSourceContentGrade ac a51 10",
        "createAudioSourceContentReader ac a51 10 1.5 2.5",
        "getContentReaderEventCount ac c01",
        "getContentReaderDataForEvent ac c01 2",
        "destroyContentReader ac c01",
        "notifyAudioSourceAnalysisProgress ad a51 1 0.5",
        "notifyAudioSourceContentChanged ad a51 1.5 2.5 1",
        "notifyAudioModificationContentChanged ad ad1 null 0",
        "notifyPlaybackRegionContentChanged ad b91 1.5 2.5 6",
        "notifyDocumentDataChanged ad",
        "requestStartPlayback ae",
        "requestStopPlayback ae",
        "requestSetPlaybackPosition ae 12.5",
        "requestSetCycleRange ae 1 2",
        "requestEnableCycle ae 1",
    ];
    assert_eq!(log, expected);
}
