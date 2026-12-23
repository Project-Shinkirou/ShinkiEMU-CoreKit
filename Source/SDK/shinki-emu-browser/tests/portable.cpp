#include <shinki_emu.h>
#include <emscripten.h>
#include <cassert>
#include <cstring>
#include <string_view>

static bool filesOnly;
extern "C" EMSCRIPTEN_KEEPALIVE void useFilesOnly() { filesOnly = true; }
static ShinkiEmuFileTreeV1 tree;
static ShinkiEmuFileCommitV1 commit;
static ShinkiEmuAudioOutputV1 audio;
static ShinkiEmuHostServices host;
static ShinkiEmuBytes bytes(const char *s) {
  return {reinterpret_cast<const uint8_t *>(s), strlen(s)};
}
extern "C" EMSCRIPTEN_KEEPALIVE int replaceSave(unsigned id, unsigned size) {
  if (!commit.submit) return ShinkiEmuUNSUPPORTED;
  uint8_t data[]{9, 10};
  assert(size <= sizeof(data));
  return commit.submit(commit.context, id, bytes("save/b"), {data, size});
}
extern "C" EMSCRIPTEN_KEEPALIVE int pollSave(unsigned id) {
  return commit.poll(commit.context, id);
}
extern "C" EMSCRIPTEN_KEEPALIVE int cancelSave(unsigned id) {
  return commit.cancel(commit.context, id);
}
extern "C" EMSCRIPTEN_KEEPALIVE int readSave() {
  uint8_t data[2]{};
  size_t size;
  if (tree.read_at(tree.context, bytes("save/b"), 0, data, sizeof(data), &size)) return -1;
  if (size == 2) assert(data[0] == 9 && data[1] == 10);
  return int(size);
}
static uint8_t rgba[]{12, 34, 56, 255};
static ShinkiEmuCpuFrameV1 cpu{{sizeof(cpu), 1},
    [](void *, ShinkiEmuFrameIdentity, ShinkiEmuFrameSurface *f, ShinkiEmuError *) {
      f->state = ShinkiEmuFRAME_READY;
      f->info.raster = {1, 1};
      f->info.pixel_format = ShinkiEmuPIXEL_RGBA8;
      f->info.stride = 4;
      f->cpu = {{rgba, 4}, rgba, [](void *) {}};
      return 0;
    }};
static ShinkiEmuCooperativePumpV1 pump{{sizeof(pump), 1},
    [](void *, uint64_t, ShinkiEmuFrameIdentity *, ShinkiEmuError *) { return 0; }};
static ShinkiEmuHeader marker{sizeof(marker), 1};

extern "C" EMSCRIPTEN_KEEPALIVE int played() {
  ShinkiEmuAudioProgressV1 p{};
  assert(!audio.progress(audio.context, &p) && p.accepted_frames == 2);
  return int(p.played_frames);
}
extern "C" int shinki_emu_query(uint32_t version, const ShinkiEmuCoreApi **out) {
  static ShinkiEmuCoreApi core{};
  core.header = {sizeof(core), version};
  core.layout = ShinkiEmuCORE_LAYOUT;
  core.describe = [](ShinkiEmuDescriptor *d, ShinkiEmuError *) {
    d->header = {sizeof(*d), 4};
    d->behavior = shinki_cpu_behavior;
    return 0;
  };
  core.extension = [](ShinkiEmuBytes key, uint32_t, const void **p) {
    std::string_view k(reinterpret_cast<const char *>(key.data), key.len);
    *p = nullptr;
    if (k == "shinki.emu.cooperative_pump") *p = &pump;
    if (k == "shinki.emu.cpu_frame") *p = &cpu;
    if (k == "shinki.emu.audio_output") *p = &marker;
    return *p ? 0 : ShinkiEmuUNSUPPORTED;
  };
  core.state = [](void *, ShinkiEmuSessionState *, ShinkiEmuError *) { return ShinkiEmuUNSUPPORTED; };
  core.cancel = [](void *) {};
  core.input = [](void *, const ShinkiEmuInputEvent *, size_t, ShinkiEmuError *) { return 0; };
  core.open = [](const ShinkiEmuOpenRequest *req, ShinkiEmuOpenResult *r, ShinkiEmuError *) {
    tree = {};
    commit = {};
    audio = {};
    host = req->host;
    for (size_t i = 0; i < req->service_count; ++i) {
      auto e = req->services[i];
      std::string_view k(reinterpret_cast<const char *>(e.name.data), e.name.len);
      if (k == "shinki.emu.file_commit") {
        assert(e.size == sizeof(commit) && e.version == 1);
        commit = *static_cast<const ShinkiEmuFileCommitV1 *>(e.table);
      }
      if (k == "shinki.emu.file_tree") tree = *static_cast<const ShinkiEmuFileTreeV1 *>(e.table);
      if (k == "shinki.emu.audio_output") audio = *static_cast<const ShinkiEmuAudioOutputV1 *>(e.table);
    }
    assert(tree.context && tree.header.version == 1);
    if (filesOnly) assert(!audio.context);
    else assert(audio.context && audio.header.version == 1);
    void *ctx = tree.context;
    uint8_t buf[32]{};
    size_t n;
    uint64_t size;
    uint32_t kind;
    assert(tree.entry(ctx, {}, 0, nullptr, 0, &n, &size, &kind) == ShinkiEmuCAPACITY && n == 4);
    assert(!tree.entry(ctx, {}, 0, buf, sizeof(buf), &n, &size, &kind) && kind == 2);
    assert(!tree.read_at(ctx, bytes("data/a"), 1, buf, sizeof(buf), &n) && n == 2 && buf[0] == 8);
    assert(tree.write(ctx, bytes("data/a"), {}) == ShinkiEmuUNSUPPORTED);
    assert(tree.write(ctx, bytes("save/../a"), {}) == ShinkiEmuINVALID_ARGUMENT);
    assert(!tree.read_at(ctx, bytes("save/a"), 0, buf, sizeof(buf), &n) && n == 1 && buf[0] == 7);
    assert(!tree.write(ctx, bytes("save/a"), bytes("xy")));
    assert(!tree.read_at(ctx, bytes("save/a"), 1, buf, 1, &n) && buf[0] == 'y');
    assert(!tree.remove(ctx, bytes("save/a")));
    assert(tree.read_at(ctx, bytes("save/a"), 0, buf, 1, &n) == ShinkiEmuNO_MATCH);
    float samples[]{.5f, -.5f, .25f, -.25f};
    assert(!host.cancellation.is_cancelled(host.cancellation.context, req->session_epoch));
    if (!filesOnly) {
      assert(!audio.write(audio.context, samples, 2));
      assert(!audio.flush(audio.context) && played() == 0);
    }
    r->session = &core;
    return 0;
  };
  core.close = [](void *, ShinkiEmuError *) {
    assert(host.cancellation.is_cancelled(host.cancellation.context, 0));
    if (!filesOnly) {
      audio.cancel(audio.context);
      assert(audio.flush(audio.context) == ShinkiEmuCANCELLED);
    }
    if (!commit.submit) assert(!tree.write(tree.context, bytes("save/a"), {}));
    return tree.flush(tree.context);
  };
  *out = &core;
  return 0;
}
