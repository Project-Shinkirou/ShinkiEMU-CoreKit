#pragma once
#include <shinki_emu.h>
#ifdef __cplusplus
extern "C" {
#endif
// Local Emscripten helpers. No new exports or negotiated v4 table.
typedef struct ShinkiMoviePacket {
  uint32_t kind; // 0 drained, 1 tightly packed BGRA8, 2 interleaved 48 kHz stereo s16
  uint32_t bytes, width, height;
  uint64_t pts_us, duration_us;
} ShinkiMoviePacket;

uint32_t shinki_movie_open(const uint8_t *path, size_t len, size_t encoded_limit,
                           size_t video_limit, size_t audio_limit);
// PENDING yields to the worker. CAPACITY reports metadata without consuming.
// On OK the client owns its copied bytes. Always close after EOF or error.
int shinki_movie_poll(uint32_t id, ShinkiMoviePacket *out, void *dst, size_t capacity);
void shinki_movie_close(uint32_t id);
#ifdef __cplusplus
}
#endif
