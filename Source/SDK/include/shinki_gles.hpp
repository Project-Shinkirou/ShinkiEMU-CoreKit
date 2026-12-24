// SPDX-License-Identifier: Apache-2.0
#pragma once
#include <EGL/egl.h>
#include <GLES3/gl3.h>
#include <algorithm>
#include <cstring>
#include <shinki_cpu_pool.hpp>
#include <shinki_video.h>
#include <stdexcept>
#include <string>
#include <vector>

namespace shinki::gles {
inline void checked(bool ok, const char *operation) {
  if (!ok)
    throw std::runtime_error(std::string(operation) + " EGL error " +
                             std::to_string(eglGetError()));
}
inline void gl_checked(const char *operation) {
  auto error = glGetError();
  if (error != GL_NO_ERROR)
    throw std::runtime_error(std::string(operation) + " GL error " +
                             std::to_string(error));
}

// The caller owns and initializes the display. Never terminate another core's
// EGL display.
class Context {
  EGLDisplay display_;
  EGLConfig config_{};
  EGLContext context_ = EGL_NO_CONTEXT;
  EGLSurface surface_ = EGL_NO_SURFACE;
  struct Group {};
  std::shared_ptr<Group> group_;
  struct Borrow {};
  explicit Context(Borrow)
      : display_(eglGetCurrentDisplay()), context_(eglGetCurrentContext()),
        group_(std::make_shared<Group>()) {
    EGLint version = 0;
    if (eglQueryAPI() != EGL_OPENGL_ES_API || display_ == EGL_NO_DISPLAY ||
        context_ == EGL_NO_CONTEXT ||
        !eglQueryContext(display_, context_, EGL_CONTEXT_CLIENT_VERSION,
                         &version) ||
        version < 3)
      throw std::logic_error("No active GLES3 context");
  }

public:
  // Borrow once per host context generation, on its GL thread. Only the
  // host may bind or destroy it. Use it as a parent for offscreen contexts.
  static Context borrow_current() { return Context(Borrow{}); }
  EGLDisplay display() const { return display_; }

  Context(EGLDisplay display, int width, int height,
          const Context *share = nullptr)
      : display_(display),
        group_(share ? share->group_ : std::make_shared<Group>()) {
    if (display == EGL_NO_DISPLAY || width <= 0 || height <= 0 ||
        (share && display != share->display_))
      throw std::invalid_argument("Invalid offscreen surface");
    const EGLint attrs[] = {EGL_SURFACE_TYPE,
                            EGL_PBUFFER_BIT,
                            EGL_RENDERABLE_TYPE,
                            0x40, // EGL_OPENGL_ES3_BIT
                            EGL_RED_SIZE,
                            8,
                            EGL_GREEN_SIZE,
                            8,
                            EGL_BLUE_SIZE,
                            8,
                            EGL_ALPHA_SIZE,
                            8,
                            EGL_NONE};
    EGLint count = 0;
    if (share && share->surface_ != EGL_NO_SURFACE)
      config_ = share->config_;
    else
      checked(eglChooseConfig(display, attrs, &config_, 1, &count) &&
                  count == 1,
              "choose GLES3 config");
    const EGLint extent[] = {EGL_WIDTH, width, EGL_HEIGHT, height, EGL_NONE};
    const EGLint version[] = {EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE};
    auto api = eglQueryAPI();
    checked(eglBindAPI(EGL_OPENGL_ES_API), "bind GLES");
    surface_ = eglCreatePbufferSurface(display, config_, extent);
    if (surface_ != EGL_NO_SURFACE)
      context_ = eglCreateContext(
          display, config_, share ? share->context_ : EGL_NO_CONTEXT, version);
    auto error = context_ == EGL_NO_CONTEXT ? eglGetError() : EGL_SUCCESS;
    bool restored = eglBindAPI(api);
    if (context_ == EGL_NO_CONTEXT || !restored) {
      if (context_ != EGL_NO_CONTEXT)
        eglDestroyContext(display, context_);
      if (surface_ != EGL_NO_SURFACE)
        eglDestroySurface(display, surface_);
      throw std::runtime_error(
          "EGL context creation or API restoration failed: " +
          std::to_string(error));
    }
  }
  Context(const Context &) = delete;
  Context &operator=(const Context &) = delete;
  ~Context() {
    if (surface_ == EGL_NO_SURFACE)
      return;
    eglDestroyContext(display_, context_);
    eglDestroySurface(display_, surface_);
  }
  bool current() const { return eglGetCurrentContext() == context_; }
  class Binding {
    EGLenum api_ = eglQueryAPI();
    EGLDisplay previous_ = eglGetCurrentDisplay(), bound_;
    EGLContext ctx_ = eglGetCurrentContext();
    EGLSurface draw_ = eglGetCurrentSurface(EGL_DRAW),
               read_ = eglGetCurrentSurface(EGL_READ);

  public:
    explicit Binding(const Context &c) : bound_(c.display_) {
      if (c.surface_ == EGL_NO_SURFACE)
        throw std::logic_error("Only the host can bind a borrowed context");
      checked(eglBindAPI(EGL_OPENGL_ES_API), "bind GLES");
      if (!eglMakeCurrent(bound_, c.surface_, c.surface_, c.context_)) {
        auto error = eglGetError();
        eglBindAPI(api_);
        throw std::runtime_error("eglMakeCurrent failed: " +
                                 std::to_string(error));
      }
    }
    Binding(const Binding &) = delete;
    Binding &operator=(const Binding &) = delete;
    ~Binding() {
      if (api_ != EGL_OPENGL_ES_API)
        eglMakeCurrent(bound_, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
      eglBindAPI(api_);
      eglMakeCurrent(previous_ == EGL_NO_DISPLAY ? bound_ : previous_, draw_,
                     read_, ctx_);
    }
  };
  [[nodiscard]] Binding bind() const { return Binding(*this); }
  // One-way handoff. Producer must not write again until a reverse handoff.
  class Handoff {
    std::shared_ptr<Group> group_;
    GLsync fence_ = nullptr;
    GLuint texture_;

  public:
    Handoff(const Context &src, GLuint texture)
        : group_(src.group_), texture_(texture) {
      if (!src.current() || !glIsTexture(texture))
        throw std::invalid_argument("Invalid producer texture");
      fence_ = glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE, 0);
      if (!fence_)
        throw std::runtime_error("glFenceSync failed");
      glFlush();
    }
    Handoff(const Handoff &) = delete;
    Handoff &operator=(const Handoff &) = delete;
    // Destroy an unconsumed handoff with a context in the same group current.
    ~Handoff() {
      if (fence_)
        glDeleteSync(fence_);
    }
    GLuint acquire(const Context &dst) {
      if (!fence_ || !dst.current() || group_ != dst.group_)
        throw std::logic_error("Stale or unrelated handoff");
      glWaitSync(fence_, 0, GL_TIMEOUT_IGNORED);
      gl_checked("wait on producer");
      glDeleteSync(fence_);
      fence_ = nullptr;
      return texture_;
    }
  };
};

class Program {
  GLuint id_ = 0;
  static GLuint compile(GLenum kind, const char *source) {
    if (!source)
      throw std::invalid_argument("Missing shader");
    GLuint shader = glCreateShader(kind);
    if (!shader)
      throw std::runtime_error("Cannot allocate shader");
    glShaderSource(shader, 1, &source, nullptr);
    glCompileShader(shader);
    GLint ok = 0;
    glGetShaderiv(shader, GL_COMPILE_STATUS, &ok);
    if (!ok) {
      char log[2048] = {};
      glGetShaderInfoLog(shader, sizeof(log), nullptr, log);
      glDeleteShader(shader);
      throw std::runtime_error(log);
    }
    return shader;
  }

public:
  Program(const char *vertex, const char *fragment) {
    id_ = glCreateProgram();
    if (!id_)
      throw std::runtime_error("Cannot allocate program");
    try {
      for (auto kind : {GL_VERTEX_SHADER, GL_FRAGMENT_SHADER}) {
        auto s = compile(kind, kind == GL_VERTEX_SHADER ? vertex : fragment);
        glAttachShader(id_, s);
        glDeleteShader(s);
      }
      glLinkProgram(id_);
      GLint ok = 0;
      glGetProgramiv(id_, GL_LINK_STATUS, &ok);
      if (!ok) {
        char log[2048] = {};
        glGetProgramInfoLog(id_, sizeof(log), nullptr, log);
        throw std::runtime_error(log);
      }
    } catch (...) {
      glDeleteProgram(id_);
      throw;
    }
  }
  Program(const Program &) = delete;
  Program &operator=(const Program &) = delete;
  ~Program() { glDeleteProgram(id_); }
  GLuint id() const { return id_; }
};

struct RgbaFrame {
  const uint8_t *data;
  size_t bytes, stride;
  int width, height;
  uint64_t timestamp_us, generation;
};
namespace detail {
struct Transfer {
  GLenum binding, alignment, row, x, y, buffer;
  GLint oldBuffer, oldAlignment, oldRow, oldX, oldY;
  explicit Transfer(bool pack)
      : binding(pack ? GL_PIXEL_PACK_BUFFER_BINDING
                     : GL_PIXEL_UNPACK_BUFFER_BINDING),
        alignment(pack ? GL_PACK_ALIGNMENT : GL_UNPACK_ALIGNMENT),
        row(pack ? GL_PACK_ROW_LENGTH : GL_UNPACK_ROW_LENGTH),
        x(pack ? GL_PACK_SKIP_PIXELS : GL_UNPACK_SKIP_PIXELS),
        y(pack ? GL_PACK_SKIP_ROWS : GL_UNPACK_SKIP_ROWS),
        buffer(pack ? GL_PIXEL_PACK_BUFFER : GL_PIXEL_UNPACK_BUFFER) {
    glGetIntegerv(binding, &oldBuffer);
    glGetIntegerv(alignment, &oldAlignment);
    glGetIntegerv(row, &oldRow);
    glGetIntegerv(x, &oldX);
    glGetIntegerv(y, &oldY);
    glBindBuffer(buffer, 0);
    glPixelStorei(alignment, 1);
    glPixelStorei(row, 0);
    glPixelStorei(x, 0);
    glPixelStorei(y, 0);
  }
  ~Transfer() {
    glPixelStorei(alignment, oldAlignment);
    glPixelStorei(row, oldRow);
    glPixelStorei(x, oldX);
    glPixelStorei(y, oldY);
    glBindBuffer(buffer, oldBuffer);
  }
};
} // namespace detail
class VideoTexture {
  GLuint texture_ = 0;
  int width_ = 0, height_ = 0;
  uint64_t pts_ = 0, generation_ = 0;

public:
  VideoTexture() = default;
  VideoTexture(const VideoTexture &) = delete;
  VideoTexture &operator=(const VideoTexture &) = delete;
  ~VideoTexture() {
    if (texture_)
      glDeleteTextures(1, &texture_);
  }
  GLuint id() const { return texture_; }
  uint64_t timestamp_us() const { return pts_; }
  uint64_t generation() const { return generation_; }
  bool upload(const ShinkiBgraView &f, uint64_t expectedGeneration) {
    if (f.width > INT32_MAX || f.height > INT32_MAX ||
        uint64_t(f.width) * 4 > SIZE_MAX)
      throw std::invalid_argument("Invalid BGRA extent");
    return transfer({f.data, f.len, size_t(f.width) * 4, int(f.width),
                     int(f.height), f.pts_us, f.generation},
                    expectedGeneration, true);
  }
  bool upload(const RgbaFrame &f, uint64_t expectedGeneration) {
    return transfer(f, expectedGeneration, false);
  }

private:
  bool transfer(const RgbaFrame &f, uint64_t expectedGeneration, bool bgra) {
    if (f.generation != expectedGeneration)
      return false;
    if (!f.data || f.width <= 0 || f.height <= 0 || f.stride % 4 ||
        f.stride / 4 < size_t(f.width) || f.stride / 4 > INT32_MAX ||
        f.bytes < size_t(f.width) * 4 ||
        size_t(f.height - 1) > (f.bytes - size_t(f.width) * 4) / f.stride)
      throw std::invalid_argument("Invalid RGBA frame");
    detail::Transfer restore(false);
    GLint old;
    glGetIntegerv(GL_TEXTURE_BINDING_2D, &old);
    if (!texture_)
      glGenTextures(1, &texture_);
    if (!texture_)
      throw std::runtime_error("Texture allocation failed");
    glBindTexture(GL_TEXTURE_2D, texture_);
    glPixelStorei(GL_UNPACK_ROW_LENGTH, GLint(f.stride / 4));
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_SWIZZLE_R,
                    bgra ? GL_BLUE : GL_RED);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_SWIZZLE_B,
                    bgra ? GL_RED : GL_BLUE);
    if (width_ != f.width || height_ != f.height) {
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
      glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
      glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA8, f.width, f.height, 0, GL_RGBA,
                   GL_UNSIGNED_BYTE, f.data);
    } else
      glTexSubImage2D(GL_TEXTURE_2D, 0, 0, 0, f.width, f.height, GL_RGBA,
                      GL_UNSIGNED_BYTE, f.data);
    glBindTexture(GL_TEXTURE_2D, old);
    gl_checked("video upload");
    width_ = f.width;
    height_ = f.height;
    pts_ = f.timestamp_us;
    generation_ = f.generation;
    return true;
  }
};

// Read the currently selected framebuffer. Immutable leases may outlive this
// object.
template <size_t Slots = 3> class Capture {
  using Pool = CpuFramePool<Slots>;
  typename Pool::Handle pool_ = Pool::create();

public:
  ShinkiEmuStatus read(int width, int height, ShinkiEmuFrameIdentity identity,
                       uint64_t ns, ShinkiEmuFrameSurface &out) {
    out = {};
    if (width <= 0 || height <= 0 ||
        uint64_t(width) * height > ShinkiEmuMAX_FRAME_BYTES / 4)
      return ShinkiEmuINVALID_ARGUMENT;
    auto s = pool_->writable(nullptr);
    if (!s)
      return ShinkiEmuCAPACITY;
    size_t stride = size_t(width) * 4, n = stride * height;
    if (s->capacity < n) {
      s->pixels = std::make_unique<uint8_t[]>(n);
      s->capacity = n;
    }
    detail::Transfer transfer(true);
    auto p = s->pixels.get();
    glReadPixels(0, 0, width, height, GL_RGBA, GL_UNSIGNED_BYTE, p);
    if (glGetError() != GL_NO_ERROR)
      return ShinkiEmuCORE_ERROR;
    for (int i = 0; i < height / 2; i++)
      std::swap_ranges(p + i * stride, p + (i + 1) * stride,
                       p + (height - 1 - i) * stride);
    s->length = n;
    ShinkiEmuExtent extent{uint32_t(width), uint32_t(height)};
    s->info = {ShinkiEmuSURFACE_CPU,
               ShinkiEmuPIXEL_RGBA8,
               ShinkiEmuCOLOR_SRGB,
               ShinkiEmuALPHA_IGNORED,
               ShinkiEmuROWS_TOP_DOWN,
               extent,
               extent,
               stride};
    s->identity = identity;
    s->timestamp = ns;
    out = {ShinkiEmuFRAME_READY, 0, identity, ns, s->info, Pool::borrow(*s)};
    return ShinkiEmuOK;
  }
};
} // namespace shinki::gles
