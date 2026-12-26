#include "../session.cpp"
#include <cassert>
#include <string_view>

static_assert(ShinkiEmuCORE_LAYOUT == 0x53484b4900040002ULL);
static ShinkiEmuCoreApi core{};
static int opens, closes, releases, inputs, lookups;
static bool initialized;
static bool withOwner, failCreate, failOpen, failDestroy, ownerAlive;
static int destroyed;
static ShinkiEmuModuleOwnerApi ownerTable{{sizeof(ownerTable), 1},
    [](void **out, ShinkiEmuError *) {
      assert(!ownerAlive);
      ownerAlive = true;
      *out = &ownerAlive;
      return failCreate ? 6 : 0;
    },
    [](void *value, ShinkiEmuError *) {
      assert(value == &ownerAlive && ownerAlive && opens == closes);
      ownerAlive = false;
      ++destroyed;
      return failDestroy ? 6 : 0;
    }};
static ShinkiEmuDiagnosticsSinkV1 diagnostics{{sizeof(diagnostics), 1},
    [](const ShinkiEmuDiagnostics *log, ShinkiEmuError *) {
      assert(log && log->emit && log->flush);
      initialized = true;
      return 0;
    }};
static bool truncated, withPause = true;
static uint8_t pixel[4]{};
static ShinkiEmuCooperativePumpV1 clockTable{{sizeof(clockTable), 1},
    [](void *, uint64_t now, ShinkiEmuFrameIdentity *, ShinkiEmuError *) {
      assert(now == 1250000);
      return 0;
    }};
static ShinkiEmuCpuFrameV1 cpu{{sizeof(cpu), 1},
    [](void *, ShinkiEmuFrameIdentity previous, ShinkiEmuFrameSurface *out, ShinkiEmuError *) {
      assert(previous.generation == unsigned(releases));
      out->state = ShinkiEmuFRAME_READY;
      out->identity.generation = previous.generation + 1;
      out->info.raster = {1, 1};
      out->info.pixel_format = ShinkiEmuPIXEL_RGBA8;
      out->info.stride = 4;
      out->cpu = {{pixel, truncated ? 3u : 4u}, pixel, [](void *p) {
        assert(p == pixel);
        ++releases;
      }};
      return 0;
    }};
static ShinkiEmuSessionPauseV1 pauseTable{{sizeof(pauseTable), 1},
    [](void *, uint32_t mask, ShinkiEmuError *) { return mask <= 1 ? 0 : 1; }};

extern "C" int shinki_emu_query(uint32_t version, const ShinkiEmuCoreApi **out) {
  assert(version == 4);
  *out = &core;
  return 0;
}

int main() {
  core.header = {sizeof(core), 4};
  core.layout = ShinkiEmuCORE_LAYOUT;
  core.describe = [](ShinkiEmuDescriptor *d, ShinkiEmuError *) {
    assert(initialized);
    initialized = false;
    d->header = {sizeof(*d), 4};
    d->behavior = shinki_cpu_behavior;
    return 0;
  };
  core.extension = [](ShinkiEmuBytes key, uint32_t v, const void **out) {
    ++lookups;
    assert(v == 1);
    std::string_view name(reinterpret_cast<const char *>(key.data), key.len);
    *out = nullptr;
    if (name == "shinki.emu.cooperative_pump") *out = &clockTable;
    if (name == "shinki.emu.diagnostics") *out = &diagnostics;
    if (withOwner && name == "shinki.module_owner") *out = &ownerTable;
    if (name == "shinki.emu.cpu_frame") *out = &cpu;
    if (withPause && name == "shinki.emu.session_pause") *out = &pauseTable;
    return *out ? 0 : 1;
  };
  core.open = [](const ShinkiEmuOpenRequest *req, ShinkiEmuOpenResult *out, ShinkiEmuError *) {
    assert(req->header.version == 4 && req->session_epoch);
    assert(req->module_owner == (withOwner ? &ownerAlive : nullptr));
    if (failOpen) return 3;
    ++opens;
    out->session = &core;
    return 0;
  };
  core.input = [](void *, const ShinkiEmuInputEvent *event, size_t count, ShinkiEmuError *) {
    assert(count == 1 && event->displayed.generation == 1);
    ++inputs;
    return 0;
  };
  core.close = [](void *, ShinkiEmuError *) { ++closes; return 0; };

  core.header.version = 3;
  assert(start() != 0);
  core.header.version = 4;
  core.header.size--;
  assert(start() != 0);
  core.header.size++;
  core.layout--;
  assert(start() != 0 && lookups == 0);
  core.layout++;
  clockTable.header.version = 2;
  assert(start() != 0);
  clockTable.header.version = 1;
  cpu.header.size--;
  assert(start() != 0 && opens == 0);
  cpu.header.size++;
  assert(start() == 0 && sessionHandle() == &core);
  assert(start() != 0 && opens == 1);
  assert(step(1.25) == pixel && width() == 1 && height() == 1);
  const int atOpen = lookups;
  sendKey(8, 0, 0, 0);
  assert(lookups == atOpen);
  sendKey(1, 0, 0, 0);
  assert(setPaused(1) == 0 && setPaused(0) == 0);
  truncated = true;
  assert(!step(1.25) && statusCode() != 0 && releases == 1);
  finish();
  finish();
  sendKey(1, 0, 0, 0);
  assert(inputs == 1 && releases == 2 && closes == 1 && !sessionHandle());
  withPause = false;
  assert(start() == 0 && setPaused(1) == ShinkiEmuUNSUPPORTED);
  finish();
  assert(closes == 2 && releases == 2);
  withOwner = true;
  ownerTable.header.size--;
  assert(start() != 0 && !ownerAlive && destroyed == 0);
  ownerTable.header.size++;
  failCreate = true;
  assert(start() == 6 && !ownerAlive && destroyed == 1);
  failCreate = false;
  failOpen = true;
  failDestroy = true;
  assert(start() == 3 && !ownerAlive && destroyed == 2);
  failOpen = false;
  assert(start() == 0 && ownerAlive);
  finish();
  assert(statusCode() == 6 && !ownerAlive && destroyed == 3);
  finish();
  assert(destroyed == 3);
  failDestroy = false;
  assert(start() == 0 && ownerAlive);
  finish();
  assert(statusCode() == 0 && destroyed == 4 && closes == 4);
}
