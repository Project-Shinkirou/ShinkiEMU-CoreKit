// SPDX-License-Identifier: Apache-2.0
#pragma once
#include <stddef.h>
#include <stdint.h>

// Matches shinki_emu_sdk::video::BgraView. Borrowed until the callback returns.
// This is a core-local SDK type, not an extension of the host ABI.
typedef struct ShinkiBgraView {
  const uint8_t *data;
  size_t len;
  uint32_t width, height;
  uint64_t pts_us, duration_us, generation;
} ShinkiBgraView;
