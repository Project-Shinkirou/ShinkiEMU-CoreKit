#pragma once
#include "shinki_emu.h"
// Optional OpenRequest service shinki.emu.caption v1. Borrowed UTF-8, copied
// by the host before return. A draft replaces the currently displayed block.
// Only publish commits a translation unit. Empty source clears the display.
typedef void (*ShinkiEmuCaptionSink)(void *context, uint64_t session_epoch,
    uint64_t context_epoch, uint64_t sequence, ShinkiEmuBytes source,
    ShinkiEmuBytes translation);
typedef struct ShinkiEmuCaptionV1 {
  void *context;
  ShinkiEmuCaptionSink publish;
  ShinkiEmuCaptionSink preview;
} ShinkiEmuCaptionV1;
