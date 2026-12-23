#include "movie.h"
#include <emscripten.h>

static_assert(sizeof(ShinkiMoviePacket) == 32);
static_assert(offsetof(ShinkiMoviePacket, pts_us) == 16);

EM_JS(uint32_t, shinki_movie_open, (const uint8_t *path, size_t len, size_t encoded_limit,
                                    size_t video_limit, size_t audio_limit), {
  const movie = Module.shinkiMovie;
  return movie ? movie.open(HEAPU8, path, len, encoded_limit, video_limit, audio_limit) : 0;
});
EM_JS(int, shinki_movie_poll, (uint32_t id, ShinkiMoviePacket *out, void *dst, size_t capacity), {
  return Module.shinkiMovie.poll(HEAPU8, id, out, dst, capacity);
});
EM_JS(void, shinki_movie_close, (uint32_t id), {
  Module.shinkiMovie.close(id);
});
