#include <shinki_emu.h>
#include <shinki_emu_caption.h>
#include <string>
using CaptionV1 = ShinkiEmuCaptionV1;
#include <algorithm>
#include <cstring>
#include <emscripten.h>
extern "C" int shinki_emu_query(uint32_t, const ShinkiEmuCoreApi **);
static const ShinkiEmuCoreApi *api;
static const ShinkiEmuCpuFrameV1 *videoOut;
static const ShinkiEmuCooperativePumpV1 *pump;
static ShinkiEmuOpenResult result;
static ShinkiEmuFrameSurface frame;
static ShinkiEmuError error;
EM_JS(void, caption, (const uint8_t *p, int n, int draft),
      { Module.onCaption(UTF8ToString(p, n), draft); });
static unsigned sessionEpoch;
static int problem;
static const ShinkiEmuCallbackV1 *callbacks;
EM_JS(void, bindCallback, (unsigned index, const uint8_t *name, unsigned len), {
  Module.methods.set(UTF8ToString(name,len),index);
});
EM_JS(void, completeCallback, (unsigned id, int status, const uint8_t *data, unsigned len), {
  Module.reply(id,status,UTF8ToString(data,len));
});
static int receive(void *, const ShinkiEmuCallbackMessageV1 *msg) {
  if (!msg || msg->session_epoch != sessionEpoch ||
      msg->context_epoch != result.context_epoch) return ShinkiEmuSTALE_CONTEXT;
  if (msg->kind != ShinkiEmuCALLBACK_RETURN || msg->id > UINT32_MAX ||
      msg->payload.len > ShinkiEmuCALLBACK_MAX_BYTES ||
      (!msg->payload.data && msg->payload.len)) return ShinkiEmuINVALID_ARGUMENT;
  completeCallback(unsigned(msg->id),msg->status,msg->payload.data,msg->payload.len);
  return ShinkiEmuOK;
}

static const ShinkiEmuSessionControlV1 *actions;
static const ShinkiEmuSessionPauseV1 *pauseApi;
EM_JS(void, appendAction, (unsigned control, unsigned icon, const uint8_t *p, unsigned len), {
  Module.menu.push({control,icon,label:UTF8ToString(p,len)});
});
static void emit(void *, const ShinkiEmuLogRecord *) {}
static void flush(void *) {}
static uint32_t cancelled(void *, uint64_t) { return 0; }
extern "C" {
EMSCRIPTEN_KEEPALIVE const char *lastError() {
  static std::string message;
  message.assign(reinterpret_cast<const char *>(error.message),
                 std::min<size_t>(error.message_len, sizeof(error.message)));
  if (message.empty()) message = "CoreKit status " + std::to_string(problem);
  return message.c_str();
}
EMSCRIPTEN_KEEPALIVE int statusCode() { return problem; }
EMSCRIPTEN_KEEPALIVE void *sessionHandle() { return result.session; }
EMSCRIPTEN_KEEPALIVE int start() {
  if (shinki_emu_query(ShinkiEmuABI_VERSION, &api) || !api || api->layout != ShinkiEmuCORE_LAYOUT)
    return 1;
  const void *raw = nullptr;
  auto bytes = [](const char *t) {
    return ShinkiEmuBytes{(const uint8_t *)t, strlen(t)};
  };
  if (api->extension(bytes("shinki.emu.cooperative_pump"), 1, &raw))
    return 2;
  pump = (const ShinkiEmuCooperativePumpV1 *)raw;
  if (!api->extension(bytes("shinki.emu.session_pause"), 1, &raw))
    pauseApi = static_cast<const ShinkiEmuSessionPauseV1 *>(raw);
  if (!api->extension(bytes("shinki.emu.session_control"), 1, &raw)) {
    actions = static_cast<const ShinkiEmuSessionControlV1 *>(raw);
    if (!api->extension(bytes("shinki.emu.session_menu"), 1, &raw)) {
      const auto *menu = static_cast<const ShinkiEmuSessionMenuApi *>(raw);
      if (!menu || menu->count > ShinkiEmuSESSION_MENU_MAX_ITEMS ||
          (menu->count && !menu->items)) return 2;
      for (size_t i = 0; i < menu->count; ++i) {
        const auto &item = menu->items[i];
        if (!item.label.data || item.label.len > ShinkiEmuSESSION_MENU_LABEL_MAX) return 2;
        appendAction(item.control,item.icon,item.label.data,item.label.len);
      }
    }
  }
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
  req.session_epoch = ++sessionEpoch;
  req.window.drawable_width = 800;
  req.window.drawable_height = 600;
  req.window.focused = 1;
  req.window.scale_factor = 1.0;
  req.host.header = {sizeof(req.host), ShinkiEmuABI_VERSION};
  req.host.cancellation = {nullptr, cancelled};
  if (!api->extension(bytes("shinki.emu.diagnostics"), 1, &raw)) {
    const auto *sink = static_cast<const ShinkiEmuDiagnosticsSinkV1 *>(raw);
    const ShinkiEmuDiagnostics log{{sizeof(log), ShinkiEmuABI_VERSION}, nullptr, emit, flush};
    if (!sink || !sink->initialize || sink->initialize(&log, &error)) return 4;
  }
  ShinkiEmuCallbackV1 host{{sizeof(host),1},nullptr,nullptr,0,receive};
  ShinkiEmuServiceEntry entries[]{entry,{bytes("shinki.emu.callback"),1,sizeof(host),&host}};
  req.services = entries;
  req.service_count = 1;
  if (!api->extension(bytes("shinki.emu.callback"),1,&raw)) {
    callbacks = static_cast<const ShinkiEmuCallbackV1 *>(raw);
    if (!callbacks || callbacks->header.version != 1 || callbacks->header.size < sizeof(*callbacks)
        || !callbacks->callback || callbacks->count > ShinkiEmuCALLBACK_MAX_METHODS ||
        (!callbacks->methods && callbacks->count)) return ShinkiEmuINVALID_ARGUMENT;
    for (size_t i=0;i<callbacks->count;++i) {
      const auto &method = callbacks->methods[i];
      if (method.version == 1 && method.name.data && method.name.len <= 128)
        bindCallback(i,method.name.data,method.name.len);
    }
    req.service_count++;
  }
  if (api->extension(bytes("shinki.emu.cpu_frame"), 1, &raw))
    return 8;
  videoOut = static_cast<const ShinkiEmuCpuFrameV1 *>(raw);
  return problem = api->open(&req, &result, &error);
}
EMSCRIPTEN_KEEPALIVE int invoke(unsigned index,unsigned id,const uint8_t *data,unsigned size,unsigned cancel) {
  if (!callbacks || !result.session || index >= callbacks->count || !id ||
      size > ShinkiEmuCALLBACK_MAX_BYTES) return ShinkiEmuINVALID_ARGUMENT;
  ShinkiEmuCallbackMessageV1 request{sessionEpoch,result.context_epoch,id,0,
    unsigned(cancel ? ShinkiEmuCALLBACK_CANCEL : ShinkiEmuCALLBACK_CALL),index,0,0,{data,size}};
  return callbacks->callback(result.session,&request);
}
EMSCRIPTEN_KEEPALIVE const uint8_t *step(double ms) {
  ShinkiEmuFrameIdentity id{};
  if (!result.session) return nullptr;
  problem = pump->advance(result.session, uint64_t(ms * 1e6), &id, &error);
  if (problem) return nullptr;
  if (frame.cpu.release)
    frame.cpu.release(frame.cpu.owner);
  const auto previous = frame.identity;
  frame = {};
  problem = videoOut->frame(result.session, previous, &frame, &error);
  if (problem || frame.state != ShinkiEmuFRAME_READY) return nullptr;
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
EMSCRIPTEN_KEEPALIVE int sendControl(unsigned id) {
  if (!result.session || !actions || !actions->control) return ShinkiEmuUNSUPPORTED;
  return actions->control(result.session,id,&error);
}
EMSCRIPTEN_KEEPALIVE int setPaused(unsigned paused) {
  if (!result.session || !pauseApi || !pauseApi->set_paused) return ShinkiEmuUNSUPPORTED;
  return pauseApi->set_paused(result.session,paused,&error);
}
EMSCRIPTEN_KEEPALIVE void finish() {
  if (frame.cpu.release)
    frame.cpu.release(frame.cpu.owner);
  frame = {};
  if (result.session)
    api->close(result.session, &error);
  result = {};
  problem = 0;
}
}
