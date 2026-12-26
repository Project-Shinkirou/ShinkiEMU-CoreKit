#include <shinki_emu.h>
#include <shinki_emu_caption.h>
#include <string>
#include <type_traits>
#include <vector>
using CaptionV1 = ShinkiEmuCaptionV1;
#include <algorithm>
#include <atomic>
#include <cstring>
#include <emscripten.h>
#ifdef SHINKI_BROWSER_THREADED
#include <emscripten/eventloop.h>
#include <cstdlib>
#endif
#include "services.h"
extern "C" int shinki_emu_query(uint32_t, const ShinkiEmuCoreApi **);
static const ShinkiEmuCoreApi *api;
static bool gamepad;
static const ShinkiEmuCpuFrameV1 *videoOut;
static const ShinkiEmuCooperativePumpV1 *pump;
static ShinkiEmuOpenResult result;
static ShinkiEmuFrameSurface frame;
static ShinkiEmuError error;
static int problem;
// Each browser Worker hosts one core instance until finish().
static const ShinkiEmuModuleOwnerApi *ownerApi;
static ShinkiEmuModuleOwner owner;
static void destroyOwner() {
  if (!owner) return;
  ShinkiEmuError failure{};
  const auto status = ownerApi->destroy(owner, &failure);
  owner = nullptr;
  if (!problem && status) {
    problem = status;
    error = failure;
  }
}
#ifdef SHINKI_BROWSER_THREADED
static void caption(const uint8_t *p, int n, int draft) {
  MAIN_THREAD_EM_ASM({ Module.onCaption(UTF8ToString($0, $1), $2); }, p,n,draft);
}
static void presentView(const char *epoch,const char *seq,int stable,const uint8_t *p,unsigned n) {
  MAIN_THREAD_EM_ASM({
    postMessage({type:"caption-view",epoch:UTF8ToString($0),seq:UTF8ToString($1),
                 stable:!!$2,data:UTF8ToString($3,$4)});
  },epoch,seq,stable,p,n);
}
#else
EM_JS(void, caption, (const uint8_t *p, int n, int draft),
      { Module.onCaption(UTF8ToString(p, n), draft); });
EM_JS(void, presentView, (const char *epoch,const char *seq,int stable,const uint8_t *p,unsigned n), {
  postMessage({type:"caption-view",epoch:UTF8ToString(epoch),seq:UTF8ToString(seq),
                stable:!!stable,data:UTF8ToString(p,n)});
});
#endif
static std::vector<std::pair<std::string,bool>> boolSettings;
static unsigned sessionEpoch;
template<bool Stable>
static void present(void *,uint64_t session,uint64_t epoch,uint64_t seq,
                    ShinkiEmuBytes view,ShinkiEmuBytes) {
  if(session!=sessionEpoch || !view.data || view.len>65536)return;
  presentView(std::to_string(epoch).c_str(),std::to_string(seq).c_str(),
              Stable,view.data,view.len);
}
// One cooperative session runs on this Worker. Never retain borrowed text
// buffers across a yield. IDs are serialized as decimal strings for JS.
namespace text_bridge {
struct Slot {
  uint64_t epoch{}, id{};
  std::vector<uint64_t> ids;
  bool matches(uint64_t session, uint64_t generation, uint64_t token) const {
    return session == sessionEpoch && generation == epoch && token && token == id;
  }
};
static Slot slot;
EM_JS(int, enabled, (), { return typeof Module.requestText === "function"; });
EM_JS(void, begin, (const char *s, const char *epoch, const char *token), {
  Module.textBatch = {session_epoch:UTF8ToString(s),context_epoch:UTF8ToString(epoch),
                      request_id:UTF8ToString(token),items:[]};
});
EM_JS(void, append, (const char *id, unsigned kind, const uint8_t *data, unsigned len), {
  Module.textBatch.items.push({id:UTF8ToString(id),kind,text:UTF8ToString(data,len)});
});
EM_JS(void, startRequest, (), { Module.requestText(Module.textBatch); });
EM_JS(void, drop, (), {
  Module.textBatch?.port?.close();
  Module.textBatch = null;
});
EM_JS(int, size, (), {
  const b=Module.textBatch;
  return !b || b.failed ? -2 : b.bytes ? b.bytes.length : -1;
});
EM_JS(unsigned, copy, (unsigned index, uint8_t *dst), {
  const row=Module.textBatch.rows[index];
  HEAPU8.set(row,dst);
  return row.length;
});
static int submit(void *,const ShinkiEmuTextRequest *req,ShinkiEmuError *) {
  if (!req || req->session_epoch!=sessionEpoch || !req->context_epoch ||
      !req->request_id || !req->items || !req->item_count || req->item_count>128)
    return ShinkiEmuINVALID_ARGUMENT;
  if (slot.id) return slot.matches(req->session_epoch,req->context_epoch,req->request_id)
      ? ShinkiEmuOK : ShinkiEmuINVALID_STATE;
  if (req->context_epoch < slot.epoch) return ShinkiEmuCANCELLED;
  Slot next{req->context_epoch,req->request_id,{}};
  size_t total=0;
  for(size_t i=0;i<req->item_count;++i) {
    const auto &item=req->items[i];
    if (!item.text.data || item.text.len>1048576-total || item.reserved ||
        item.kind<1 || item.kind>3 ||
        std::find(next.ids.begin(),next.ids.end(),item.id)!=next.ids.end())
      return ShinkiEmuINVALID_ARGUMENT;
    total+=item.text.len;
    next.ids.push_back(item.id);
  }
  slot=std::move(next);
  begin(std::to_string(sessionEpoch).c_str(),std::to_string(slot.epoch).c_str(),
        std::to_string(slot.id).c_str());
  for(size_t i=0;i<req->item_count;++i) {
    const auto &v=req->items[i];
    append(std::to_string(v.id).c_str(),v.kind,v.text.data,v.text.len);
  }
  startRequest();
  return ShinkiEmuOK;
}
static int release(void *,uint64_t s,uint64_t e,uint64_t id) {
  if(!slot.matches(s,e,id)) return ShinkiEmuCANCELLED;
  slot.id=0;
  slot.ids.clear();
  drop();
  return ShinkiEmuOK;
}
static int poll(void *,uint64_t s,uint64_t e,uint64_t id,ShinkiEmuTextResult *out,ShinkiEmuError *) {
  if(!slot.matches(s,e,id)) return ShinkiEmuCANCELLED;
  if(!out) return ShinkiEmuINVALID_ARGUMENT;
  const int n=size();
  if(n==-1) return ShinkiEmuPENDING;
  if(n<0){release(nullptr,s,e,id);return ShinkiEmuCANCELLED;}
  out->byte_count=n;
  out->item_count=slot.ids.size();
  if(out->byte_capacity<out->byte_count||out->item_capacity<out->item_count)
    return ShinkiEmuCAPACITY;
  if(!out->items||(!out->bytes&&n)) return ShinkiEmuINVALID_ARGUMENT;
  size_t at=0;
  for(size_t i=0;i<slot.ids.size();++i) {
    auto len=copy(i,out->bytes ? out->bytes+at : nullptr);
    out->items[i]={slot.ids[i],at,len};
    at+=len;
  }
  return ShinkiEmuOK;
}
static void invalidate(void *,uint64_t s,uint64_t e) {
  if(s==sessionEpoch&&e>slot.epoch){drop();slot={e,0,{}};}
}
static const ShinkiEmuAsyncTextServiceV1 service{
    1,sizeof(ShinkiEmuAsyncTextServiceV1),nullptr,submit,poll,release,release,invalidate};
}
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
static std::atomic_bool closing{false};
static uint32_t cancelled(void *, uint64_t) { return closing; }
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
EMSCRIPTEN_KEEPALIVE int configureBool(const char *key, unsigned len, unsigned value) {
  if (!key || !len || len > 128 || value > 1 || boolSettings.size() >= 64)
    return ShinkiEmuINVALID_ARGUMENT;
  boolSettings.emplace_back(std::string(key,len),value != 0);
  return ShinkiEmuOK;
}
EMSCRIPTEN_KEEPALIVE int start() {
  if (result.session) return ShinkiEmuINVALID_ARGUMENT;
  error = {};
  api = nullptr;
  pauseApi = nullptr;
  actions = nullptr;
  callbacks = nullptr;
  auto settings=std::move(boolSettings);
  boolSettings.clear();
  if (shinki_emu_query(ShinkiEmuABI_VERSION, &api) || !api ||
      api->header.version != ShinkiEmuABI_VERSION || api->header.size < sizeof(*api) ||
      api->layout != ShinkiEmuCORE_LAYOUT || !api->describe || !api->extension || !api->open ||
      !api->input || !api->close)
    return problem = ShinkiEmuINVALID_ARGUMENT;
  const void *raw = nullptr;
  auto bytes = [](const char *t) {
    return ShinkiEmuBytes{(const uint8_t *)t, strlen(t)};
  };
  auto lookup = [&](const char *name, auto &target) -> int {
    using Table = std::remove_pointer_t<std::decay_t<decltype(target)>>;
    target = nullptr;
    raw = nullptr;
    const auto status = api->extension(bytes(name), 1, &raw);
    if (status == ShinkiEmuUNSUPPORTED && !raw) return 0;
    if (status == ShinkiEmuINCOMPATIBLE && !raw) return status;
    if (status || !raw || reinterpret_cast<uintptr_t>(raw) % alignof(Table))
      return ShinkiEmuINVALID_ARGUMENT;
    const auto *header = static_cast<const ShinkiEmuHeader *>(raw);
    if (header->size < sizeof(Table) || header->version != 1)
      return ShinkiEmuINVALID_ARGUMENT;
    target = static_cast<Table *>(raw);
    return 0;
  };
#ifdef SHINKI_BROWSER_THREADED
  // Browser hardwareConcurrency can exceed the preallocated pthread pool.
  // Reserve workers for the producer VM, audio and movie decoders.
  if (setenv("RAYON_NUM_THREADS", "1", 1)) return problem = ShinkiEmuCORE_ERROR;
  const ShinkiEmuMultiCoreV1 *directory = nullptr;
  if (auto rc = lookup("shinki.emu.multi_core", directory)) return problem = rc;
  if (directory && directory->select_game) {
    const ShinkiEmuCoreApi *selected = nullptr;
    if (auto rc = directory->select_game(bytes("/game"), &selected, &error))
      return problem = rc;
    if (!selected || selected->header.size < sizeof(*selected) ||
        selected->header.version != ShinkiEmuABI_VERSION ||
        selected->layout != ShinkiEmuCORE_LAYOUT || !selected->describe || !selected->open ||
        !selected->close || !selected->input || !selected->extension)
      return problem = ShinkiEmuINVALID_ARGUMENT;
    api = selected;
  }
#endif
  const ShinkiEmuDiagnosticsSinkV1 *sink = nullptr;
  if (auto rc = lookup("shinki.emu.diagnostics", sink)) return problem = rc;
  if (sink) {
    const ShinkiEmuDiagnostics log{{sizeof(log), ShinkiEmuABI_VERSION}, nullptr, emit, flush};
    if (!sink || !sink->initialize || sink->initialize(&log, &error)) return 4;
  }
  ShinkiEmuDescriptor desc{};
  if (api->describe(&desc, &error) || desc.header.size < sizeof(desc) ||
      desc.header.version != ShinkiEmuABI_VERSION || !desc.behavior)
    return problem = ShinkiEmuINVALID_ARGUMENT;
  if (auto status = desc.behavior(bytes("shinki.emu.cpu_surface"), 1))
    return problem = status;

  const ShinkiEmuHeader *marker = nullptr;
  gamepad = false;
  if (auto rc = lookup("shinki.emu.gamepad", marker)) return problem = rc;
  gamepad = marker != nullptr;
  if (auto rc = lookup("shinki.emu.cooperative_pump", pump)) return problem = rc;
#ifndef SHINKI_BROWSER_THREADED
  if (!pump) return problem = ShinkiEmuUNSUPPORTED;
#endif
  if (pump && !pump->advance) return problem = ShinkiEmuINVALID_ARGUMENT;
  if (auto rc = lookup("shinki.emu.session_pause", pauseApi)) return problem = rc;
  if (pauseApi && !pauseApi->set_paused) return problem = ShinkiEmuINVALID_ARGUMENT;
  if (auto rc = lookup("shinki.emu.session_control", actions)) return problem = rc;
  if (actions) {
    if (!actions->control) return problem = ShinkiEmuINVALID_ARGUMENT;
    const ShinkiEmuSessionMenuApi *menu = nullptr;
    if (auto rc = lookup("shinki.emu.session_menu", menu)) return problem = rc;
    if (menu) {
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
  req.header = {sizeof(req), ShinkiEmuABI_VERSION};
  req.game_path = bytes("/game");
  std::vector<ShinkiEmuConfigEntry> config;
  for(const auto &[key,value]:settings){
    ShinkiEmuConfigEntry field{};
    field.id=bytes(key.c_str());
    field.value.kind=ShinkiEmuVALUE_BOOL;
    field.value.integer=value;
    config.push_back(field);
  }
  req.configuration=config.data();
  req.configuration_count=config.size();
  req.session_epoch = ++sessionEpoch;
  req.window.drawable_width = 800;
  req.window.drawable_height = 600;
  req.window.focused = 1;
  req.window.scale_factor = 1.0;
  req.host.header = {sizeof(req.host), ShinkiEmuABI_VERSION};
  req.host.cancellation = {nullptr, cancelled};
  ShinkiEmuCallbackV1 host{{sizeof(host),1},nullptr,nullptr,0,receive};
  CaptionV1 view{nullptr,present<true>,present<false>};
  std::vector<ShinkiEmuServiceEntry> entries{entry,{bytes("shinki.emu.caption"),2,sizeof(view),&view}};

  text_bridge::slot={};
  if(text_bridge::enabled())
    entries.push_back({bytes("shinki.emu.async_text"),1,
        sizeof(text_bridge::service),&text_bridge::service});
  if (auto rc = lookup("shinki.emu.callback", callbacks)) return problem = rc;
  if (callbacks) {
    if (!callbacks || callbacks->header.version != 1 || callbacks->header.size < sizeof(*callbacks)
        || !callbacks->callback || callbacks->count > ShinkiEmuCALLBACK_MAX_METHODS ||
        (!callbacks->methods && callbacks->count)) return ShinkiEmuINVALID_ARGUMENT;
    for (size_t i=0;i<callbacks->count;++i) {
      const auto &method = callbacks->methods[i];
      if (method.version == 1 && method.name.data && method.name.len <= 128)
        bindCallback(i,method.name.data,method.name.len);
    }
    entries.push_back({bytes("shinki.emu.callback"),1,sizeof(host),&host});
  }
  raw = nullptr;
  if (auto rc = lookup("shinki.emu.cpu_frame", videoOut)) return problem = rc;
  if (!videoOut)
    return problem = ShinkiEmuUNSUPPORTED;
  if (videoOut->header.version != 1 || videoOut->header.size < sizeof(*videoOut) || !videoOut->frame)
    return problem = ShinkiEmuINVALID_ARGUMENT;
  const int caps = browser_host::capabilities();
  if (caps & 1)
    entries.push_back({bytes("shinki.emu.file_tree"), 1, sizeof(browser_host::files), &browser_host::files});
  if (caps & 4)
    entries.push_back({bytes("shinki.emu.file_commit"), 1, sizeof(browser_host::commit), &browser_host::commit});
  if (caps & 2) {
    if (auto rc = lookup("shinki.emu.audio_output", marker)) return problem = rc;
    if (!marker) return problem = ShinkiEmuUNSUPPORTED;
    entries.push_back({bytes("shinki.emu.audio_output"), 1, sizeof(browser_host::audio), &browser_host::audio});
  }
  closing = false;
  ShinkiEmuOpenResult opened{};
  if (auto rc = lookup("shinki.module_owner", ownerApi)) return problem = rc;
  if (ownerApi) {
    if (!ownerApi->create || !ownerApi->destroy)
      return problem = ShinkiEmuINVALID_ARGUMENT;
    problem = ownerApi->create(&owner, &error);
    if (problem || !owner) {
      if (!problem) problem = ShinkiEmuINVALID_ARGUMENT;
      destroyOwner();
      return problem;
    }
    req.module_owner = owner;
  }
#ifdef SHINKI_BROWSER_THREADED
  const ShinkiEmuHostDirectoriesV1 directories{bytes("/tmp"), bytes("/game")};
  entries.push_back({bytes("shinki.emu.directories"), 1, sizeof(directories), &directories});
  emscripten_runtime_keepalive_push();
#endif
  req.services = entries.data();
  req.service_count = entries.size();
  problem = api->open(&req, &opened, &error);
  if (problem || !opened.session) {
    if (!problem) problem = ShinkiEmuINVALID_ARGUMENT;
    if (opened.session) {
      ShinkiEmuError ignored{};
      api->close(opened.session, &ignored);
    }
    destroyOwner();
  }
#ifdef SHINKI_BROWSER_THREADED
  if (problem || !opened.session) emscripten_runtime_keepalive_pop();
#endif
  if (problem) return problem;
  result = opened;
  return ShinkiEmuOK;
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
  // Threaded engines advance on their own VM worker. Only poll their frame lease here.
  problem = pump ? pump->advance(result.session, uint64_t(ms * 1e6), &id, &error) : 0;
  if (problem) return nullptr;
  if (frame.cpu.release)
    frame.cpu.release(frame.cpu.owner);
  const auto previous = frame.identity;
  frame = {};
  problem = videoOut->frame(result.session, previous, &frame, &error);
  if (problem || frame.state != ShinkiEmuFRAME_READY) return nullptr;
  // bindings.js constructs a tightly packed ImageData view over this lease.
  const auto extent = frame.info.raster;
  const uint64_t row = uint64_t(extent.width) * 4;
  if (!row || !extent.height || frame.info.pixel_format != ShinkiEmuPIXEL_RGBA8 ||
      frame.info.stride != row || !frame.cpu.pixels.data ||
      frame.cpu.pixels.len / row < extent.height) {
    problem = ShinkiEmuINVALID_ARGUMENT;
    return nullptr;
  }
  return frame.cpu.pixels.data;
}
EMSCRIPTEN_KEEPALIVE unsigned width() { return frame.info.raster.width; }
EMSCRIPTEN_KEEPALIVE unsigned height() { return frame.info.raster.height; }
EMSCRIPTEN_KEEPALIVE int bottomUp() { return frame.info.rows == ShinkiEmuROWS_BOTTOM_UP; }
EMSCRIPTEN_KEEPALIVE int ignoreAlpha() { return frame.info.alpha == ShinkiEmuALPHA_IGNORED; }
EMSCRIPTEN_KEEPALIVE int hasGamepad() {
  return result.session && gamepad;
}
EMSCRIPTEN_KEEPALIVE void sendKey(int kind, double x, double y, int code) {
  if (!result.session) return;
  ShinkiEmuInputEvent e{};
  if(kind==8){
    if(!result.session || !hasGamepad()) return;
    e.kind=0x10001;
    e.button=code;
    e.x=x;
    api->input(result.session,&e,1,&error);
    return;
  }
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
  closing = true;
  problem = result.session ? api->close(result.session, &error) : 0;
  destroyOwner();
#ifdef SHINKI_BROWSER_THREADED
  if (result.session) emscripten_runtime_keepalive_pop();
#endif
  text_bridge::drop();
  text_bridge::slot={};
  result = {};
}
}
