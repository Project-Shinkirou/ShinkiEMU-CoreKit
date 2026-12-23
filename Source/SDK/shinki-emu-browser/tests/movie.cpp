#include "../movie.h"
#include <cassert>
#include <emscripten.h>
#include <cstring>

static uint8_t buffer[128 * 72 * 4];
static uint64_t previous;
static unsigned frames, samples;
static bool silent;
extern "C" EMSCRIPTEN_KEEPALIVE unsigned startMovie(int small) {
  silent = small == 2;
  const char *path = silent ? "silent.mp4" : "movie.mp4";
  previous = frames = samples = 0;
  return shinki_movie_open(reinterpret_cast<const uint8_t *>(path), strlen(path),
                           1024 * 1024, small == 1 ? 32 : sizeof(buffer), 32768);
}
extern "C" EMSCRIPTEN_KEEPALIVE void stopMovie(unsigned id) { shinki_movie_close(id); }
extern "C" EMSCRIPTEN_KEEPALIVE int pullMovie(unsigned id) {
  ShinkiMoviePacket p{};
  int rc = shinki_movie_poll(id, &p, nullptr, 0);
  if (rc == ShinkiEmuPENDING || rc == ShinkiEmuCANCELLED || rc == ShinkiEmuCORE_ERROR) return rc;
  if (rc == ShinkiEmuOK) {
    assert(!p.kind && frames == 24 && (silent ? samples == 0 : samples >= 47000 && samples <= 50000));
    return 0;
  }
  assert(rc == ShinkiEmuCAPACITY && p.bytes && p.bytes <= sizeof(buffer));
  assert(p.pts_us >= previous && p.duration_us);
  previous = p.pts_us;
  ShinkiMoviePacket copy{};
  assert(!shinki_movie_poll(id, &copy, buffer, p.bytes));
  assert(!memcmp(&copy, &p, sizeof(p)));
  if (p.kind == 1) {
    assert(p.width == 128 && p.height == 72 && p.bytes == sizeof(buffer));
    assert(buffer[2] > 220 && buffer[0] < 24 && buffer[3] == 255);
    ++frames;
  } else {
    assert(p.kind == 2 && p.bytes % 4 == 0);
    samples += p.bytes / 4;
  }
  return 100;
}
