#include "bridge.hpp"
#include "caption_snapshot.hpp"
#include "vfs.hpp"
#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdarg>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <map>
#include <memory>
#include <vector>
#ifndef __EMSCRIPTEN__
#include <mutex>
#include <thread>
#ifdef _WIN32
#include <windows.h>
#define EXPORT extern "C" __declspec(dllexport)
#else
#define SHINKI_RETRO_HOST_AUDIO
#define EXPORT extern "C" __attribute__((visibility("default")))
#endif
#else
#include <emscripten.h>
#define EXPORT extern "C" EMSCRIPTEN_KEEPALIVE
#endif
namespace {
using namespace std;
using B = ShinkiEmuBytes;
using E = ShinkiEmuError;
using S = ShinkiEmuSession;
using I = ShinkiEmuFrameIdentity;
B spanOf(const string &s) { return {(const uint8_t *)s.data(), s.size()}; }
B lit(const char *s) { return {(const uint8_t *)s, strlen(s)}; }
string str(B b) {
  return b.len ? string((const char *)b.data, b.len) : string();
}
using Pixels = vector<uint8_t>;
struct Session {
  RetroGame game;
  uint64_t epoch = 0, output = 1, generation = 0, seq = 0, next = 0,
           period = 16666667;
  atomic<bool> stop{false}, paused{false}, finished{false};
  ShinkiEmuSurfaceInfo surface{};
  shared_ptr<Pixels> pixels;
  retro_pixel_format fmt = RETRO_PIXEL_FORMAT_0RGB1555;
  map<string, string> options;
  array<int16_t, RETROK_LAST> keys{};
  array<int16_t, 20> pad{};
  int wheel = 0;
  int mx = 0, my = 0, buttons = 0;
  double x = 0, y = 0;
  bool located = false;
  retro_disk_control_callback disk{};
  CaptionV1 captions{};
  bool useView = false;
  uint64_t captionEpoch = 1;
  string line, last, displayed;
  int stable = 0;
  vector<int16_t> samples;
  double phase = 0, rate = 44100;
  vector<char> rom;
#ifndef __EMSCRIPTEN__
  mutex lock;
  thread worker;
#ifdef SHINKI_RETRO_HOST_AUDIO
  ShinkiEmuAudioOutputV1 audio{};
  atomic<bool> failed{false};
#else
  HWAVEOUT audio = nullptr;
  struct Block {
    WAVEHDR h{};
    vector<int16_t> data;
  };
  Block blocks[8];
#endif
#endif
};
atomic<Session *> current{nullptr};
#ifndef __EMSCRIPTEN__
#define LOCK(s) lock_guard<mutex> guard((s)->lock)
#else
#define LOCK(s)
#endif
void logMessage(enum retro_log_level level, const char *fmt, ...) {
  if (!fmt || !std::getenv("SHINKI_LIBRETRO_TRACE")) return;
  va_list args;
  va_start(args, fmt);
  std::vfprintf(stderr, fmt, args);
  va_end(args);
}
bool environment(unsigned cmd, void *data) {
  auto s = current.load();
  if (!s)
    return false;
  switch (cmd) {
  case RETRO_ENVIRONMENT_GET_LOG_INTERFACE:
    if (!data) return false;
    static_cast<retro_log_callback *>(data)->log = logMessage;
    return true;
  case RETRO_ENVIRONMENT_GET_VFS_INTERFACE:
    return retro_io::provide((retro_vfs_interface_info *)data);
  case RETRO_ENVIRONMENT_GET_CORE_OPTIONS_VERSION:
#ifdef RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2
    *(unsigned *)data = 2;
#else
    *(unsigned *)data = 1;
#endif
    return true;
  case RETRO_ENVIRONMENT_GET_LANGUAGE:
    *(unsigned *)data = RETRO_LANGUAGE_ENGLISH;
    return true;
  case RETRO_ENVIRONMENT_SET_CORE_OPTIONS:
  case RETRO_ENVIRONMENT_SET_CORE_OPTIONS_INTL: {
    auto defs = cmd == RETRO_ENVIRONMENT_SET_CORE_OPTIONS
                    ? (retro_core_option_definition *)data
                    : ((retro_core_options_intl *)data)->us;
    for (auto d = defs; d && d->key; ++d)
      if (d->values[0].value)
        s->options.emplace(d->key, d->default_value ? d->default_value
                                                    : d->values[0].value);
    return true;
  }
#ifdef RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2
  case RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2:
  case RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2_INTL: {
    auto defs = cmd == RETRO_ENVIRONMENT_SET_CORE_OPTIONS_V2
                    ? (retro_core_options_v2 *)data
                    : ((retro_core_options_v2_intl *)data)->us;
    if (defs)
      for (auto d = defs->definitions; d && d->key; ++d)
        if (d->values[0].value)
          s->options.emplace(d->key, d->default_value ? d->default_value
                                                      : d->values[0].value);
    return false; // Categories are not presented.
  }
#endif
  case RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME:
  case RETRO_ENVIRONMENT_SET_INPUT_DESCRIPTORS:
  case RETRO_ENVIRONMENT_SET_CONTROLLER_INFO:
    return true;
  case RETRO_ENVIRONMENT_GET_CAN_DUPE:
    *(bool *)data = true;
    return true;
  case RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY:
    *(const char **)data = s->game.system.c_str();
    return true;
  case RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY:
    *(const char **)data = s->game.save.c_str();
    return true;
  case RETRO_ENVIRONMENT_SET_PIXEL_FORMAT: {
    auto f = *(retro_pixel_format *)data;
    if (f != RETRO_PIXEL_FORMAT_XRGB8888 && f != RETRO_PIXEL_FORMAT_RGB565 &&
        f != RETRO_PIXEL_FORMAT_0RGB1555)
      return false;
    s->fmt = f;
    return true;
  }
  case RETRO_ENVIRONMENT_SET_VARIABLES:
    for (auto v = (retro_variable *)data; v->key; v++) {
      string a = v->value;
      auto p = a.find("; ");
      if (p != string::npos)
        s->options.emplace(v->key, a.substr(p + 2, a.find('|', p + 2) - p - 2));
    }
    return true;
  case RETRO_ENVIRONMENT_GET_VARIABLE: {
    auto v = (retro_variable *)data;
    auto it = s->options.find(v->key);
    v->value = it == s->options.end() ? nullptr : it->second.c_str();
    return v->value;
  }
  case RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE:
    *(bool *)data = false;
    return true;
  case RETRO_ENVIRONMENT_SET_DISK_CONTROL_INTERFACE:
    s->disk = *(retro_disk_control_callback *)data;
    return true;
  case RETRO_ENVIRONMENT_SHUTDOWN:
    s->finished = true;
    return true;
  default:
    return false;
  }
}
void video(const void *src, unsigned w, unsigned h, size_t pitch) {
  auto s = current.load();
  int b = s->fmt == RETRO_PIXEL_FORMAT_XRGB8888 ? 4 : 2;
  if (!src || src == RETRO_HW_FRAME_BUFFER_VALID || !w || !h || w > 8192 ||
      h > 8192 || pitch < w * b)
    return;
  auto pixels = make_shared<Pixels>(w * h * 4);
  auto p = pixels->data();
  for (unsigned y = 0; y < h; y++)
    for (unsigned x = 0; x < w; x++) {
      uint32_t v = 0;
      memcpy(&v, (const uint8_t *)src + y * pitch + x * b, b);
      if (b == 4) {
        *p++ = v >> 16;
        *p++ = v >> 8;
        *p++ = v;
      } else {
        bool six = s->fmt == RETRO_PIXEL_FORMAT_RGB565;
        *p++ = ((v >> (six ? 11 : 10)) & 31) * 255 / 31;
        *p++ = ((v >> 5) & (six ? 63 : 31)) * 255 / (six ? 63 : 31);
        *p++ = (v & 31) * 255 / 31;
      }
      *p++ = 255;
    }
  if (s->surface.raster.width != w || s->surface.raster.height != h)
    s->output++;
  s->surface = {1, 1, 1, 1, 1, {w, h}, {w, h}, w * 4u};
  s->pixels = std::move(pixels);
  s->generation++;
}
size_t batch(const int16_t *p, size_t n) {
  auto s = current.load();
  if (n && n <= 65536 && s->samples.size() < 131072)
    s->samples.insert(s->samples.end(), p, p + 2 * n);
  return n;
}
void sample(int16_t l, int16_t r) {
  int16_t a[] = {l, r};
  batch(a, 1);
}
int16_t input(unsigned port, unsigned device, unsigned index, unsigned id) {
  auto s = current.load();
  if (port)
    return 0;
  if (device == RETRO_DEVICE_KEYBOARD && id < s->keys.size())
    return s->keys[id];
  if (device == RETRO_DEVICE_MOUSE) {
    if (id == RETRO_DEVICE_ID_MOUSE_WHEELUP)
      return s->wheel > 0;
    if (id == RETRO_DEVICE_ID_MOUSE_WHEELDOWN)
      return s->wheel < 0;
    if (id == RETRO_DEVICE_ID_MOUSE_MIDDLE)
      return !!(s->buttons & 4);
    if (id == 0)
      return clamp(s->mx, -32768, 32767);
    if (id == 1)
      return clamp(s->my, -32768, 32767);
    if (id == 2 || id == 3)
      return !!(s->buttons & (1 << (id - 2)));
  }
  if (device == RETRO_DEVICE_ANALOG && index < 2 && id < 2) {
    static const unsigned axes[2][2][2] = {
        {{RETROK_f, RETROK_h}, {RETROK_t, RETROK_g}},
        {{RETROK_j, RETROK_l}, {RETROK_i, RETROK_k}}};
    const auto *keys = axes[index][id];
    const int direction = s->keys[keys[1]] - s->keys[keys[0]];
    return direction ? direction * 32767 : s->pad[16 + index * 2 + id];
  }
  if (device == RETRO_DEVICE_JOYPAD) {
    static const int map[] = {
        RETROK_z,    RETROK_a,    RETROK_ESCAPE, RETROK_RETURN, RETROK_UP,
        RETROK_DOWN, RETROK_LEFT, RETROK_RIGHT,  RETROK_x,      RETROK_s, RETROK_q, RETROK_e};
    if (id < 16)
      return s->pad[id] || (id < std::size(map) && s->keys[map[id]]);
  }
  return 0;
}
void onText(const char *t) {
  auto s = current.load();
  if (*t && s->line.size() + strlen(t) < 8192) {
    s->line += t;
    s->stable = 0;
  }
}
void sendCaption(Session *s, bool stable, const string &text) {
  auto callback = stable ? s->captions.publish : s->captions.preview;
  if (!callback) return;
  const auto json = s->useView ? retro_caption::snapshot(s->seq, text) : string{};
  callback(s->captions.context, s->epoch, s->captionEpoch, s->seq,
           spanOf(s->useView ? json : text), {});
}
void publish(Session *s) { sendCaption(s, true, s->last); }
void tick(Session *s) {
  retro_run();
  s->wheel = 0;
  s->mx = s->my = 0;
  if (producer.flush)
    producer.flush();
  if (!s->line.empty() && s->line != s->displayed) {
    s->displayed = s->line;
    ++s->seq;
    sendCaption(s, false, s->displayed);
  }
  if (!s->line.empty() && ++s->stable >= 10) {
    s->last = std::move(s->line);
    s->line.clear();
    publish(s);
  }
#if defined(_WIN32) && !defined(__EMSCRIPTEN__)
  if (s->audio && !s->samples.empty())
    for (auto &b : s->blocks) {
      if (b.h.dwFlags & WHDR_INQUEUE)
        continue;
      if (b.h.dwFlags & WHDR_PREPARED)
        waveOutUnprepareHeader(s->audio, &b.h, sizeof b.h);
      b.data.swap(s->samples);
      b.h = {};
      b.h.lpData = (char *)b.data.data();
      b.h.dwBufferLength = b.data.size() * 2;
      if (!waveOutPrepareHeader(s->audio, &b.h, sizeof b.h))
        waveOutWrite(s->audio, &b.h, sizeof b.h);
      break;
    }
  s->samples.clear();
#endif
}
ShinkiEmuStatus behavior(B name, uint32_t version) {
  const auto status = shinki_cpu_behavior(name, version);
  if (status != ShinkiEmuUNSUPPORTED || !producer.offers_captions())
    return status;
  static const char key[] = "shinki.emu.caption_output";
  if (name.len != sizeof(key) - 1 || memcmp(name.data, key, sizeof(key) - 1))
    return ShinkiEmuUNSUPPORTED;
  return version == 1 ? ShinkiEmuOK : ShinkiEmuINCOMPATIBLE;
}

int describe(ShinkiEmuDescriptor *d, E *) {
  if (!d)
    return 2;
  static const B format = lit(producer.format);
  *d = {{sizeof(*d), 4},
        lit(producer.family),
        lit(producer.plugin),
        lit(producer.version),
        behavior,
        &format,
        1,
        nullptr,
        0,
        lit(producer.name),
        lit(producer.system),
        {}};
  return 0;
}
int probe(B path, ShinkiEmuProbeResult *r, E *) {
  if (!r)
    return 2;
  RetroGame g;
  if (!producer.resolve(str(path), &g, false))
    return 8;
  *r = {lit(producer.plugin), lit(producer.format), 9500, 0};
  return 0;
}
// Carry the source position across batches. Linux uses a fixed denominator
// of 48000 to avoid rounding at integral packet boundaries.
#if defined(SHINKI_RETRO_HOST_AUDIO) || defined(__EMSCRIPTEN__)
unsigned convert(vector<int16_t> &v, double &phase, double source, float *out,
                 unsigned count, double rate) {
  unsigned i = 0;
  for (; i < count; ++i) {
    size_t pos = 2 * size_t(phase / rate);
    if (pos + 1 >= v.size()) break;
    out[2 * i] = v[pos] / 32768.f;
    out[2 * i + 1] = v[pos + 1] / 32768.f;
    phase += source;
  }
  auto consumed = min(v.size() / 2, size_t(phase / rate));
  phase -= consumed * rate;
  v.erase(v.begin(), v.begin() + 2 * consumed);
  return i;
}
#endif
int openGame(const ShinkiEmuOpenRequest *r, ShinkiEmuOpenResult *out, E *) {
  if (!r || !out || r->header.version != 4 || r->header.size < sizeof(*r) ||
      !r->session_epoch)
    return 2;
  *out = {};
  if (r->service_count && (!r->services ||
      reinterpret_cast<uintptr_t>(r->services) % alignof(ShinkiEmuServiceEntry) ||
      r->service_count > PTRDIFF_MAX / sizeof(*r->services))) return ShinkiEmuINVALID_ARGUMENT;
  const CaptionV1 *plain = nullptr, *view = nullptr;
#ifdef SHINKI_RETRO_HOST_AUDIO
  const ShinkiEmuAudioOutputV1 *sink = nullptr;
#endif
  const ShinkiEmuHostDirectoriesV1 *directories = nullptr;
  bool known = false;
  for (size_t i = 0; i < r->service_count; ++i) {
    const auto &e = r->services[i];
    if (!shinki_valid_key(e.name, e.version)) return ShinkiEmuINVALID_ARGUMENT;
#ifdef SHINKI_RETRO_HOST_AUDIO
    if (str(e.name) == "shinki.emu.audio_output" && e.version == 1) {
      if (sink || !e.table || e.size < sizeof(*sink) ||
          reinterpret_cast<uintptr_t>(e.table) % alignof(ShinkiEmuAudioOutputV1))
        return ShinkiEmuINVALID_ARGUMENT;
      sink = static_cast<const ShinkiEmuAudioOutputV1 *>(e.table);
      if (sink->header.size < sizeof(*sink) || sink->header.version != 1 ||
          !sink->context || !sink->write || !sink->progress || !sink->flush || !sink->cancel)
        return ShinkiEmuINVALID_ARGUMENT;
    }
#endif
    if (str(e.name) == "shinki.emu.directories" && e.version == 1) {
      if (directories || !e.table || e.size < sizeof(*directories) ||
          reinterpret_cast<uintptr_t>(e.table) % alignof(ShinkiEmuHostDirectoriesV1))
        return ShinkiEmuINVALID_ARGUMENT;
      directories = static_cast<const ShinkiEmuHostDirectoriesV1 *>(e.table);
      const auto &data = directories->data_directory;
      if (data.len && (!data.data || data.len > PTRDIFF_MAX || memchr(data.data, 0, data.len)))
        return ShinkiEmuINVALID_ARGUMENT;
    }
    if (str(e.name) != "shinki.emu.caption") continue;
    known = true;
    if (e.version != 1 && e.version != 2) continue;
    auto &caption = e.version == 2 ? view : plain;
    if (caption || !e.table || e.size < sizeof(CaptionV1) ||
        reinterpret_cast<uintptr_t>(e.table) % alignof(CaptionV1))
      return ShinkiEmuINVALID_ARGUMENT;
    caption = static_cast<const CaptionV1 *>(e.table);
    if (!caption->publish) return ShinkiEmuINVALID_ARGUMENT;
  }
  const auto *caption = view ? view : plain;
  if (known && !caption) return ShinkiEmuINCOMPATIBLE;
  auto owner = make_unique<Session>();
  auto s = owner.get();
#ifdef SHINKI_RETRO_HOST_AUDIO
  if (!sink) return ShinkiEmuINCOMPATIBLE;
  s->audio = *sink;
#endif
  Session *empty = nullptr;
  if (!current.compare_exchange_strong(empty, s))
    return 3;
  bool init = false, loaded = false;
  try {
    s->epoch = r->session_epoch;
    if (directories) s->game.data_directory = str(directories->data_directory);
    if (!producer.resolve(str(r->game_path), &s->game, true) ||
        retro_api_version() != 1)
      throw 1;
    if (caption) s->captions = *caption;
    s->useView = view != nullptr;
    for (auto opt = producer.defaults; opt && opt->key; ++opt)
      s->options.emplace(opt->key, opt->value);
    retro_set_environment(environment);
    retro_set_video_refresh(video);
    retro_set_audio_sample(sample);
    retro_set_audio_sample_batch(batch);
    retro_set_input_poll([] {});
    retro_set_input_state(input);
    retro_system_info info{};
    retro_get_system_info(&info);
    retro_init();
    init = true;
    retro_game_info game{s->game.content.c_str(), nullptr, 0, nullptr};
    if (!info.need_fullpath && !s->game.content.empty()) {
      ifstream f(s->game.content, ios::binary);
      if (!f)
        throw 1;
      s->rom.assign(istreambuf_iterator<char>(f), {});
      game.data = s->rom.data();
      game.size = s->rom.size();
    }
    if (!retro_load_game(s->game.content.empty() ? nullptr : &game))
      throw 1;
    loaded = true;
    if (!s->game.save.empty()) {
      auto ram = retro_get_memory_data(RETRO_MEMORY_SAVE_RAM);
      auto len = retro_get_memory_size(RETRO_MEMORY_SAVE_RAM);
      if (ram && len && len <= 67108864) {
        ifstream f(s->game.save + "/save.srm", ios::binary | ios::ate);
        if (f && f.tellg() == static_cast<streamoff>(len)) {
          f.seekg(0);
          f.read((char *)ram, len);
        }
      }
    }
    if (producer.hook)
      producer.hook(onText);
    retro_system_av_info av{};
    retro_get_system_av_info(&av);
    if (av.timing.fps >= 1 && av.timing.fps <= 1000)
      s->period = uint64_t(1e9 / av.timing.fps);
    s->rate = av.timing.sample_rate;
    unsigned w = av.geometry.base_width, h = av.geometry.base_height;
    if (!w || !h) {
      w = 640;
      h = 400;
    }
    s->surface = {1, 1, 1, 1, 1, {w, h}, {w, h}, 4u * w};
    *out = {s, 1, 1, s->surface};
#ifndef __EMSCRIPTEN__
#ifdef SHINKI_RETRO_HOST_AUDIO
    if (!(s->rate >= 8000 && s->rate <= 192000)) throw 1;
#else
    DWORD rate = DWORD(av.timing.sample_rate);
    WAVEFORMATEX fmt{WAVE_FORMAT_PCM, 2, rate, rate * 4, 4, 16, 0};
    if (rate)
      waveOutOpen(&s->audio, WAVE_MAPPER, &fmt, 0, 0, CALLBACK_NULL);
#endif
    s->worker = thread([s] {
#ifdef SHINKI_RETRO_HOST_AUDIO
      vector<int16_t> batch;
      float pcm[2048];
      bool pending = false;
#endif
      auto deadline = chrono::steady_clock::now();
      while (!s->stop && !s->finished) {
        {
          LOCK(s);
          if (!s->paused)
            tick(s);
#ifdef SHINKI_RETRO_HOST_AUDIO
          batch.swap(s->samples);
#endif
        }
#ifdef SHINKI_RETRO_HOST_AUDIO
        // A host write may block. Keep input and frame leases accessible.
        const bool idle = batch.empty();
        while (!s->stop && !batch.empty()) {
          auto n = convert(batch, s->phase, s->rate, pcm, 1024, 48000);
          if (n) pending = true;
          if (n && s->audio.write(s->audio.context, pcm, n)) {
            if (!s->stop) s->failed = true;
            return;
          }
        }
        if (pending && !s->stop && (idle || s->paused || s->finished)) {
          if (s->audio.flush(s->audio.context)) {
            if (!s->stop) s->failed = true;
            return;
          }
          pending = false;
        }
#endif
        deadline += chrono::nanoseconds(s->period);
        deadline = max(deadline, chrono::steady_clock::now());
        this_thread::sleep_until(deadline);
      }
    });
#endif
    owner.release();
    return 0;
  } catch (...) {
    if (loaded)
      retro_unload_game();
    if (init)
      retro_deinit();
    current = nullptr;
    *out = {};
    return 6;
  }
}
int send(S h, const ShinkiEmuInputEvent *events, size_t n, E *) {
  auto s = (Session *)h;
  LOCK(s);
  static const map<string, int> special = {
      {"Enter", 13},      {"Escape", 27},       {"Space", 32},
      {"Tab", 9},         {"Backspace", 8},     {"ArrowUp", 273},
      {"ArrowDown", 274}, {"ArrowRight", 275},  {"ArrowLeft", 276},
      {"ShiftLeft", 304}, {"ControlLeft", 306}, {"F12", 293}};
  for (size_t i = 0; i < n; i++) {
    auto &e = events[i];
    if (e.kind == 0x10001) {
      if (e.button >= s->pad.size() || !std::isfinite(e.x) || e.x < -1 || e.x > 1)
        return ShinkiEmuINVALID_ARGUMENT;
      s->pad[e.button] = e.button < 16 ? e.x > 0.5 : std::lround(e.x * 32767);
      continue;
    }
    if (e.kind == 1) {
      auto k = str(e.physical_key);
      int key = k.size() == 4 && k.substr(0, 3) == "Key"     ? tolower(k[3])
                : k.size() == 6 && k.substr(0, 5) == "Digit" ? k[5]
                : special.count(k)                           ? special.at(k)
                                                             : 0;
      if (key > 0 && key < RETROK_LAST)
        s->keys[key] = e.pressed;
    }
    if (e.kind == 4)
      s->wheel += int(e.y);
    if (e.kind == 2) {
      if (s->located) {
        s->mx += int(e.x - s->x);
        s->my += int(e.y - s->y);
      }
      s->located = true;
      s->x = e.x;
      s->y = e.y;
    }
    if ((e.kind == 3 || e.kind == 6) && e.button >= 1 && e.button <= 3) {
      int bit = 1 << (e.button - 1);
      if (e.pressed)
        s->buttons |= bit;
      else
        s->buttons &= ~bit;
    }
    if (e.kind == 5 && (!e.window.focused || e.window.suspended)) {
      s->pad.fill(0);
      s->keys.fill(0);
      s->buttons = 0;
      s->located = false;
    }
  }
  return 0;
}
int frame(S h, I prev, ShinkiEmuFrameSurface *f, E *) {
  auto s = (Session *)h;
  LOCK(s);
  *f = {};
  f->identity = {s->epoch, s->output, s->generation};
  if (!s->pixels)
    return 0;
  if (prev.session_epoch == s->epoch && prev.generation == s->generation &&
      prev.output_epoch == s->output) {
    f->state = 2;
    return 0;
  }
  f->state = 1;
  f->info = s->surface;
  f->timestamp_ns = s->generation * s->period;
  f->cpu = {{s->pixels->data(), s->pixels->size()},
            new shared_ptr<Pixels>(s->pixels),
            [](void *p) { delete (shared_ptr<Pixels> *)p; }};
  return 0;
}
void cancelGame(S h) {
  auto s = (Session *)h;
  if (s->stop.exchange(true)) return;
#ifdef SHINKI_RETRO_HOST_AUDIO
  s->audio.cancel(s->audio.context);
#endif
}
int closeGame(S h, E *) {
  auto s = (Session *)h;
  cancelGame(h);
#ifndef __EMSCRIPTEN__
  s->worker.join();
#ifndef SHINKI_RETRO_HOST_AUDIO
  if (s->audio) {
    waveOutReset(s->audio);
    for (auto &b : s->blocks)
      if (b.h.dwFlags & WHDR_PREPARED)
        waveOutUnprepareHeader(s->audio, &b.h, sizeof b.h);
    waveOutClose(s->audio);
  }
#endif
#endif
  if (producer.hook)
    producer.hook(nullptr);
  if (!s->game.save.empty()) {
    auto ram = retro_get_memory_data(RETRO_MEMORY_SAVE_RAM);
    auto len = retro_get_memory_size(RETRO_MEMORY_SAVE_RAM);
    if (ram && len && len <= 67108864) {
      ofstream f(s->game.save + "/save.srm", ios::binary);
      f.write((const char *)ram, len);
    }
  }
  retro_unload_game();
  retro_deinit();
  current = nullptr;
  delete s;
  return 0;
}
int control(S h, uint32_t cmd, E *) {
  auto s = (Session *)h;
  LOCK(s);
  auto &disk = s->disk;
  if (cmd == 4096 || cmd == 4097) {
    if (!disk.get_num_images || !disk.get_image_index ||
        !disk.set_eject_state || !disk.set_image_index)
      return 3;
    unsigned n = disk.get_num_images();
    if (n < 2)
      return 3;
    unsigned idx = (disk.get_image_index() + (cmd == 4096 ? 1 : n - 1)) % n;
    if (!disk.set_eject_state(true))
      return 3;
    bool ok = disk.set_image_index(idx);
    return disk.set_eject_state(false) && ok ? 0 : 3;
  }
  if (cmd == 4098 || cmd == 4099) {
    const string name = s->game.save + "/quick.state";
    if (cmd == 4098) {
      auto len = retro_serialize_size();
      if (!len || len > 268435456)
        return 3;
      Pixels bytes(len);
      if (!retro_serialize(bytes.data(), len))
        return 3;
      ofstream f(name, ios::binary);
      f.write((char *)bytes.data(), len);
      f.close();
      return f ? 0 : 3;
    }
    ifstream f(name, ios::binary | ios::ate);
    if (!f || f.tellg() <= 0 || f.tellg() > 268435456)
      return 3;
    Pixels bytes(static_cast<size_t>(f.tellg()));
    f.seekg(0);
    if (!f.read((char *)bytes.data(), bytes.size()) ||
        !retro_unserialize(bytes.data(), bytes.size()))
      return 3;
  } else if (cmd == 4100)
    retro_reset();
  else
    return 1;
  s->line.clear();
  s->last.clear();
  s->displayed.clear();
  ++s->captionEpoch;
  ++s->seq;
  publish(s);
  if (producer.hook) producer.hook(onText);
  s->samples.clear();
  return 0;
}
int ext(B key, uint32_t v, const void **out) {
  *out = nullptr;
  if (v != 1)
    return 1;
  static const ShinkiEmuProbeV1 detector{{sizeof(detector), 1}, probe};
  static const ShinkiEmuCpuFrameV1 videoOut{{sizeof(videoOut), 1}, frame};
  static const ShinkiEmuSessionControlV1 commands{{sizeof(commands), 1}, control};
  const auto name = str(key);
  static const ShinkiEmuHeader gamepad{sizeof(ShinkiEmuHeader),1};
#ifdef SHINKI_RETRO_HOST_AUDIO
  static const ShinkiEmuHeader audio{sizeof(ShinkiEmuHeader), 1};
  if (name == "shinki.emu.audio_output") *out = &audio;
#endif
  if (name == "shinki.emu.gamepad") *out = &gamepad;
  if (name == "shinki.emu.probe") *out = &detector;
  if (name == "shinki.emu.cpu_frame") *out = &videoOut;
  if (name == "shinki.emu.session_control") *out = &commands;
  if (*out) return ShinkiEmuOK;
  static const ShinkiEmuSessionMenuItem items[] = {
      {4096, 0, lit("Next disk")},
      {4097, 0, lit("Previous disk")},
      {4098, 1, lit("Quick save")},
      {4099, 2, lit("Quick load")},
      {4100, 0, lit("Reset")}};
  static const ShinkiEmuSessionMenuApi menu{{sizeof(menu), 1},
      items + (producer.disks ? 0 : 2), producer.disks ? 5u : 3u};
  if (str(key) == "shinki.emu.session_menu") {
    *out = &menu;
    return 0;
  }
  static const ShinkiEmuSessionPauseV1 pause = {
      {sizeof(pause), 1}, [](S h, uint32_t p, E *) {
        if (p > 1)
          return 2;
        ((Session *)h)->paused = bool(p);
        return 0;
      }};
  if (str(key) == "shinki.emu.session_pause") {
    *out = &pause;
    return 0;
  }
#ifdef __EMSCRIPTEN__
  static const ShinkiEmuCooperativePumpV1 pump = {
      {sizeof(pump), 1}, [](S h, uint64_t now, I *i, E *) {
        auto s = (Session *)h;
        if (!s->next || s->paused || now > s->next + 4 * s->period)
          s->next = now;
        while (!s->paused && !s->stop && !s->finished && now >= s->next) {
          tick(s);
          s->next += s->period;
        }
        *i = {s->epoch, s->output, s->generation};
        return 0;
      }};
  if (str(key) == "shinki.emu.cooperative_pump") {
    *out = &pump;
    return 0;
  }
#endif
  return 1;
}
const ShinkiEmuCoreApi api = {
    {sizeof(api), 4},
    ShinkiEmuCORE_LAYOUT,
    describe,
    openGame,
    send,
    [](S h, ShinkiEmuSessionState *r, E *) {
      auto s = (Session *)h;
      LOCK(s);
      *r = {};
#ifdef SHINKI_RETRO_HOST_AUDIO
      if (s->failed) return int(ShinkiEmuCORE_ERROR);
#endif
      r->state = s->finished ? 5 : s->paused ? 2 : 1;
      r->context_epoch = 1;
      r->output_epoch = s->output;
      return 0;
    },
    cancelGame,
    closeGame,
    shinki_extensions_v1<ext>};
} // namespace
EXPORT int shinki_emu_query(uint32_t v, const ShinkiEmuCoreApi **out) {
  if (!out)
    return 2;
  *out = v == 4 ? &api : nullptr;
  return v == 4 ? 0 : 1;
}

#ifdef __EMSCRIPTEN__
EXPORT void pullAudio(float *out, unsigned count, double rate) {
  auto s = current.load();
  if (!s || !rate)
    return;
  auto used = convert(s->samples, s->phase, s->rate / rate, out, count, 1);
  fill(out + 2 * used, out + 2 * count, 0.f);
}
EXPORT int action(unsigned cmd) {
  return control(current.load(), cmd, nullptr);
}
#endif

void shinki_retro_redraw(const std::string &text) {
  auto s = current.load();
  if (!s || text.size() > 65536)
    return;
  if (text.empty()) {
    s->line.clear();
    s->last.clear();
    s->displayed.clear();
    ++s->seq;
    publish(s);
    return;
  }
  if (text == s->displayed || text == s->line)
    return;
  s->line = text;
  s->stable = 0;
}
