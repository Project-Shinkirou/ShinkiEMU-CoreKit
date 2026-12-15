#include "bridge.hpp"
#include <algorithm>
#include <cstring>
#include <emscripten.h>
extern "C" int shinki_emu_query(uint32_t, const ShinkiEmuCoreApi **);
static const ShinkiEmuCoreApi *api;
static const ShinkiEmuCooperativePumpV1 *pump;
static ShinkiEmuOpenResult result;
static ShinkiEmuFrameSurface frame;
static ShinkiEmuError error;
EM_JS(void, caption, (const uint8_t *p, int n, int draft),
      { Module.onCaption(UTF8ToString(p, n), draft); });
extern "C" {
EMSCRIPTEN_KEEPALIVE int start() {
  if (shinki_emu_query(4, &api))
    return 1;
  const void *raw = nullptr;
  auto bytes = [](const char *t) {
    return ShinkiEmuBytes{(const uint8_t *)t, strlen(t)};
  };
  if (api->extension(bytes("shinki.emu.cooperative_pump"), 1, &raw))
    return 2;
  pump = (const ShinkiEmuCooperativePumpV1 *)raw;
  CaptionV1 service{nullptr,
                    [](void *, uint64_t, uint64_t, uint64_t, ShinkiEmuBytes b,
                       ShinkiEmuBytes) { caption(b.data, b.len, 0); },
                    [](void *, uint64_t, uint64_t, uint64_t, ShinkiEmuBytes b,
                       ShinkiEmuBytes) { caption(b.data, b.len, 1); }};
  ShinkiEmuServiceEntry entry{bytes("shinki.emu.caption"), 1, sizeof(service),
                              &service};
  ShinkiEmuOpenRequest req{};
  req.header = {sizeof(req), 4};
  req.game_path = bytes("/game");
  req.session_epoch = 1;
  req.services = &entry;
  req.service_count = 1;
  ShinkiEmuDiagnostics diag{};
  diag.header = {sizeof(diag), 4};
  api->initialize(&diag, &error);
  ShinkiEmuProbeResult probe{};
  if (api->probe(req.game_path, &probe, &error))
    return 8;
  return api->open(&req, &result, &error);
}
EMSCRIPTEN_KEEPALIVE const uint8_t *step(double ms) {
  ShinkiEmuFrameIdentity id{};
  pump->advance(result.session, uint64_t(ms * 1e6), &id, &error);
  if (frame.cpu.release)
    frame.cpu.release(frame.cpu.owner);
  api->frame(result.session, {}, &frame, &error);
  return frame.cpu.pixels.data;
}
EMSCRIPTEN_KEEPALIVE unsigned width() { return frame.info.raster.width; }
EMSCRIPTEN_KEEPALIVE unsigned height() { return frame.info.raster.height; }
EMSCRIPTEN_KEEPALIVE void sendKey(int kind, double x, double y, int code) {
  ShinkiEmuInputEvent e{};
  e.displayed = frame.identity;
  e.x = x;
  e.y = y;
  e.kind = kind == 1 ? 2 : kind == 7 ? 6 : kind == 4 || kind == 5 ? 1 : 3;
  e.pressed = kind == 2 || kind == 4;
  e.button = code;
  std::string key;
  if (code >= 65 && code <= 90)
    key = "Key" + std::string(1, char(code));
  else if (code >= 48 && code <= 57)
    key = "Digit" + std::string(1, char(code));
  else
    switch (code) {
    case 13:
      key = "Enter";
      break;
    case 27:
      key = "Escape";
      break;
    case 32:
      key = "Space";
      break;
    case 37:
      key = "ArrowLeft";
      break;
    case 38:
      key = "ArrowUp";
      break;
    case 39:
      key = "ArrowRight";
      break;
    case 40:
      key = "ArrowDown";
      break;
    case 123:
      key = "F12";
      break;
    }
  e.physical_key = {(const uint8_t *)key.data(), key.size()};
  api->input(result.session, &e, 1, &error);
}
EMSCRIPTEN_KEEPALIVE void finish() {
  if (frame.cpu.release)
    frame.cpu.release(frame.cpu.owner);
  frame = {};
  if (result.session)
    api->close(result.session, &error);
  result = {};
}
}
