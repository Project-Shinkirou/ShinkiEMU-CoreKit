// SPDX-License-Identifier: Apache-2.0
// Test-only producer. No VM, game launch or platform frontend.
#include "asset_codecs.h"
#include "shaders.inc"
#include "shinki_android.hpp"
#include "shinki_gles.hpp"
#include "shinki_services.h"
#include <atomic>
#include <cmath>
#include <filesystem>
#include <fstream>
#include <iostream>
#ifdef _WIN32
#define EXPORT __declspec(dllexport)
#else
#define EXPORT __attribute__((visibility("default")))
#endif
int graphics(EGLDisplay);
namespace {
using namespace shinki::gles;
using B = ShinkiEmuBytes;
using E = ShinkiEmuError;
using S = ShinkiEmuSession;
namespace fs = std::filesystem;
B bytes(const char *text) { return {(const uint8_t *)text, strlen(text)}; }
template <class F> int guard(E *e, F f) noexcept {
  try {
    return f();
  } catch (const std::exception &x) {
    if (e) {
      *e = {};
      e->message_len = std::min(sizeof e->message, strlen(x.what()));
      memcpy(e->message, x.what(), e->message_len);
    }
    return ShinkiEmuCORE_ERROR;
  } catch (...) {
    return ShinkiEmuPANICKED;
  }
}
std::vector<uint8_t> load(const fs::path &file) {
  auto n = fs::file_size(file);
  if (!n || n > 16 * 1024 * 1024)
    throw std::runtime_error("bad test input");
  std::vector<uint8_t> b(n);
  if (!std::ifstream(file, std::ios::binary).read((char *)b.data(), n))
    throw std::runtime_error("short test read");
  return b;
}
constexpr int W = 1920, H = 1080;
constexpr ShinkiEmuSurfaceInfo info{ShinkiEmuSURFACE_CPU,
                                    ShinkiEmuPIXEL_RGBA8,
                                    ShinkiEmuCOLOR_SRGB,
                                    ShinkiEmuALPHA_IGNORED,
                                    ShinkiEmuROWS_TOP_DOWN,
                                    {W, H},
                                    {W, H},
                                    W * 4};
struct Test {
  ShinkiEmuAudioOutputV1 audio{};
  std::atomic<bool> cancelled{false};
  bool paused = false;
  uint64_t epoch = 0, generation = 0;
  size_t offset = 0;
  std::vector<float> pcm;
  Capture<3> capture;
  ShinkiEmuFrameSurface frames[2]{};
  ~Test() {
    for (auto &f : frames)
      if (f.cpu.release)
        f.cpu.release(f.cpu.owner);
  }
  void render(const fs::path &path) {
    auto raw = load(path / "title_bg1.cbg");
    auto title = mahoyo::assets::decodeImage({raw.data(), raw.size()});
    auto video = load(path / "frame.bgra");
    uint64_t pts = 0, duration = 0, generationAfterSeek = 0;
    if (!(std::ifstream(path / "video.txt") >> pts >> duration >>
          generationAfterSeek) ||
        !generationAfterSeek)
      throw std::runtime_error("Missing video metadata");
    auto sound = load(path / "audio.f32");
    if (title.width != W || title.height != H || video.size() != W * H * 4 ||
        sound.size() != 48000 * 8)
      throw std::runtime_error("wrong source dimensions");
    pcm.resize(sound.size() / 4);
    memcpy(pcm.data(), sound.data(), sound.size());
    if (!std::any_of(pcm.begin(), pcm.end(),
                     [](float s) { return std::abs(s) > 0.0001f; }))
      throw std::runtime_error("silent input");
    auto d = eglGetDisplay(EGL_DEFAULT_DISPLAY);
    checked(eglInitialize(d, nullptr, nullptr), "display init");
    // The fixture owns its headless process display.
    struct Cleanup {
      EGLDisplay d;
      ~Cleanup() { eglTerminate(d); }
    } cleanup{d};
    if (graphics(d))
      throw std::runtime_error("graphics contract test failed");
    Context producer(d, 1, 1), consumer(d, W, H, &producer);
    auto scope = producer.bind();
    VideoTexture texture;
    Program original(VERTEX, FRAGMENT);
    Program mask(VERTEX, MASK_FRAGMENT);
    for (int i = 0; i < 2; i++) {
      auto &src = i ? video : title.rgba;
      bool uploaded =
          i ? texture.upload(ShinkiBgraView{src.data(), src.size(), W, H, pts,
                                            duration, generationAfterSeek},
                             generationAfterSeek)
            : texture.upload(
                  RgbaFrame{src.data(), src.size(), W * 4, W, H, 0, 1}, 1);
      if (!uploaded)
        throw std::runtime_error("unexpected stale frame");
      Context::Handoff forward(producer, texture.id());
      auto active = consumer.bind();
      auto handle = forward.acquire(consumer);
      glViewport(0, 0, W, H);
      glDisable(GL_DITHER);
      glUseProgram(mask.id());
      glBindTexture(GL_TEXTURE_2D, handle);
      auto loc = [&](const char *key) {
        return glGetUniformLocation(mask.id(), key);
      };
      glUniform1i(loc("uOldFrame"), 0);
      glUniform1i(loc("uRule"), 0);
      glUniform1f(loc("uHeight"), H);
      glUniform4f(loc("uArea"), 0, 0, W, H);
      glUniform1i(loc("uProgress"), 0);
      glUniform1i(loc("uStrength"), 0);
      const float xyuv[] = {-1, -1, 0, 1, 1, -1, 1, 1, -1, 1, 0, 0, 1, 1, 1, 0};
      GLuint vbo;
      glGenBuffers(1, &vbo);
      glBindBuffer(GL_ARRAY_BUFFER, vbo);
      glBufferData(GL_ARRAY_BUFFER, sizeof(xyuv), xyuv, GL_STATIC_DRAW);
      for (int k = 0; k < 2; k++) {
        GLint a = glGetAttribLocation(mask.id(), k ? "aUv" : "aPosition");
        if (a < 0)
          throw std::runtime_error("missing upstream shader attribute");
        glEnableVertexAttribArray(a);
        glVertexAttribPointer(a, 2, GL_FLOAT, GL_FALSE, 4 * sizeof(float),
                              (void *)(uintptr_t(k) * 8));
      }
      glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
      glDeleteBuffers(1, &vbo);
      gl_checked("Mahoyo mask");
      if (capture.read(W, H, {epoch, 1, uint64_t(i + 1)}, 0, frames[i]))
        throw std::runtime_error("Capture failed");
      auto pixels = frames[i].cpu.pixels.data;
      for (size_t j = 0; j < src.size(); j++)
        if ((j % 4 == 3 ? pixels[j] != 255
                        : std::abs(int(pixels[j]) -
                                   src[i && j % 2 == 0 ? (j ^ 2) : j]) > 1))
          throw std::runtime_error(
              "GPU readback differs at " + std::to_string(j) + " input " +
              std::to_string(src[j]) + " output " + std::to_string(pixels[j]));
      // Synchronous readback has completed all sampling of this texture.
    }
  }
};
int describe(ShinkiEmuDescriptor *d, E *) {
  static B formats[] = {bytes("gles-fixture")};
  *d = {{sizeof(*d), 4},
        bytes("gles-test"),
        bytes("local.gles.fixture"),
        bytes("0.0.1"),
        shinki_cpu_behavior,
        formats,
        1,
        nullptr,
        0,
        bytes("GLES fixture"),
        bytes("GLES test"),
        {}};
  return 0;
}
int openTest(const ShinkiEmuOpenRequest *r, ShinkiEmuOpenResult *out, E *e) {
  return guard(e, [&] {
    auto s = std::make_unique<Test>();
    s->epoch = r->session_epoch;
    if (shinki_audio_output_v1(r, &s->audio))
      throw std::runtime_error(
          "Requires host audio and --audio-device nullaudiodevice");
#ifdef __ANDROID__
    shinki::android::Application::Thread thread;
    auto type = thread.load("android.opengl.GLSurfaceView");
    if (!type) {
      if (thread.env()->ExceptionCheck())
        thread.env()->ExceptionClear();
      return ShinkiEmuINVALID_STATE;
    }
    thread.env()->DeleteLocalRef(type);
#endif
    const std::string path((const char *)r->game_path.data, r->game_path.len);
#ifdef _WIN32
    s->render(fs::u8path(path));
#else
    s->render(fs::path(path));
#endif
    *out = {s.release(), 1, 1, info};
    return 0;
  });
}
int frame(S ptr, ShinkiEmuFrameIdentity, ShinkiEmuFrameSurface *out, E *) {
  auto &s = *(Test *)ptr;
  if (s.cancelled)
    return ShinkiEmuCANCELLED;
  if (!s.paused) {
    float mix[960];
    for (auto &value : mix) {
      value = s.pcm[s.offset] * .25f;
      s.offset = (s.offset + 1) % s.pcm.size();
    }
    int status = s.audio.write(s.audio.context, mix, 480);
    if (status)
      return status;
  }
  const auto &src = s.frames[(s.generation / 4) % 2];
  auto &slot = *static_cast<shinki::CpuFramePool<3>::Slot *>(src.cpu.owner);
  *out = src;
  out->cpu = shinki::CpuFramePool<3>::borrow(slot);
  out->identity.generation = ++s.generation;
  out->timestamp_ns = s.generation * 10000000;
  return 0;
}
int probe(B, ShinkiEmuProbeResult *out, E *) {
  *out = {bytes("fixture"), bytes("gles-fixture"), 10000, 0};
  return 0;
}
int control(S p, uint32_t c, E *) {
  if (c != 1 && c != 2)
    return ShinkiEmuUNSUPPORTED;
  static_cast<Test *>(p)->paused = c == 1;
  return 0;
}
int resolve(B key, uint32_t, const void **out) {
  static const ShinkiEmuCpuFrameV1 frames{{sizeof(frames), 1}, frame};
  static const ShinkiEmuProbeV1 probes{{sizeof(probes), 1}, probe};
  static const ShinkiEmuSessionControlV1 controls{{sizeof(controls), 1},
                                                  control};
  static const ShinkiEmuHeader audio{sizeof(audio), 1};
  auto is = [&](const char *name) {
    return key.len == strlen(name) && !memcmp(key.data, name, key.len);
  };
#ifdef __ANDROID__
  if (is("shinki.emu.android_context")) {
    *out = shinki::android::Application::extension();
    return ShinkiEmuOK;
  }
#endif
  if (is("shinki.emu.cpu_frame"))
    *out = &frames;
  else if (is("shinki.emu.probe"))
    *out = &probes;
  else if (is("shinki.emu.audio_output"))
    *out = &audio;
  else if (is("shinki.emu.session_control"))
    *out = &controls;
  else
    return ShinkiEmuUNSUPPORTED;
  return 0;
}
} // namespace
extern "C" EXPORT int shinki_emu_query(uint32_t v,
                                       const ShinkiEmuCoreApi **out) {
  static const ShinkiEmuCoreApi api{
      {sizeof(api), 4},
      ShinkiEmuCORE_LAYOUT,
      describe,
      openTest,
      [](S, const ShinkiEmuInputEvent *, size_t, E *) { return 0; },
      [](S p, ShinkiEmuSessionState *s, E *) {
        *s = {static_cast<Test *>(p)->paused ? 2u : 1u, 0, 1, 1, {}};
        return 0;
      },
      [](S p) {
        auto &s = *(Test *)p;
        s.cancelled = true;
        s.audio.cancel(s.audio.context);
      },
      [](S p, E *) {
        delete static_cast<Test *>(p);
        return 0;
      },
      shinki_extensions_v1<resolve>};
  if (!out)
    return 2;
  *out = v == 4 ? &api : nullptr;
  return *out ? 0 : 1;
}
