#ifndef SHINKI_EMU_ABI_H
#define SHINKI_EMU_ABI_H

/* Generated from shinki-emu-abi Rust types by cbindgen 0.29.2. Do not edit. */

#include <stdarg.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <stdint.h>
#include <stddef.h>

#define ShinkiEmuABI_VERSION 4

#define ShinkiEmuANDROID_CONTEXT_VERSION 1

#define ShinkiEmuAUDIO_OUTPUT_VERSION 1

#define ShinkiEmuAUDIO_OUTPUT_CONTROL_VERSION 2

#define ShinkiEmuCALLBACK_CALL 1

#define ShinkiEmuCALLBACK_RETURN 2

#define ShinkiEmuCALLBACK_CANCEL 3

#define ShinkiEmuCALLBACK_PURE 1

#define ShinkiEmuCALLBACK_MAX_BYTES (64 * 1024)

#define ShinkiEmuCALLBACK_MAX_METHODS 128

#define ShinkiEmuMAX_CONFIG_FIELDS 128

#define ShinkiEmuMAX_CONFIG_TEXT 4096

#define ShinkiEmuVALUE_BOOL 1

#define ShinkiEmuVALUE_INTEGER 2

#define ShinkiEmuVALUE_NUMBER 3

#define ShinkiEmuVALUE_STRING 4

#define ShinkiEmuVALUE_ENUM 5

#define ShinkiEmuMAX_CONFIG_DESCRIPTION 512

#define ShinkiEmuMAX_CHOICE_LABEL 64

#define ShinkiEmuMAX_CONFIG_UNIT 16

#define ShinkiEmuCONFIG_FLAG_FILE_PATH 1

#define ShinkiEmuCONFIG_FLAG_DIRECTORY_PATH 2

#define ShinkiEmuCONFIG_FLAG_ADVANCED 4

#define ShinkiEmuCONFIG_FLAG_GAME_RELATIVE 8

#define ShinkiEmuCONFIG_PATHS_VERSION 1

#define ShinkiEmuMAX_CONFIG_PATH_BYTES (128 * 1024)

#define ShinkiEmuMAX_CONFIG_FILE_EXTENSIONS 16

#define ShinkiEmuMAX_CONFIG_FILE_EXTENSION_BYTES 16

#define ShinkiEmuMAX_CONFIG_FILE_FILTER_LABEL_BYTES 64

#define ShinkiEmuMAX_DISPLAY_NAME_BYTES 64

#define ShinkiEmuMAX_RENDER_EXTENT 16384

#define ShinkiEmuRENDER_PRESERVE_ASPECT 1

#define ShinkiEmuMAX_HOST_DIRECTORY_BYTES 32768

#define ShinkiEmuINPUT_KEY 1

#define ShinkiEmuINPUT_POINTER_MOVE 2

#define ShinkiEmuINPUT_POINTER_BUTTON 3

#define ShinkiEmuINPUT_WHEEL 4

#define ShinkiEmuINPUT_WINDOW 5

#define ShinkiEmuINPUT_POINTER_CANCEL 6

#define ShinkiEmuINPUT_POINTER_CANCEL_VERSION 1

#define ShinkiEmuBUTTON_PRIMARY 1

#define ShinkiEmuBUTTON_SECONDARY 2

#define ShinkiEmuBUTTON_MIDDLE 3

#define ShinkiEmuCONTROL_PAUSE 1

#define ShinkiEmuCONTROL_RESUME 2

#define ShinkiEmuCONTROL_RETRY 3

#define ShinkiEmuSESSION_RUNNING 1

#define ShinkiEmuSESSION_PAUSED 2

#define ShinkiEmuSESSION_WAITING 3

#define ShinkiEmuSESSION_FAILED 4

#define ShinkiEmuSESSION_FINISHED 5

/**
 * Only a retained, retry-safe operation may set this flag in SESSION_FAILED.
 * Panic and fatal native failures leave it clear; Host offers End only.
 */
#define ShinkiEmuSESSION_CAN_RETRY 1

/**
 * Distinguishes this contract from earlier experimental tables using version 4.
 */
#define ShinkiEmuCORE_LAYOUT 6001129280376143874

#define ShinkiEmuINPUT_VERSION 1

#define ShinkiEmuINPUT_LEGACY 0

#define ShinkiEmuINPUT_CONTACT 1

#define ShinkiEmuINPUT_GESTURE 2

#define ShinkiEmuINPUT_ACTION 3

#define ShinkiEmuINPUT_BACK 4

#define ShinkiEmuCONTACT_DOWN 1

#define ShinkiEmuCONTACT_MOVE 2

#define ShinkiEmuCONTACT_UP 3

#define ShinkiEmuCONTACT_CANCEL 4

#define ShinkiEmuSOURCE_UNKNOWN 0

#define ShinkiEmuSOURCE_TOUCH 1

#define ShinkiEmuSOURCE_PEN 2

#define ShinkiEmuSOURCE_MOUSE 3

#define ShinkiEmuGESTURE_TAP 1

#define ShinkiEmuGESTURE_SWIPE_UP 2

#define ShinkiEmuPREFER_TOUCH 1

#define ShinkiEmuHANDLE_BACK 2

#define ShinkiEmuGPU_SCENE_VERSION 1

#define ShinkiEmuGPU_MAX_COMMANDS 65536

#define ShinkiEmuGPU_MAX_GLYPHS 65536

#define ShinkiEmuGPU_MAX_LABEL_BYTES 512

#define ShinkiEmuGPU_MAX_IMAGE_BYTES ((128 * 1024) * 1024)

/**
 * Opaque CG or background eligible for Anime4K, Real-ESRGAN, FSR, and other
 * stages of the full GPU filter chain.
 */
#define ShinkiEmuGPU_ASSET_FILTER_OPAQUE 1

/**
 * Transparent sprite or UI asset requiring alpha-safe filtering to preserve
 * clean edges without halos.
 */
#define ShinkiEmuGPU_ASSET_FILTER_ALPHA_SAFE 2

#define ShinkiEmuGPU_CLEAR 1

#define ShinkiEmuGPU_RECT 2

#define ShinkiEmuGPU_UPLOAD_TEXTURE 3

#define ShinkiEmuGPU_UPLOAD_GLYPH 4

#define ShinkiEmuGPU_RELEASE_RESOURCE 5

#define ShinkiEmuGPU_SPRITE 6

#define ShinkiEmuGPU_GLYPH_RUN 7

#define ShinkiEmuGPU_LINEAR_GLYPH_RUN 8

#define ShinkiEmuGPU_PUSH_CLIP 9

#define ShinkiEmuGPU_POP_CLIP 10

#define ShinkiEmuGPU_PUSH_TRANSFORM 11

#define ShinkiEmuGPU_POP_TRANSFORM 12

#define ShinkiEmuGPU_MASK_REVEAL 13

#define ShinkiEmuGPU_TEXTURE 14

#define ShinkiEmuGPU_UPDATE_TEXTURE 15

/**
 * Only when the host supplies the sampling v1 marker. Low byte is blend.
 */
#define ShinkiEmuGPU_SAMPLED_SPRITE 16

#define ShinkiEmuGPU_SAMPLE_LINEAR 0

#define ShinkiEmuGPU_SAMPLE_NEAREST 256

#define ShinkiEmuGPU_CLAMP_TO_SOURCE 512

#define ShinkiEmuGPU_BLEND_ALPHA 1

#define ShinkiEmuGPU_BLEND_ADD 2

#define ShinkiEmuGPU_BLEND_OPAQUE 3

#define ShinkiEmuGPU_BLEND_MULTIPLY 4

#define ShinkiEmuGPU_BLEND_SCREEN 5

#define ShinkiEmuGPU_BLEND_SCREEN_RGB 6

#define ShinkiEmuGPU_MASK_GRADIENT 1

#define ShinkiEmuGPU_MASK_THRESHOLD 2

#define ShinkiEmuGPU_IMAGE_RGBA8 1

#define ShinkiEmuGPU_IMAGE_R8 2

#define ShinkiEmuMODULE_OWNER_VERSION 1

#define ShinkiEmuPATCH_TRANSFORM_VERSION 1

#define ShinkiEmuMAX_PATCH_OPERATION_BYTES 64

#define ShinkiEmuMAX_PATCH_PARAMETERS_BYTES (1024 * 1024)

#define ShinkiEmuLOG_ERROR 1

#define ShinkiEmuLOG_WARN 2

#define ShinkiEmuLOG_INFO 3

#define ShinkiEmuLOG_DEBUG 4

#define ShinkiEmuLOG_TRACE 5

#define ShinkiEmuFIELD_TEXT 1

#define ShinkiEmuFIELD_I64 2

#define ShinkiEmuFIELD_U64 3

#define ShinkiEmuFIELD_F64 4

#define ShinkiEmuFIELD_BOOL 5

#define ShinkiEmuTEXT_DIALOGUE 1

#define ShinkiEmuTEXT_SPEAKER 2

#define ShinkiEmuTEXT_CHOICE 3

#define ShinkiEmuWINDOW_TITLE 1

#define ShinkiEmuWINDOW_FULLSCREEN 2

#define ShinkiEmuWINDOW_ICON 3

#define ShinkiEmuWINDOW_POINTER 4

#define ShinkiEmuWINDOW_MODAL 5

#define ShinkiEmuWINDOW_SIZE 6

#define ShinkiEmuWINDOW_POSITION 7

/**
 * flags is exactly 0/1; Host reports actual state using matching result bit.
 */
#define ShinkiEmuWINDOW_VISIBILITY 8

#define ShinkiEmuWINDOW_MINIMIZED 9

/**
 * Read actual window state without mutation. flags must be zero; inspect result valid_fields.
 */
#define ShinkiEmuWINDOW_QUERY_STATE 10

#define ShinkiEmuMODAL_TEXT_INPUT 1

#define ShinkiEmuMAX_MODAL_TEXT 65536

#define ShinkiEmuMAX_MODAL_BUTTONS 16

#define ShinkiEmuMAX_MODAL_BUTTON_LABEL 256

#define ShinkiEmuWINDOW_RESULT_MODAL 1

#define ShinkiEmuWINDOW_RESULT_SIZE 2

#define ShinkiEmuWINDOW_RESULT_POSITION 4

#define ShinkiEmuWINDOW_RESULT_MODE 8

#define ShinkiEmuWINDOW_RESULT_VISIBILITY 16

#define ShinkiEmuWINDOW_RESULT_MINIMIZED 32

#define ShinkiEmuFULLSCREEN_WINDOWED 0

#define ShinkiEmuFULLSCREEN_BORDERLESS 1

#define ShinkiEmuFULLSCREEN_EXCLUSIVE 2

#define ShinkiEmuPOINTER_SET_POSITION 1

#define ShinkiEmuPOINTER_SET_VISIBILITY 2

#define ShinkiEmuPOINTER_VISIBLE 4

#define ShinkiEmuPOINTER_SET_AUTOHIDE 8

#define ShinkiEmuPOINTER_SET_X 16

#define ShinkiEmuPOINTER_SET_Y 32

#define ShinkiEmuSESSION_MENU_VERSION 1

/**
 * Core-defined control commands start here; built-in CONTROL_* stay below.
 */
#define ShinkiEmuCONTROL_CORE_BASE 4096

#define ShinkiEmuSESSION_MENU_MAX_ITEMS 16

#define ShinkiEmuSESSION_MENU_LABEL_MAX 64

#define ShinkiEmuMENU_ICON_GENERIC 0

#define ShinkiEmuMENU_ICON_QUICK_SAVE 1

#define ShinkiEmuMENU_ICON_QUICK_LOAD 2

#define ShinkiEmuMENU_ICON_SAVE 3

#define ShinkiEmuMENU_ICON_LOAD 4

#define ShinkiEmuMENU_ICON_AUTO 5

#define ShinkiEmuMENU_ICON_SKIP 6

#define ShinkiEmuMENU_ICON_BACKLOG 7

#define ShinkiEmuMENU_ICON_SETTINGS 8

#define ShinkiEmuSESSION_PAUSE_VERSION 1

#define ShinkiEmuSURFACE_CPU 1

#define ShinkiEmuPIXEL_RGBA8 1

#define ShinkiEmuPIXEL_BGRA8 2

#define ShinkiEmuCOLOR_SRGB 1

#define ShinkiEmuCOLOR_LINEAR_SRGB 2

#define ShinkiEmuALPHA_OPAQUE 1

#define ShinkiEmuALPHA_IGNORED 2

#define ShinkiEmuALPHA_STRAIGHT 3

#define ShinkiEmuALPHA_PREMULTIPLIED 4

#define ShinkiEmuROWS_TOP_DOWN 1

#define ShinkiEmuROWS_BOTTOM_UP 2

#define ShinkiEmuFRAME_PENDING 0

#define ShinkiEmuFRAME_READY 1

#define ShinkiEmuFRAME_UNCHANGED 2

#define ShinkiEmuMAX_FRAME_BYTES ((512 * 1024) * 1024)

typedef struct ShinkiEmuOption_PatchWrite ShinkiEmuOption_PatchWrite;

typedef int32_t ShinkiEmuStatus;

/**
 * Borrowed bytes. Null is permitted only for an empty span. The owner keeps
 * storage immutable and alive for the whole call (descriptors: library life).
 */
typedef struct ShinkiEmuBytes {
  const uint8_t *data;
  size_t len;
} ShinkiEmuBytes;

typedef struct ShinkiEmuCaptionV1 {
  void *context;
  void (*publish)(void*, uint64_t, uint64_t, uint64_t, struct ShinkiEmuBytes, struct ShinkiEmuBytes);
  void (*preview)(void*, uint64_t, uint64_t, uint64_t, struct ShinkiEmuBytes, struct ShinkiEmuBytes);
} ShinkiEmuCaptionV1;

typedef struct ShinkiEmuHeader {
  uint32_t size;
  uint32_t version;
} ShinkiEmuHeader;

/**
 * Only the member selected by `kind` is meaningful. Boolean uses integer 0/1.
 * Reserved members must be zero; no Rust enum or owning string crosses the ABI.
 */
typedef struct ShinkiEmuConfigValue {
  uint32_t kind;
  uint32_t reserved;
  int64_t integer;
  double number;
  struct ShinkiEmuBytes text;
} ShinkiEmuConfigValue;

/**
 * Path flags apply only to STRING fields and are mutually exclusive;
 * GAME_RELATIVE requires one of them. `choice_labels` is null when
 * `choice_count` is zero, otherwise exactly `choice_count` user-visible labels
 * parallel to `choices`. `step` is 0 for none, a positive finite value for
 * NUMBER, or an integral value of at least 1 for INTEGER.
 */
typedef struct ShinkiEmuConfigField {
  struct ShinkiEmuBytes id;
  struct ShinkiEmuBytes label;
  struct ShinkiEmuBytes group;
  struct ShinkiEmuConfigValue default_value;
  int64_t integer_min;
  int64_t integer_max;
  double number_min;
  double number_max;
  uint32_t max_bytes;
  uint32_t flags;
  const struct ShinkiEmuBytes *choices;
  size_t choice_count;
  struct ShinkiEmuBytes description;
  const struct ShinkiEmuBytes *choice_labels;
  double step;
  struct ShinkiEmuBytes unit;
} ShinkiEmuConfigField;

typedef struct ShinkiEmuExtent {
  uint32_t width;
  uint32_t height;
} ShinkiEmuExtent;

/**
 * Render extents a core accepts in `OpenRequest.render_extent`. All members
 * are zero unless the descriptor declares `CAP_RENDER_EXTENT`. A zero
 * `default` means the core's native raster size.
 */
typedef struct ShinkiEmuRenderExtentSupport {
  struct ShinkiEmuExtent min;
  struct ShinkiEmuExtent max;
  struct ShinkiEmuExtent default_;
  uint32_t flags;
  uint32_t reserved;
} ShinkiEmuRenderExtentSupport;

/**
 * `display_name` is the emulator name and `family_name` the engine name shown
 * to users; both are 1..=64 UTF-8 bytes without control characters.
 */
typedef struct ShinkiEmuDescriptor {
  struct ShinkiEmuHeader header;
  struct ShinkiEmuBytes family_id;
  struct ShinkiEmuBytes plugin_id;
  struct ShinkiEmuBytes version;
  ShinkiEmuStatus (*behavior)(struct ShinkiEmuBytes, uint32_t);
  const struct ShinkiEmuBytes *formats;
  size_t format_count;
  const struct ShinkiEmuConfigField *configuration;
  size_t configuration_count;
  struct ShinkiEmuBytes display_name;
  struct ShinkiEmuBytes family_name;
  struct ShinkiEmuRenderExtentSupport render;
} ShinkiEmuDescriptor;

/**
 * Caller-owned error output. Every failure supplies a stable diagnostic code;
 * status remains machine-readable even when the optional error pointer is null.
 */
typedef struct ShinkiEmuError {
  uint32_t code_len;
  uint32_t message_len;
  uint8_t code[128];
  uint8_t message[512];
} ShinkiEmuError;

typedef struct ShinkiEmuConfigEntry {
  struct ShinkiEmuBytes id;
  struct ShinkiEmuConfigValue value;
} ShinkiEmuConfigEntry;

typedef struct ShinkiEmuWindowState {
  uint32_t drawable_width;
  uint32_t drawable_height;
  double scale_factor;
  uint32_t focused;
  uint32_t suspended;
} ShinkiEmuWindowState;

typedef struct ShinkiEmuTextItem {
  uint64_t id;
  uint32_t kind;
  uint32_t reserved;
  struct ShinkiEmuBytes text;
} ShinkiEmuTextItem;

typedef struct ShinkiEmuTextRequest {
  uint64_t session_epoch;
  uint64_t context_epoch;
  uint64_t request_id;
  const struct ShinkiEmuTextItem *items;
  size_t item_count;
} ShinkiEmuTextRequest;

typedef struct ShinkiEmuTextRange {
  uint64_t id;
  size_t offset;
  size_t len;
} ShinkiEmuTextRange;

/**
 * Caller provides text and item storage. On CAPACITY, required capacities are
 * returned and the same request ID is retried without executing Luau/network
 * twice. Host retains exactly one result until acknowledge or cancellation.
 */
typedef struct ShinkiEmuTextResult {
  uint8_t *bytes;
  size_t byte_capacity;
  size_t byte_count;
  struct ShinkiEmuTextRange *items;
  size_t item_capacity;
  size_t item_count;
} ShinkiEmuTextResult;

typedef struct ShinkiEmuTextService {
  void *context;
  ShinkiEmuStatus (*request)(void*,
                             const struct ShinkiEmuTextRequest*,
                             struct ShinkiEmuTextResult*,
                             struct ShinkiEmuError*);
  ShinkiEmuStatus (*acknowledge)(void*, uint64_t, uint64_t, uint64_t);
  /**
   * Independent native cancellation, never queued behind the Luau VM.
   */
  void (*invalidate)(void*, uint64_t, uint64_t);
} ShinkiEmuTextService;

typedef struct ShinkiEmuWindowButton {
  uint32_t id;
  uint32_t reserved;
  struct ShinkiEmuBytes label;
} ShinkiEmuWindowButton;

/**
 * Typed bounded platform request; interpretation is selected by `kind`.
 * Window titles <=4096 bytes; modal caption/message/input <=65536 bytes.
 * Icons are <=256x256 tightly packed RGBA8. Modal buttons are <=16 items
 * with <=256-byte labels. MODAL_TEXT_INPUT distinguishes empty input from
 * a message-only dialog. Cancellation returns CANCELLED, not a button answer.
 * Modal buttons are explicit IDs; Host never invents an answer headlessly.
 * QUERY_STATE returns only fields the native platform can actually observe.
 * Focus/suspension must never be substituted for fullscreen/minimized state.
 * FULLSCREEN flags select one FULLSCREEN_* mode; exclusive width/height
 * request an exact physical display mode. Unsupported modes fail explicitly.
 * POINTER flags select independent properties; x/y use the logical stage.
 * SET_POSITION supplies both coordinates; SET_X/SET_Y preserve the other
 * coordinate. Do not combine SET_POSITION with the individual coordinate bits.
 * SIZE uses physical client pixels; POSITION uses physical screen coordinates.
 * These requests alter Host output O, never the core's raster R.
 */
typedef struct ShinkiEmuWindowRequest {
  uint64_t session_epoch;
  uint64_t context_epoch;
  uint64_t request_id;
  uint32_t kind;
  uint32_t flags;
  struct ShinkiEmuBytes text;
  struct ShinkiEmuBytes pixels;
  uint32_t width;
  uint32_t height;
  int32_t x;
  int32_t y;
  uint64_t autohide_ms;
  const struct ShinkiEmuWindowButton *buttons;
  size_t button_count;
  struct ShinkiEmuBytes caption;
  struct ShinkiEmuBytes initial_text;
} ShinkiEmuWindowRequest;

/**
 * Caller-owned output, initialized before request; service preserves data and
 * capacity and writes only initialized UTF-8 bytes and len. Input dialogs
 * require capacity >= MAX_MODAL_TEXT before displaying UI; insufficient
 * capacity returns CAPACITY without displaying or consuming a user answer.
 */
typedef struct ShinkiEmuTextBuffer {
  uint8_t *data;
  size_t capacity;
  size_t len;
} ShinkiEmuTextBuffer;

typedef struct ShinkiEmuWindowResult {
  uint32_t selected_button;
  uint32_t reserved;
  uint32_t valid_fields;
  uint32_t fullscreen;
  uint32_t width;
  uint32_t height;
  int32_t x;
  int32_t y;
  struct ShinkiEmuTextBuffer input;
  uint32_t visible;
  uint32_t minimized;
} ShinkiEmuWindowResult;

typedef struct ShinkiEmuWindowService {
  void *context;
  ShinkiEmuStatus (*request)(void*,
                             const struct ShinkiEmuWindowRequest*,
                             struct ShinkiEmuWindowResult*,
                             struct ShinkiEmuError*);
  void (*invalidate)(void*, uint64_t, uint64_t);
} ShinkiEmuWindowService;

/**
 * Host-owned cancellation exists before open returns a Session. It is required
 * even without text/window services; return 1 when this session epoch is
 * cancelled, 0 otherwise. The callback must be nonblocking and thread-safe.
 */
typedef struct ShinkiEmuCancellationService {
  void *context;
  uint32_t (*is_cancelled)(void*, uint64_t);
} ShinkiEmuCancellationService;

/**
 * Services copied during open. Cancellation is required; text/window are
 * optional. Context objects stay alive until failed open or close returns.
 * Host cancellation also wakes its blocked services; core checks cancellation
 * between initialization stages and native work, including before open returns.
 */
typedef struct ShinkiEmuHostServices {
  struct ShinkiEmuHeader header;
  struct ShinkiEmuTextService text;
  struct ShinkiEmuWindowService window;
  struct ShinkiEmuCancellationService cancellation;
} ShinkiEmuHostServices;

typedef void *ShinkiEmuModuleOwner;

typedef struct ShinkiEmuServiceEntry {
  struct ShinkiEmuBytes name;
  uint32_t version;
  uint32_t size;
  const void *table;
} ShinkiEmuServiceEntry;

typedef struct ShinkiEmuOpenRequest {
  struct ShinkiEmuHeader header;
  struct ShinkiEmuBytes game_path;
  uint64_t session_epoch;
  const struct ShinkiEmuConfigEntry *configuration;
  size_t configuration_count;
  struct ShinkiEmuWindowState window;
  struct ShinkiEmuHostServices host;
  /**
   * Opaque owner from the negotiated module-owner extension, or null when
   * the core has no cross-session owner extension.
   */
  ShinkiEmuModuleOwner module_owner;
  /**
   * 0x0 selects the core default. Nonzero values require
   * `CAP_RENDER_EXTENT` and must lie within the declared min/max; otherwise
   * open fails with INVALID_ARGUMENT.
   */
  struct ShinkiEmuExtent render_extent;
  /**
   * Borrowed for open only. Copy retained service tables before returning.
   */
  const struct ShinkiEmuServiceEntry *services;
  size_t service_count;
} ShinkiEmuOpenRequest;

typedef void *ShinkiEmuSession;

typedef struct ShinkiEmuSurfaceInfo {
  uint32_t kind;
  uint32_t pixel_format;
  uint32_t color;
  uint32_t alpha;
  uint32_t rows;
  struct ShinkiEmuExtent logical;
  struct ShinkiEmuExtent raster;
  uint64_t stride;
} ShinkiEmuSurfaceInfo;

typedef struct ShinkiEmuOpenResult {
  ShinkiEmuSession session;
  uint64_t context_epoch;
  uint64_t output_epoch;
  struct ShinkiEmuSurfaceInfo surface;
} ShinkiEmuOpenResult;

typedef struct ShinkiEmuFrameIdentity {
  uint64_t session_epoch;
  uint64_t output_epoch;
  uint64_t generation;
} ShinkiEmuFrameIdentity;

/**
 * Pointer coordinates are pixels in `displayed` frame, not window or logical
 * stage coordinates. Core applies its own frame-to-game/UI mapping once.
 * Physical keys use winit code names (KeyA, Digit1, Equal, Backquote, Enter).
 * Logical keys contain actual UTF-8 characters or named keys (Enter, Escape),
 * never Debug wrappers/control characters. A committed text insertion uses
 * INPUT_KEY with an empty physical key and UTF-8 logical text (up to 32 KiB),
 * pressed=1 and repeat=0. Wheel x/y are fractional line detents, not pixels.
 * pressed/repeat and window booleans are exactly 0 or 1.
 * A core exposing `shinki.emu.input_pointer_cancel` version 1 returns a
 * `Header` using ABI v4. `INPUT_POINTER_CANCEL` clears the held `button`
 * without completing a click. If the frame is unavailable, use the last
 * accepted point. The host sends it only after negotiation; pressed and
 * repeat are zero.
 */
typedef struct ShinkiEmuInputEvent {
  uint32_t kind;
  uint32_t pressed;
  uint32_t repeat;
  uint32_t button;
  struct ShinkiEmuBytes physical_key;
  struct ShinkiEmuBytes logical_key;
  double x;
  double y;
  struct ShinkiEmuFrameIdentity displayed;
  struct ShinkiEmuWindowState window;
} ShinkiEmuInputEvent;

typedef struct ShinkiEmuSessionState {
  uint32_t state;
  uint32_t flags;
  uint64_t context_epoch;
  uint64_t output_epoch;
  struct ShinkiEmuError error;
} ShinkiEmuSessionState;

/**
 * Ordinary calls are serialized by the Host. The core schedules itself; no
 * elapsed time or advance callback exists. Session panic poisons gameplay but
 * cancel/close must still perform all reachable cleanup. `close` consumes the
 * handle on every outcome and returns only after all workers and callbacks end.
 * A failed `open` leaves a null session and performs the same cleanup itself.
 * Before close, Host prevents new cancel calls and waits for in-flight cancel
 * calls to return. No call may use the consumed handle during or after close.
 * Host publishes a successful open handle under the same synchronization as
 * cancellation; if cancellation won, it cancels/closes instead of publishing.
 */
typedef struct ShinkiEmuCoreApi {
  struct ShinkiEmuHeader header;
  uint64_t layout;
  ShinkiEmuStatus (*describe)(struct ShinkiEmuDescriptor*, struct ShinkiEmuError*);
  ShinkiEmuStatus (*open)(const struct ShinkiEmuOpenRequest*,
                          struct ShinkiEmuOpenResult*,
                          struct ShinkiEmuError*);
  ShinkiEmuStatus (*input)(ShinkiEmuSession,
                           const struct ShinkiEmuInputEvent*,
                           size_t,
                           struct ShinkiEmuError*);
  ShinkiEmuStatus (*state)(ShinkiEmuSession, struct ShinkiEmuSessionState*, struct ShinkiEmuError*);
  void (*cancel)(ShinkiEmuSession);
  ShinkiEmuStatus (*close)(ShinkiEmuSession, struct ShinkiEmuError*);
  /**
   * Returns a library-lifetime versioned C table, or UNSUPPORTED with null
   * output. Backend protocols are defined only with a real implementation.
   */
  ShinkiEmuStatus (*extension)(struct ShinkiEmuBytes, uint32_t, const void**);
} ShinkiEmuCoreApi;

typedef struct ShinkiEmuImplementationV1 {
  struct ShinkiEmuBytes plugin_id;
  struct ShinkiEmuBytes family_id;
  const struct ShinkiEmuCoreApi *api;
} ShinkiEmuImplementationV1;

typedef struct ShinkiEmuMultiCoreV1 {
  struct ShinkiEmuHeader header;
  struct ShinkiEmuBytes package_id;
  const struct ShinkiEmuImplementationV1 *entries;
  size_t count;
  /**
   * Only used when the caller has a game path but no selected implementation.
   */
  ShinkiEmuStatus (*select_game)(struct ShinkiEmuBytes,
                                 const struct ShinkiEmuCoreApi**,
                                 struct ShinkiEmuError*);
} ShinkiEmuMultiCoreV1;

typedef struct ShinkiEmuCallbackMethodV1 {
  struct ShinkiEmuBytes name;
  uint32_t version;
  /**
   * Unknown flags grant no additional privileges.
   */
  uint32_t flags;
} ShinkiEmuCallbackMethodV1;

/**
 * Requests use the index in the receiver's immutable declaration array.
 * Responses echo the original identifiers. Zero parent denotes a root call.
 * Status returned by the function indicates delivery, not business success.
 */
typedef struct ShinkiEmuCallbackMessageV1 {
  uint64_t session_epoch;
  uint64_t context_epoch;
  uint64_t id;
  uint64_t parent;
  uint32_t kind;
  uint32_t method;
  ShinkiEmuStatus status;
  uint32_t reserved;
  /**
   * Bounded UTF-8 JSON. No payload on cancellation.
   */
  struct ShinkiEmuBytes payload;
} ShinkiEmuCallbackMessageV1;

typedef struct ShinkiEmuCallbackV1 {
  struct ShinkiEmuHeader header;
  /**
   * Core templates set this to null. Bind a copy to the open session.
   */
  void *context;
  const struct ShinkiEmuCallbackMethodV1 *methods;
  size_t count;
  ShinkiEmuStatus (*callback)(void*, const struct ShinkiEmuCallbackMessageV1*);
} ShinkiEmuCallbackV1;

/**
 * Query writes null on unsupported version, otherwise returns one immutable
 * module table. It performs no IO, starts no workers and installs no logger.
 */
typedef ShinkiEmuStatus (*ShinkiEmuQuery)(uint32_t, const struct ShinkiEmuCoreApi**);

/**
 * One independently owned immutable lease. Return it exactly once, after the
 * actual upload API no longer reads the source. The CPU owner and release
 * callback remain valid after session close; release must never access a VM,
 * device, window, session or host callback. No pixel scans are required.
 */
typedef struct ShinkiEmuCpuLease {
  struct ShinkiEmuBytes pixels;
  void *owner;
  void (*release)(void*);
} ShinkiEmuCpuLease;

typedef struct ShinkiEmuFrameSurface {
  uint32_t state;
  uint32_t reserved;
  struct ShinkiEmuFrameIdentity identity;
  uint64_t timestamp_ns;
  struct ShinkiEmuSurfaceInfo info;
  /**
   * Populated only for a Ready frame.
   */
  struct ShinkiEmuCpuLease cpu;
} ShinkiEmuFrameSurface;

/**
 * Probe strings borrow module storage until the next ordinary module call.
 * Manager copies bounded metadata before making that call. NO_MATCH is normal.
 */
typedef struct ShinkiEmuProbeResult {
  struct ShinkiEmuBytes game_id;
  struct ShinkiEmuBytes format;
  uint32_t confidence_permyriad;
  uint32_t reserved;
} ShinkiEmuProbeResult;

typedef struct ShinkiEmuProbeV1 {
  struct ShinkiEmuHeader header;
  ShinkiEmuStatus (*probe)(struct ShinkiEmuBytes,
                           struct ShinkiEmuProbeResult*,
                           struct ShinkiEmuError*);
} ShinkiEmuProbeV1;

typedef struct ShinkiEmuCpuFrameV1 {
  struct ShinkiEmuHeader header;
  ShinkiEmuStatus (*frame)(ShinkiEmuSession,
                           struct ShinkiEmuFrameIdentity,
                           struct ShinkiEmuFrameSurface*,
                           struct ShinkiEmuError*);
} ShinkiEmuCpuFrameV1;

typedef struct ShinkiEmuSessionControlV1 {
  struct ShinkiEmuHeader header;
  ShinkiEmuStatus (*control)(ShinkiEmuSession, uint32_t, struct ShinkiEmuError*);
} ShinkiEmuSessionControlV1;

typedef struct ShinkiEmuLogField {
  struct ShinkiEmuBytes name;
  uint32_t kind;
  uint32_t reserved;
  struct ShinkiEmuBytes text;
  int64_t signed_;
  uint64_t unsigned_;
  double number;
} ShinkiEmuLogField;

typedef struct ShinkiEmuLogRecord {
  uint32_t level;
  uint32_t dropped_fields;
  /**
   * Empty targets identify unstructured native logs; the sink names them.
   */
  struct ShinkiEmuBytes target;
  /**
   * May be empty for native logging systems without structured event names.
   */
  struct ShinkiEmuBytes event;
  struct ShinkiEmuBytes message;
  const struct ShinkiEmuLogField *fields;
  size_t field_count;
} ShinkiEmuLogRecord;

/**
 * Installed before descriptor/probe/open; sink storage lives until process exit.
 * Callback is thread-safe; all spans are borrowed only for this invocation.
 */
typedef struct ShinkiEmuDiagnostics {
  struct ShinkiEmuHeader header;
  void *context;
  void (*emit)(void*, const struct ShinkiEmuLogRecord*);
  void (*flush)(void*);
} ShinkiEmuDiagnostics;

typedef struct ShinkiEmuDiagnosticsSinkV1 {
  struct ShinkiEmuHeader header;
  ShinkiEmuStatus (*initialize)(const struct ShinkiEmuDiagnostics*, struct ShinkiEmuError*);
} ShinkiEmuDiagnosticsSinkV1;

typedef struct ShinkiEmuCooperativePumpV1 {
  struct ShinkiEmuHeader header;
  ShinkiEmuStatus (*advance)(ShinkiEmuSession,
                             uint64_t,
                             struct ShinkiEmuFrameIdentity*,
                             struct ShinkiEmuError*);
} ShinkiEmuCooperativePumpV1;

typedef struct ShinkiEmuHostDirectoriesV1 {
  struct ShinkiEmuBytes cache_directory;
  struct ShinkiEmuBytes data_directory;
} ShinkiEmuHostDirectoriesV1;

typedef struct ShinkiEmuFileTreeV1 {
  struct ShinkiEmuHeader header;
  void *context;
  ShinkiEmuStatus (*entry)(void*,
                           struct ShinkiEmuBytes,
                           uint32_t,
                           uint8_t*,
                           size_t,
                           size_t*,
                           uint64_t*,
                           uint32_t*);
  ShinkiEmuStatus (*read_at)(void*, struct ShinkiEmuBytes, uint64_t, uint8_t*, size_t, size_t*);
  ShinkiEmuStatus (*write)(void*, struct ShinkiEmuBytes, struct ShinkiEmuBytes);
  ShinkiEmuStatus (*remove)(void*, struct ShinkiEmuBytes);
  ShinkiEmuStatus (*rename)(void*, struct ShinkiEmuBytes, struct ShinkiEmuBytes);
  ShinkiEmuStatus (*mkdir)(void*, struct ShinkiEmuBytes);
  ShinkiEmuStatus (*flush)(void*);
} ShinkiEmuFileTreeV1;

/**
 * Optional session-scoped single-file replacement. Copy during open. Call on the
 * session thread only. Submit copies path and payload before returning OK.
 * Use increasing nonzero IDs, one outstanding request. Poll until not PENDING;
 * a terminal poll consumes the result. OK confirms the host transaction for
 * one complete file. No fsync, multi-file transaction or rollback on error.
 * Cancel returns OK only if dispatch was prevented (poll yields CANCELLED).
 * Otherwise keep polling. Closing abandons observation of dispatched work.
 */
typedef struct ShinkiEmuFileCommitV1 {
  struct ShinkiEmuHeader header;
  void *context;
  ShinkiEmuStatus (*submit)(void*, uint32_t, struct ShinkiEmuBytes, struct ShinkiEmuBytes);
  ShinkiEmuStatus (*poll)(void*, uint32_t);
  ShinkiEmuStatus (*cancel)(void*, uint32_t);
} ShinkiEmuFileCommitV1;

typedef struct ShinkiEmuAudioProgressV1 {
  uint64_t accepted_frames;
  uint64_t played_frames;
} ShinkiEmuAudioProgressV1;

/**
 * Session-scoped, single mixed output. Copy this table during open.
 * Host owns context until close returns (or open fails). Join all callers first.
 * Write/flush on one producer thread. Progress and cancel may run concurrently.
 * Cancel is terminal and must interrupt backpressure. Flush before going idle.
 * No native device may be opened by the core while using this service.
 */
typedef struct ShinkiEmuAudioOutputV1 {
  struct ShinkiEmuHeader header;
  void *context;
  /**
   * Interleaved stereo f32, 48 kHz. Borrow 2 * frames samples only for this call.
   */
  ShinkiEmuStatus (*write)(void*, const float*, size_t);
  ShinkiEmuStatus (*flush)(void*);
  ShinkiEmuStatus (*progress)(void*, struct ShinkiEmuAudioProgressV1*);
  void (*cancel)(void*);
} ShinkiEmuAudioOutputV1;

/**
 * Cumulative, coherent session counters in 48 kHz source frames.
 * Pending = accepted - played - discarded. A discard retires all frames
 * not reported played, including any unavoidable device latency.
 */
typedef struct ShinkiEmuAudioProgressV2 {
  uint64_t accepted_frames;
  uint64_t played_frames;
  uint64_t discarded_frames;
  uint64_t generation;
} ShinkiEmuAudioProgressV2;

/**
 * Additional controls for AudioOutputV1. Same lifetime, separate control key.
 * May interrupt write/flush from another thread (CANCELLED for that call).
 * Stop scheduling old PCM before discard and resume only after OK.
 * Terminal V1 cancel cannot be reversed. Device buffers may have a short tail.
 */
typedef struct ShinkiEmuAudioOutputV2 {
  struct ShinkiEmuHeader header;
  void *context;
  ShinkiEmuStatus (*discard_pending)(void*);
  ShinkiEmuStatus (*progress)(void*, struct ShinkiEmuAudioProgressV2*);
} ShinkiEmuAudioOutputV2;

/**
 * Optional v1 nonblocking replacement service, queried by TEXT_ASYNC_SERVICE.
 * Submit copies all input before returning. Repeating an unacknowledged ID is
 * idempotent. Poll returns PENDING without waiting, or uses TextResult's
 * caller-owned buffers and CAPACITY retry rules. A completed result is retained
 * until acknowledge. Cancel drops only the matching request; a subsequent poll
 * returns CANCELLED. Invalidate advances the context and drops every old result.
 * All callbacks must return promptly; cancellation may run concurrently.
 */
typedef struct ShinkiEmuAsyncTextServiceV1 {
  uint32_t version;
  uint32_t size;
  void *context;
  ShinkiEmuStatus (*submit)(void*, const struct ShinkiEmuTextRequest*, struct ShinkiEmuError*);
  ShinkiEmuStatus (*poll)(void*,
                          uint64_t,
                          uint64_t,
                          uint64_t,
                          struct ShinkiEmuTextResult*,
                          struct ShinkiEmuError*);
  ShinkiEmuStatus (*cancel)(void*, uint64_t, uint64_t, uint64_t);
  ShinkiEmuStatus (*acknowledge)(void*, uint64_t, uint64_t, uint64_t);
  void (*invalidate)(void*, uint64_t, uint64_t);
} ShinkiEmuAsyncTextServiceV1;

typedef struct ShinkiEmuGpuRectV1 {
  int32_t x;
  int32_t y;
  uint32_t width;
  uint32_t height;
} ShinkiEmuGpuRectV1;

/**
 * Bytes are immutable through submit. `retain(owner)` optionally extends that
 * lifetime and returns a new owned token for `release`. A nonempty image
 * requires both callbacks. Retain/release may run on any thread; neither
 * callback may unwind or depend on the lifetime of the open session.
 */
typedef struct ShinkiEmuGpuImageV1 {
  struct ShinkiEmuExtent extent;
  uint32_t format;
  struct ShinkiEmuBytes pixels;
  const void *owner;
  void *(*retain)(const void*);
  void (*release)(void*);
} ShinkiEmuGpuImageV1;

typedef struct ShinkiEmuGpuGlyphV1 {
  struct ShinkiEmuBytes resource;
  int32_t x;
  int32_t y;
  uint32_t rotation_quadrants;
} ShinkiEmuGpuGlyphV1;

/**
 * `op` selects the named fields. Resource mutations use `resource`, draws
 * use `id`, and Sprite also uses `resource`. A zero-size `source` is absent.
 * A transform is [m11, m12, m21, m22, tx, ty]. Unused fields are zero/empty.
 */
typedef struct ShinkiEmuGpuSceneCommandV1 {
  uint32_t op;
  uint32_t mode;
  struct ShinkiEmuBytes id;
  struct ShinkiEmuBytes resource;
  struct ShinkiEmuGpuRectV1 rect;
  struct ShinkiEmuGpuRectV1 source;
  struct ShinkiEmuGpuImageV1 image;
  struct ShinkiEmuGpuImageV1 mask;
  const struct ShinkiEmuGpuGlyphV1 *glyphs;
  size_t glyph_count;
  uint8_t color[4];
  float opacity;
  float phase;
  float transform[6];
} ShinkiEmuGpuSceneCommandV1;

typedef struct ShinkiEmuGpuSceneFrameV1 {
  struct ShinkiEmuHeader header;
  uint64_t sequence;
  struct ShinkiEmuExtent logical;
  struct ShinkiEmuExtent raster;
  uint8_t clear_rgba[4];
  const struct ShinkiEmuGpuSceneCommandV1 *commands;
  size_t command_count;
} ShinkiEmuGpuSceneFrameV1;

/**
 * Optional host table. `create` returns a nonzero opaque target or UNSUPPORTED
 * (choose CPU leases before opening the game). Each target has an ordered
 * resource namespace and strictly increasing nonzero `sequence` values.
 * `submit` queues a complete frame on the host GPU without CPU pixel access.
 * The host publishes it after open commits, with its own generation under
 * output epoch 1. A GPU session's base `frame` reports Pending with generation
 * 0 and no CPU lease; `state` and `open` still report output epoch 1.
 * `capture` synchronously initializes the entire caller-owned destination with
 * packed, top-down RGBA8 (encoded sRGB, opaque alpha) on success. The requested
 * length must equal the last submitted raster's width × height × 4.
 * The host's table is borrowed for `open`; its context must stay live through
 * failed-open cleanup or `close`. Core serializes callbacks per target and
 * destroys every target before returning from open failure or close. Target
 * destruction releases retained images without clearing a published frame.
 */
typedef struct ShinkiEmuGpuSceneServiceV1 {
  uint32_t version;
  uint32_t size;
  void *context;
  ShinkiEmuStatus (*create)(void*, uint64_t, uint64_t*, struct ShinkiEmuError*);
  ShinkiEmuStatus (*submit)(void*,
                            uint64_t,
                            const struct ShinkiEmuGpuSceneFrameV1*,
                            struct ShinkiEmuError*);
  ShinkiEmuStatus (*capture)(void*, uint64_t, uint8_t*, size_t, struct ShinkiEmuError*);
  void (*destroy)(void*, uint64_t);
} ShinkiEmuGpuSceneServiceV1;

/**
 * A completed CPU-native effect frame. Its ordered `sequence` shares the
 * target namespace with GPU submits; it never changes the base frame API.
 */
typedef struct ShinkiEmuGpuRasterFrameV2 {
  struct ShinkiEmuHeader header;
  uint64_t sequence;
  struct ShinkiEmuExtent logical;
  struct ShinkiEmuGpuImageV1 image;
} ShinkiEmuGpuRasterFrameV2;

/**
 * Optional tail of the v1 service, advertised by `base.size`. `base.version`
 * remains 1. Old clients copy and use only the v1 prefix.
 * `present_raster` publishes immutable, packed, top-down RGBA8 (encoded sRGB,
 * ignored alpha) through the same ordered output as `submit`. It is for
 * native CPU producers, not for copying back a scene. The receiver may
 * retain the image. It does not change the v1 capture source.
 */
typedef struct ShinkiEmuGpuSceneServiceV2 {
  struct ShinkiEmuGpuSceneServiceV1 base;
  ShinkiEmuStatus (*present_raster)(void*,
                                    uint64_t,
                                    const struct ShinkiEmuGpuRasterFrameV2*,
                                    struct ShinkiEmuError*);
} ShinkiEmuGpuSceneServiceV2;

typedef struct ShinkiEmuGpuPresentationInfoV1 {
  struct ShinkiEmuFrameIdentity identity;
  uint64_t target;
  uint64_t sequence;
} ShinkiEmuGpuPresentationInfoV1;

/**
 * Session-scoped. Copy at open and stop all callers before close.
 * Pass null for latest, or the complete displayed input identity.
 * OK writes a renderer-accepted scene. PENDING means no retained match.
 * No GPU wait or guarantee of physical scanout.
 */
typedef struct ShinkiEmuGpuPresentationFeedbackV1 {
  struct ShinkiEmuHeader header;
  void *context;
  ShinkiEmuStatus (*query)(void*,
                           uint64_t,
                           const struct ShinkiEmuFrameIdentity*,
                           struct ShinkiEmuGpuPresentationInfoV1*);
} ShinkiEmuGpuPresentationFeedbackV1;

/**
 * Load-time request for a GPU-filtered texture in the scene resource namespace.
 */
typedef struct ShinkiEmuGpuAssetScaleRequestV3 {
  struct ShinkiEmuHeader header;
  /**
   * Stable, non-empty UTF-8 sprite or texture resource ID.
   * Limited to `GPU_MAX_LABEL_BYTES` and borrowed through the call.
   */
  struct ShinkiEmuBytes resource;
  /**
   * Source RGBA8 sRGB pixels. The host may retain the image for queued work.
   */
  struct ShinkiEmuGpuImageV1 image;
  /**
   * Desired physical pixel extent. Both axes must be nonzero and at most
   * `MAX_RENDER_EXTENT`, with RGBA8 size bounded by `GPU_MAX_IMAGE_BYTES`.
   * At 0×0, the host chooses based on the active filter and viewport.
   */
  struct ShinkiEmuExtent target;
  /**
   * One of the GPU asset filter modes. Zero defaults to opaque.
   */
  uint32_t flags;
  /**
   * Must be zero.
   */
  uint32_t reserved;
} ShinkiEmuGpuAssetScaleRequestV3;

typedef struct ShinkiEmuAssetUpscaleV1 {
  /**
   * `OK` means the host registered or queued a resident GPU-filtered texture
   * under the requested resource for scene target `id`, without GPU readback.
   * Subsequent Sprite/Texture commands use that texture and map logical
   * source rectangles against the original `image.extent`.
   *
   * `UNSUPPORTED` means there is no active asset filter or the asset would
   * not benefit from upscaling. The core can upload the original texture
   * through the normal path. Other results use the standard ABI errors
   * `INVALID_ARGUMENT`, `STALE_CONTEXT`, `CAPACITY`, and `CORE_ERROR`.
   */
  ShinkiEmuStatus (*register_filtered_asset)(void*,
                                             uint64_t,
                                             const struct ShinkiEmuGpuAssetScaleRequestV3*,
                                             struct ShinkiEmuError*);
} ShinkiEmuAssetUpscaleV1;

/**
 * For CONTACT, code is the phase. For GESTURE it is a GESTURE_* value.
 * For ACTION it is the core-defined binding. BACK uses zero.
 * Coordinates use displayed frame pixels. Time is monotonic host microseconds.
 */
typedef struct ShinkiEmuRoutedInput {
  uint32_t kind;
  uint32_t code;
  uint32_t source;
  uint32_t reserved;
  uint64_t id;
  uint64_t timestamp_us;
  double x;
  double y;
  struct ShinkiEmuFrameIdentity displayed;
} ShinkiEmuRoutedInput;

/**
 * Only BACK uses handled (0 = host fallback, 1 = consumed). Like CoreApi.input,
 * dispatch runs on the owner thread, queues work and never advances the VM.
 */
typedef struct ShinkiEmuInputV1 {
  struct ShinkiEmuHeader header;
  uint32_t mode;
  uint32_t flags;
  uint32_t tap;
  uint32_t swipe_up;
  ShinkiEmuStatus (*dispatch)(ShinkiEmuSession,
                              const struct ShinkiEmuRoutedInput*,
                              uint32_t*,
                              struct ShinkiEmuError*);
} ShinkiEmuInputV1;

/**
 * Optional Android `CoreApi.extension` table for a dynamically loaded core.
 * Negotiate `shinki.emu.android_context`, version 1; the header uses ABI v4.
 * On explicit activation, before `CoreApi.initialize`, call `initialize` with
 * a `JavaVM*` and a JNI global reference to the application context. The host
 * owns both for the life of the process. Never pass an Activity or `JNIEnv*`.
 * Repeating the call with the same pointers must succeed without reinitializing.
 */
typedef struct ShinkiEmuAndroidContextV1 {
  struct ShinkiEmuHeader header;
  ShinkiEmuStatus (*initialize)(void*, void*, struct ShinkiEmuError*);
} ShinkiEmuAndroidContextV1;

/**
 * Optional ownership extension for real cross-session module resources, e.g.
 * Musica's explicit graphics Instance owner. A Host core instance creates one
 * owner after diagnostic initialization and retains it through all its sessions.
 * Other cores report UNSUPPORTED rather than constructing a dummy owner.
 *
 * create does not start a game. On error it returns null after cleanup; Host
 * also destroys a non-null failed result defensively. destroy consumes the owner
 * on every outcome, only after sessions close and callbacks finish. Both calls
 * run on the module owner thread. Libraries remain resident after destruction.
 */
typedef struct ShinkiEmuModuleOwnerApi {
  struct ShinkiEmuHeader header;
  ShinkiEmuStatus (*create)(ShinkiEmuModuleOwner*, struct ShinkiEmuError*);
  ShinkiEmuStatus (*destroy)(ShinkiEmuModuleOwner, struct ShinkiEmuError*);
} ShinkiEmuModuleOwnerApi;

/**
 * One Host-invoked session control. `control` is unique and
 * `>= CONTROL_CORE_BASE`. `label` is library-lifetime UTF-8.
 */
typedef struct ShinkiEmuSessionMenuItem {
  uint32_t control;
  uint32_t icon;
  struct ShinkiEmuBytes label;
} ShinkiEmuSessionMenuItem;

/**
 * Core-defined in-session menu. The table and labels are library-lifetime,
 * immutable, UTF-8. Invoking an item means the Host calls
 * `SessionControlV1.control(session, item.control)`. Controls are `>= CONTROL_CORE_BASE`
 * and unique. A core returns `INVALID_STATE` when the action is not possible
 * now; this is not a session failure.
 */
typedef struct ShinkiEmuSessionMenuApi {
  struct ShinkiEmuHeader header;
  const struct ShinkiEmuSessionMenuItem *items;
  size_t count;
} ShinkiEmuSessionMenuApi;

/**
 * Optional owner-thread request for an explicit session pause. The table lives
 * for the module lifetime. A successful request may be queued. Observe the
 * session state for completion. Window lifecycle notifications are independent.
 */
typedef struct ShinkiEmuSessionPauseV1 {
  struct ShinkiEmuHeader header;
  /**
   * 1 requests pause, 0 requests resume. Reject all other values.
   */
  ShinkiEmuStatus (*set_paused)(ShinkiEmuSession, uint32_t, struct ShinkiEmuError*);
} ShinkiEmuSessionPauseV1;

/**
 * Additional picker behavior for one declared path field. Each field ID
 * appears at most once. For a file filter, supply a UTF-8 label and
 * one or more bare ASCII alphanumeric suffixes (without dots).
 * A zero extension count and empty label mean no filter. Directory
 * fields can supply a validator but cannot supply a filter.
 */
typedef struct ShinkiEmuConfigPathFieldV1 {
  struct ShinkiEmuBytes field_id;
  struct ShinkiEmuBytes filter_label;
  const struct ShinkiEmuBytes *extensions;
  size_t extension_count;
  /**
   * Read-only check before the Host persists a picked path. The input is
   * an absolute UTF-8 native path, borrowed for this call. Run on the core
   * owner thread without a session. Implementations must bound reads, have
   * no side effects and omit private data from errors.
   */
  ShinkiEmuStatus (*validate)(struct ShinkiEmuBytes, struct ShinkiEmuError*);
} ShinkiEmuConfigPathFieldV1;

/**
 * Optional table returned by `CoreApi.extension` for
 * `shinki.emu.config_paths` version 1. The table and its metadata are
 * immutable for the library lifetime. This does not replace open-time
 * validation, and neither peers nor fields need to opt in.
 */
typedef struct ShinkiEmuConfigPathsV1 {
  struct ShinkiEmuHeader header;
  const struct ShinkiEmuConfigPathFieldV1 *fields;
  size_t count;
} ShinkiEmuConfigPathsV1;

/**
 * Optional `shinki.emu.patch_transform` table, immutable for the library lifetime.
 * Invoke synchronously on the core's owner thread, without a game session. Neither
 * side retains pointers, starts asynchronous work, or unwinds across the ABI.
 */
typedef struct ShinkiEmuPatchTransformV1 {
  struct ShinkiEmuHeader header;
  /**
   * Transform one binary resource. The operation is a nonempty ASCII name,
   * the parameters a UTF-8 JSON object, and `input` an arbitrary byte span.
   * No filesystem authority or game directories are passed to the core.
   * `write` is required and may be invoked zero or more times. On failure the
   * host discards the entire result; unknown operations return UNSUPPORTED.
   */
  ShinkiEmuStatus (*transform)(struct ShinkiEmuBytes operation,
                               struct ShinkiEmuBytes input,
                               struct ShinkiEmuBytes parameters,
                               void *context,
                               struct ShinkiEmuOption_PatchWrite write,
                               struct ShinkiEmuError *error);
} ShinkiEmuPatchTransformV1;

/**
 * Timing relative to the call, in nanoseconds. A zero refresh period means
 * no display estimate. A zero minimum interval means no explicit limit.
 * A default hint clears host pacing. Hints apply only to game rendering.
 */
typedef struct ShinkiEmuFramePacingHint {
  uint64_t next_refresh_in_ns;
  uint64_t refresh_period_ns;
  uint64_t minimum_interval_ns;
} ShinkiEmuFramePacingHint;

/**
 * The host calls on its serialized session owner. The core copies the hint
 * and returns without waiting for its render thread or a refresh. Each hint
 * replaces the prior one for that session.
 */
typedef struct ShinkiEmuFramePacingV1 {
  struct ShinkiEmuHeader header;
  ShinkiEmuStatus (*update)(ShinkiEmuSession session, struct ShinkiEmuFramePacingHint hint);
} ShinkiEmuFramePacingV1;

/**
 * The host submits nonzero extents within the core's declared render range.
 * The call runs on the serialized session owner and queues the latest
 * request without waiting for allocation or rendering. OK accepts the
 * request. The resulting frame reports its actual extent through the
 * existing frame surface fields.
 */
typedef struct ShinkiEmuDynamicRenderExtentV1 {
  struct ShinkiEmuHeader header;
  ShinkiEmuStatus (*request)(ShinkiEmuSession session, struct ShinkiEmuExtent extent);
} ShinkiEmuDynamicRenderExtentV1;

#define ShinkiEmuOK 0

#define ShinkiEmuUNSUPPORTED 1

#define ShinkiEmuINVALID_ARGUMENT 2

#define ShinkiEmuINVALID_STATE 3

#define ShinkiEmuCAPACITY 4

#define ShinkiEmuCANCELLED 5

#define ShinkiEmuCORE_ERROR 6

#define ShinkiEmuPANICKED 7

#define ShinkiEmuNO_MATCH 8

#define ShinkiEmuSTALE_CONTEXT 9

/**
 * The nonblocking text service has not completed this request.
 */
#define ShinkiEmuPENDING 10

/**
 * This name is offered, but not at the requested version.
 */
#define ShinkiEmuINCOMPATIBLE 11

#endif  /* SHINKI_EMU_ABI_H */

#ifndef SHINKI_EMU_NEGOTIATION_V4
#define SHINKI_EMU_NEGOTIATION_V4
#include <string.h>
static inline int shinki_valid_key(ShinkiEmuBytes key, uint32_t version) {
  if (!version || !key.data || !key.len || key.len > 128) return 0;
  for (size_t i = 0; i < key.len; ++i)
    if (key.data[i] < 33 || key.data[i] > 126) return 0;
  return 1;
}
static inline ShinkiEmuStatus shinki_cpu_behavior(ShinkiEmuBytes key, uint32_t version) {
  static const char cpu[] = "shinki.emu.cpu_surface";
  if (!shinki_valid_key(key, version)) return ShinkiEmuINVALID_ARGUMENT;
  if (key.len != sizeof(cpu)-1 || memcmp(key.data, cpu, sizeof(cpu)-1))
    return ShinkiEmuUNSUPPORTED;
  return version == 1 ? ShinkiEmuOK : ShinkiEmuINCOMPATIBLE;
}
#ifdef __cplusplus
template<ShinkiEmuStatus (*resolve)(ShinkiEmuBytes, uint32_t, const void **)>
inline ShinkiEmuStatus shinki_extensions_v1(ShinkiEmuBytes key, uint32_t version, const void **out) {
  if (!out || reinterpret_cast<uintptr_t>(out) % alignof(void *)) return ShinkiEmuINVALID_ARGUMENT;
  *out = nullptr;
  if (!shinki_valid_key(key, version)) return ShinkiEmuINVALID_ARGUMENT;
  const void *table = nullptr;
  const auto status = resolve(key, 1, &table);
  if (status == ShinkiEmuUNSUPPORTED && !table) return status;
  if (status || !table) return ShinkiEmuINVALID_ARGUMENT;
  if (version != 1) return ShinkiEmuINCOMPATIBLE;
  *out = table;
  return ShinkiEmuOK;
}
#endif
#endif
