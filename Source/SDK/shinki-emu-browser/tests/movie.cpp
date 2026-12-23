#include "../movie.h"
#include <cassert>
#include <emscripten.h>
#include <cstring>

static uint8_t buffer[128 * 72 * 4];
static uint64_t previous;
static unsigned frames, samples, crossings;
static bool positive;
static bool silent, mono;
extern "C" EMSCRIPTEN_KEEPALIVE unsigned startMovie(int small) {
  silent = small == 2;
  mono = small == 4;
  const char *path = small == 3 ? "44100.mp4" : mono ? "32000.mp4" : silent ? "silent.mp4" : "movie.mp4";
  previous = frames = samples = crossings = 0;
  positive = false;
  return shinki_movie_open(reinterpret_cast<const uint8_t *>(path), strlen(path),
                           1024 * 1024, small == 1 ? 32 : sizeof(buffer), 32768);
}
extern "C" EMSCRIPTEN_KEEPALIVE void stopMovie(unsigned id) { shinki_movie_close(id); }
extern "C" EMSCRIPTEN_KEEPALIVE int pullMovie(unsigned id) {
  ShinkiMoviePacket p{};
  int rc = shinki_movie_poll(id, &p, nullptr, 0);
  if (rc == ShinkiEmuPENDING || rc == ShinkiEmuCANCELLED || rc == ShinkiEmuCORE_ERROR) return rc;
  if (rc == ShinkiEmuOK) {
    assert(!p.kind && frames == 24 && (silent ? samples == 0 : samples >= 47999 && samples <= 49536 && crossings >= 430 && crossings <= 450));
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
    const auto start = (p.pts_us * 48000 + 500000) / 1000000;
    assert(start <= samples + 1 && samples <= start + 1);
    assert((p.duration_us * 48000 + 500000) / 1000000 == p.bytes / 4);
    if (mono)
      for (unsigned i = 0; i < p.bytes; i += 4) assert(!memcmp(buffer+i, buffer+i+2, 2));
    for (unsigned i = 0; i < p.bytes; i += 4) {
      int16_t left;
      memcpy(&left, buffer + i, 2);
      if (left > 256 && !positive) ++crossings;
      if (left > 256 || left < -256) positive = left > 0;
    }
    samples += p.bytes / 4;
  }
  return 100;
}
