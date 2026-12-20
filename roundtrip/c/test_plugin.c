/* A small ARA plug-in in C99, written for this repository (the SDK's example plug-in is not ours
   to vendor). It is compiled by the platform's C compiler from the real ARA headers, so what it
   fills and reads is laid out exactly as the headers say, and the Rust tests read and write the
   same memory through the generated bindings:

   - the factory, the plug-in extension instance and every interface table the plug-in provides
     are filled in field by field, each table slot with a function of its own;
   - the plug-in reads the structs a host hands it (configuration, host instance, properties),
     honouring their structSize, and calls the host's interface tables, which Rust fills. */
#include <stdint.h>
#include <string.h>

#include "ARAInterface.h"

typedef struct { const char *table; const char *field; void (*fn)(void); } Slot;

/* Every slot of a table gets a function of its own; the body differs (`__COUNTER__`) so that no
   linker folds two of them into one address. */
static volatile int sink;
#define STUB(table, name) static void table##_##name(void) { sink = __COUNTER__; }
#define ROW(table, tname, name) { tname, #name, (void (*)(void))table##_##name },
#define PUT(table, var, name) { void (*fn)(void) = table##_##name; memcpy(&(var).name, &fn, sizeof fn); }

#define DC_SLOTS(X) \
    X(destroyDocumentController) X(getFactory) X(beginEditing) X(endEditing) X(notifyModelUpdates) \
    X(beginRestoringDocumentFromArchive) X(endRestoringDocumentFromArchive) X(storeDocumentToArchive) \
    X(updateDocumentProperties) X(createMusicalContext) X(updateMusicalContextProperties) \
    X(updateMusicalContextContent) X(destroyMusicalContext) X(createAudioSource) \
    X(updateAudioSourceProperties) X(updateAudioSourceContent) X(enableAudioSourceSamplesAccess) \
    X(deactivateAudioSourceForUndoHistory) X(destroyAudioSource) X(createAudioModification) \
    X(cloneAudioModification) X(updateAudioModificationProperties) \
    X(deactivateAudioModificationForUndoHistory) X(destroyAudioModification) X(createPlaybackRegion) \
    X(updatePlaybackRegionProperties) X(destroyPlaybackRegion) X(isAudioSourceContentAvailable) \
    X(isAudioSourceContentAnalysisIncomplete) X(requestAudioSourceContentAnalysis) \
    X(getAudioSourceContentGrade) X(createAudioSourceContentReader) \
    X(isAudioModificationContentAvailable) X(getAudioModificationContentGrade) \
    X(createAudioModificationContentReader) X(isPlaybackRegionContentAvailable) \
    X(getPlaybackRegionContentGrade) X(createPlaybackRegionContentReader) \
    X(getContentReaderEventCount) X(getContentReaderDataForEvent) X(destroyContentReader) \
    X(createRegionSequence) X(updateRegionSequenceProperties) X(destroyRegionSequence) \
    X(getPlaybackRegionHeadAndTailTime) X(restoreObjectsFromArchive) X(storeObjectsToArchive) \
    X(getProcessingAlgorithmsCount) X(getProcessingAlgorithmProperties) \
    X(getProcessingAlgorithmForAudioSource) X(requestProcessingAlgorithmForAudioSource) \
    X(isLicensedForCapabilities) X(storeAudioSourceToAudioFileChunk) \
    X(isAudioModificationPreservingAudioSourceSignal)
#define PR_SLOTS(X) X(addPlaybackRegion) X(removePlaybackRegion)
#define ER_SLOTS(X) X(addPlaybackRegion) X(removePlaybackRegion) X(addRegionSequence) X(removeRegionSequence)
#define EV_SLOTS(X) X(notifySelection) X(notifyHideRegionSequences)
#define PE_SLOTS(X) X(setPlaybackRegion) X(removePlaybackRegion)

#define STUB_DC(n) STUB(DC, n)
#define STUB_PR(n) STUB(PR, n)
#define STUB_ER(n) STUB(ER, n)
#define STUB_EV(n) STUB(EV, n)
#define STUB_PE(n) STUB(PE, n)
DC_SLOTS(STUB_DC) PR_SLOTS(STUB_PR) ER_SLOTS(STUB_ER) EV_SLOTS(STUB_EV) PE_SLOTS(STUB_PE)

#define ROW_DC(n) ROW(DC, "ARADocumentControllerInterface", n)
#define ROW_PR(n) ROW(PR, "ARAPlaybackRendererInterface", n)
#define ROW_ER(n) ROW(ER, "ARAEditorRendererInterface", n)
#define ROW_EV(n) ROW(EV, "ARAEditorViewInterface", n)
#define ROW_PE(n) ROW(PE, "ARAPlugInExtensionInterface", n)
static Slot slots[] = { DC_SLOTS(ROW_DC) PR_SLOTS(ROW_PR) ER_SLOTS(ROW_ER) EV_SLOTS(ROW_EV) PE_SLOTS(ROW_PE) };

#define PUT_DC(n) PUT(DC, dc, n)
#define PUT_PR(n) PUT(PR, pr, n)
#define PUT_ER(n) PUT(ER, er, n)
#define PUT_EV(n) PUT(EV, ev, n)
#define PUT_PE(n) PUT(PE, pe, n)

static ARADocumentControllerInterface dc;
static ARAPlaybackRendererInterface pr;
static ARAEditorRendererInterface er;
static ARAEditorViewInterface ev;
static ARAPlugInExtensionInterface pe;
static ARAPlugInExtensionInstance extension;
static ARADocumentControllerInstance controller;
static const ARADocumentControllerHostInstance *host;

/* What the plug-in saw. */
static ARASize seen_config_size, seen_host_size;
static ARAAPIGeneration seen_generation;
static ARAAssertFunction seen_assert;
static char seen_document_name[32], seen_context_name[32];
static ARAInt32 seen_order_index;
static int seen_color;
static float seen_rgb[3];

static void initialize(const ARAInterfaceConfiguration *config)
{
    seen_config_size = config->structSize;
    seen_generation = ARA_IMPLEMENTS_FIELD(config, ARAInterfaceConfiguration, desiredApiGeneration)
                          ? config->desiredApiGeneration : 0;
    seen_assert = ARA_IMPLEMENTS_FIELD(config, ARAInterfaceConfiguration, assertFunctionAddress)
                      && config->assertFunctionAddress ? *config->assertFunctionAddress : 0;
}
static void uninitialize(void) { seen_config_size = 0; }

static const ARADocumentControllerInstance *create_controller(const ARADocumentControllerHostInstance *h,
                                                              const ARADocumentProperties *properties)
{
    host = h;
    seen_host_size = h->structSize;
    strncpy(seen_document_name, properties->name, sizeof seen_document_name - 1);
    return &controller;
}

static void record_context(const ARAMusicalContextProperties *p)
{
    strncpy(seen_context_name, p->name, sizeof seen_context_name - 1);
    seen_order_index = p->orderIndex;
    /* The colour is the last field: only a struct sized to cover it has one. */
    seen_color = p->structSize >= ARA_IMPLEMENTED_STRUCT_SIZE(ARAMusicalContextProperties, color) && p->color;
    if (seen_color) { seen_rgb[0] = p->color->r; seen_rgb[1] = p->color->g; seen_rgb[2] = p->color->b; }
}
static ARAMusicalContextRef create_context(ARADocumentControllerRef ref, ARAMusicalContextHostRef host_ref,
                                           const ARAMusicalContextProperties *p)
{
    (void)ref; (void)host_ref;
    record_context(p);
    return (ARAMusicalContextRef)(void *)(uintptr_t)0x4D43;
}
static void update_context(ARADocumentControllerRef ref, ARAMusicalContextRef context,
                           const ARAMusicalContextProperties *p)
{
    (void)ref; (void)context;
    record_context(p);
}

static const ARAPersistentID compatible_archives[] = { "org.example.ara-test.archive.v1", "org.example.ara-test.archive.v0" };
static const ARAContentType analyzeable[] = { kARAContentTypeNotes, kARAContentTypeTempoEntries };
static const ARAFactory factory = {
    sizeof(ARAFactory), kARAAPIGeneration_2_0_Final, kARAAPIGeneration_2_3_Final,
    "org.example.ara-test.factory.v1", initialize, uninitialize,
    "Test Plug-In", "Example Maker", "https://example.invalid/", "1.2.3",
    create_controller, "org.example.ara-test.archive.v2",
    2, compatible_archives, 2, analyzeable,
    kARAPlaybackTransformationTimestretch | kARAPlaybackTransformationContentBasedFadeAtTail, kARATrue
};

static const ARAFactory *get_factory(ARADocumentControllerRef ref) { (void)ref; return &factory; }

static void ensure_init(void)
{
    if (dc.structSize) return;
    DC_SLOTS(PUT_DC) PR_SLOTS(PUT_PR) ER_SLOTS(PUT_ER) EV_SLOTS(PUT_EV) PE_SLOTS(PUT_PE)
    dc.structSize = sizeof dc; pr.structSize = sizeof pr; er.structSize = sizeof er;
    ev.structSize = sizeof ev; pe.structSize = sizeof pe;
    /* Three slots do real work (typed assignments: the C compiler checks them against the header);
       the table of expected slot functions follows. */
    dc.getFactory = get_factory; dc.createMusicalContext = create_context; dc.updateMusicalContextProperties = update_context;
    for (size_t i = 0; i < sizeof slots / sizeof slots[0]; ++i) {
        if (strcmp(slots[i].table, "ARADocumentControllerInterface")) continue;
        if (!strcmp(slots[i].field, "getFactory")) memcpy(&slots[i].fn, &dc.getFactory, sizeof slots[i].fn);
        if (!strcmp(slots[i].field, "createMusicalContext")) memcpy(&slots[i].fn, &dc.createMusicalContext, sizeof slots[i].fn);
        if (!strcmp(slots[i].field, "updateMusicalContextProperties")) memcpy(&slots[i].fn, &dc.updateMusicalContextProperties, sizeof slots[i].fn);
    }
    controller.structSize = sizeof controller;
    controller.documentControllerRef = (ARADocumentControllerRef)(void *)(uintptr_t)0xD0C;
    controller.documentControllerInterface = &dc;
}

/* ---- exported to the Rust tests ---- */
const ARAFactory *ara_test_factory(void) { ensure_init(); return &factory; }

/* The function the table `table` holds in `field`, or NULL: what a host must read out of it. */
const void *ara_test_slot(const char *table, const char *field)
{
    ensure_init();
    for (size_t i = 0; i < sizeof slots / sizeof slots[0]; ++i)
        if (!strcmp(slots[i].table, table) && !strcmp(slots[i].field, field)) {
            const void *address; memcpy(&address, &slots[i].fn, sizeof address); return address;
        }
    return 0;
}

const ARAPlugInExtensionInstance *ara_test_bind(ARADocumentControllerRef ref, ARAPlugInInstanceRoleFlags known,
                                                ARAPlugInInstanceRoleFlags assigned)
{
    ensure_init();
    (void)ref; (void)known;
    extension.structSize = sizeof extension;
    extension.plugInExtensionRef = (ARAPlugInExtensionRef)(void *)(uintptr_t)0xE17;
    extension.plugInExtensionInterface = &pe;
    extension.playbackRendererRef = (assigned & kARAPlaybackRendererRole) ? (ARAPlaybackRendererRef)(void *)(uintptr_t)0xB01 : 0;
    extension.playbackRendererInterface = (assigned & kARAPlaybackRendererRole) ? &pr : 0;
    extension.editorRendererRef = (assigned & kARAEditorRendererRole) ? (ARAEditorRendererRef)(void *)(uintptr_t)0xB02 : 0;
    extension.editorRendererInterface = (assigned & kARAEditorRendererRole) ? &er : 0;
    extension.editorViewRef = (assigned & kARAEditorViewRole) ? (ARAEditorViewRef)(void *)(uintptr_t)0xB03 : 0;
    extension.editorViewInterface = (assigned & kARAEditorViewRole) ? &ev : 0;
    return &extension;
}

ARASize ara_test_seen_config_size(void) { return seen_config_size; }
ARAAPIGeneration ara_test_seen_generation(void) { return seen_generation; }
ARASize ara_test_seen_host_size(void) { return seen_host_size; }
const char *ara_test_seen_document_name(void) { return seen_document_name; }
const char *ara_test_seen_context_name(void) { return seen_context_name; }
ARAInt32 ara_test_seen_order_index(void) { return seen_order_index; }
int ara_test_seen_color(float rgb[3]) { memcpy(rgb, seen_rgb, sizeof seen_rgb); return seen_color; }
void ara_test_raise_assert(ARAAssertCategory category, const void *argument, const char *text)
{
    if (seen_assert) seen_assert(category, argument, text);
}

/* Calls every callback of the host's five interface tables with known arguments, and returns how many
   results were not what the Rust side answers. */
int ara_test_exercise_host(void)
{
    int bad = 0;
    const ARAContentTimeRange range = { 1.5, 2.5 };
    const ARAAudioAccessControllerInterface *audio = host->audioAccessControllerInterface;
    ARAAudioAccessControllerHostRef audio_ref = host->audioAccessControllerHostRef;
    ARAAudioReaderHostRef reader = audio->createAudioReaderForSource(audio_ref, (ARAAudioSourceHostRef)(void *)(uintptr_t)0xA51, kARATrue);
    bad += reader != (ARAAudioReaderHostRef)(void *)(uintptr_t)0xAE1;
    float left[3] = { 0, 0, 0 }, right[3] = { 0, 0, 0 };
    void *const buffers[2] = { left, right };
    bad += audio->readAudioSamples(audio_ref, reader, 1234567890123LL, 3, buffers) != kARATrue;
    bad += left[0] != 0.25f || left[2] != 0.75f || right[1] != -0.5f;
    audio->destroyAudioReader(audio_ref, reader);

    const ARAArchivingControllerInterface *archive = host->archivingControllerInterface;
    ARAArchivingControllerHostRef archive_ref = host->archivingControllerHostRef;
    ARAArchiveReaderHostRef archive_reader = (ARAArchiveReaderHostRef)(void *)(uintptr_t)0xAC1;
    bad += archive->getArchiveSize(archive_ref, archive_reader) != 11;
    ARAByte bytes[11];
    bad += archive->readBytesFromArchive(archive_ref, archive_reader, 0, 11, bytes) != kARATrue || memcmp(bytes, "hello world", 11);
    bad += archive->writeBytesToArchive(archive_ref, (ARAArchiveWriterHostRef)(void *)(uintptr_t)0xAC2, 5, 3, (const ARAByte *)"abc") != kARATrue;
    archive->notifyDocumentArchivingProgress(archive_ref, 0.25f);
    archive->notifyDocumentUnarchivingProgress(archive_ref, 0.75f);
    ARAPersistentID archive_id = archive->getDocumentArchiveID(archive_ref, archive_reader);
    bad += !archive_id || strcmp(archive_id, "org.example.ara-test.archive.v2");

    const ARAContentAccessControllerInterface *content = host->contentAccessControllerInterface;
    ARAContentAccessControllerHostRef content_ref = host->contentAccessControllerHostRef;
    ARAMusicalContextHostRef context = (ARAMusicalContextHostRef)(void *)(uintptr_t)0xC71;
    ARAAudioSourceHostRef source = (ARAAudioSourceHostRef)(void *)(uintptr_t)0xA51;
    bad += content->isMusicalContextContentAvailable(content_ref, context, kARAContentTypeTempoEntries) != kARATrue;
    bad += content->getMusicalContextContentGrade(content_ref, context, kARAContentTypeTempoEntries) != kARAContentGradeAdjusted;
    ARAContentReaderHostRef context_reader = content->createMusicalContextContentReader(content_ref, context, kARAContentTypeTempoEntries, &range);
    bad += context_reader != (ARAContentReaderHostRef)(void *)(uintptr_t)0xC01;
    bad += content->isAudioSourceContentAvailable(content_ref, source, kARAContentTypeNotes) != kARAFalse;
    bad += content->getAudioSourceContentGrade(content_ref, source, kARAContentTypeNotes) != kARAContentGradeApproved;
    ARAContentReaderHostRef source_reader = content->createAudioSourceContentReader(content_ref, source, kARAContentTypeNotes, &range);
    bad += source_reader != (ARAContentReaderHostRef)(void *)(uintptr_t)0xC02;
    bad += content->getContentReaderEventCount(content_ref, context_reader) != 3;
    const ARAContentTempoEntry *entry = (const ARAContentTempoEntry *)content->getContentReaderDataForEvent(content_ref, context_reader, 2);
    bad += !entry || entry->timePosition != 3.5 || entry->quarterPosition != 7.0;
    content->destroyContentReader(content_ref, context_reader);

    const ARAModelUpdateControllerInterface *update = host->modelUpdateControllerInterface;
    ARAModelUpdateControllerHostRef update_ref = host->modelUpdateControllerHostRef;
    update->notifyAudioSourceAnalysisProgress(update_ref, source, kARAAnalysisProgressUpdated, 0.5f);
    update->notifyAudioSourceContentChanged(update_ref, source, &range, kARAContentUpdateSignalScopeRemainsUnchanged);
    update->notifyAudioModificationContentChanged(update_ref, (ARAAudioModificationHostRef)(void *)(uintptr_t)0xAD1, 0, kARAContentUpdateEverythingChanged);
    update->notifyPlaybackRegionContentChanged(update_ref, (ARAPlaybackRegionHostRef)(void *)(uintptr_t)0xB91, &range, kARAContentUpdateNoteScopeRemainsUnchanged | kARAContentUpdateTimingScopeRemainsUnchanged);
    update->notifyDocumentDataChanged(update_ref);

    const ARAPlaybackControllerInterface *playback = host->playbackControllerInterface;
    ARAPlaybackControllerHostRef playback_ref = host->playbackControllerHostRef;
    playback->requestStartPlayback(playback_ref);
    playback->requestStopPlayback(playback_ref);
    playback->requestSetPlaybackPosition(playback_ref, 12.5);
    playback->requestSetCycleRange(playback_ref, 1.0, 2.0);
    playback->requestEnableCycle(playback_ref, kARATrue);
    return bad;
}
