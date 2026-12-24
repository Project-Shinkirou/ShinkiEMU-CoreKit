// SPDX-License-Identifier: Apache-2.0
#include "shinki_gles.hpp"
#include <exception>
#include <iostream>
#include <thread>
using namespace shinki::gles;
#define REQUIRE(x)                                                             \
  do {                                                                         \
    if (!(x))                                                                  \
      throw std::runtime_error(#x);                                            \
  } while (0)
int graphics(EGLDisplay display) try {

  ShinkiEmuFrameSurface frame{};
  {
    Context src(display, 2, 2), dst(display, 2, 2, &src),
        foreign(display, 2, 2);
    auto bind = src.bind();
    std::cout << glGetString(GL_RENDERER) << " " << glGetString(GL_VERSION)
              << std::endl;
    VideoTexture video;
    uint8_t pixels[20] = {255, 0, 0, 255, 0,   255, 0,   255, 0,   0,
                          0,   0, 0, 0,   255, 255, 255, 255, 255, 255};
    RgbaFrame f{pixels, sizeof(pixels), 12, 2, 2, 40, 2};
    REQUIRE(!video.upload(f, 1));
    glPixelStorei(GL_UNPACK_ROW_LENGTH, 7);
    REQUIRE(video.upload(f, 2));
    GLint row = 0;
    glGetIntegerv(GL_UNPACK_ROW_LENGTH, &row);
    REQUIRE(row == 7);
    auto id = video.id();
    f.timestamp_us = 80;
    REQUIRE(video.upload(f, 2) && video.id() == id &&
            video.timestamp_us() == 80);
    f.bytes--;
    try {
      video.upload(f, 2);
      return 2;
    } catch (const std::invalid_argument &) {
    }
    Context::Handoff ticket(src, video.id());
    {
      auto active = foreign.bind();
      try {
        ticket.acquire(foreign);
        return 3;
      } catch (const std::logic_error &) {
      }
    }
    {
      auto active = dst.bind();
      auto tex = ticket.acquire(dst);
      try {
        ticket.acquire(dst);
        return 4;
      } catch (const std::logic_error &) {
      }
      GLuint target;
      glGenFramebuffers(1, &target);
      glBindFramebuffer(GL_FRAMEBUFFER, target);
      glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0,
                             GL_TEXTURE_2D, tex, 0);
      REQUIRE(glCheckFramebufferStatus(GL_FRAMEBUFFER) ==
              GL_FRAMEBUFFER_COMPLETE);
      Capture<1> capture;
      glPixelStorei(GL_PACK_SKIP_ROWS, 1);
      REQUIRE(capture.read(2, 2, {1, 1, 1}, 123, frame) == 0);
      glGetIntegerv(GL_PACK_SKIP_ROWS, &row);
      REQUIRE(row == 1);
      ShinkiEmuFrameSurface other{};
      REQUIRE(capture.read(2, 2, {1, 1, 2}, 456, other) == ShinkiEmuCAPACITY);
      glDeleteFramebuffers(1, &target);
    }
    REQUIRE(src.current());
    {
      auto parent = Context::borrow_current();
      Context worker(parent.display(), 2, 2, &parent);
      Context::Handoff exported(parent, id);
      std::exception_ptr failure;
      auto thread = std::thread([&] {
        try {
          auto binding = worker.bind();
          REQUIRE(exported.acquire(worker) == id && glIsTexture(id));
        } catch (...) {
          failure = std::current_exception();
        }
      });
      thread.join();
      if (failure)
        std::rethrow_exception(failure);
    }
    REQUIRE(src.current());
    {
      auto active = dst.bind();
      Context::Handoff back(dst, id);
      auto home = src.bind();
      REQUIRE(back.acquire(src) == id);
    }
    REQUIRE(src.current());
    try {
      Program p("bad shader", "bad shader");
      return 5;
    } catch (const std::runtime_error &) {
    }
  }
  REQUIRE(eglGetCurrentContext() == EGL_NO_CONTEXT);
  REQUIRE(frame.cpu.pixels.len == 16 && frame.cpu.pixels.data[2] == 255 &&
          frame.cpu.pixels.data[8] == 255);
  std::thread release([&] { frame.cpu.release(frame.cpu.owner); });
  release.join();

  std::cout << "PASS: padded RGBA, generation, shared texture, fence, capture "
               "and lease"
            << std::endl;
  return 0;
} catch (std::exception &e) {
  std::cerr << e.what() << std::endl;
  return 1;
}
