#include "bridge.hpp"
#include <cassert>
#include <cstdio>
#include <cstring>
#include <windows.h>
int main(int argc, char **argv) {
  assert(argc == 3 || argc == 4);
  auto mod = LoadLibraryA(argv[1]);
  assert(mod);
  auto query = (ShinkiEmuQuery)GetProcAddress(mod, "shinki_emu_query");
  assert(query);
  const ShinkiEmuCoreApi *api = nullptr;
  assert(query(3, &api) == 1 && !api);
  assert(!query(4, &api) && api->header.version == 4);
  ShinkiEmuError error{};
  assert(api->layout == ShinkiEmuCORE_LAYOUT);
  auto lookup = [api](const char *name) {
    const void *result = nullptr;
    assert(!api->extension({(const uint8_t*)name, strlen(name)}, 1, &result));
    return result;
  };
  const auto *detect = static_cast<const ShinkiEmuProbeV1*>(lookup("shinki.emu.probe"));
  const auto *videoOut = static_cast<const ShinkiEmuCpuFrameV1*>(lookup("shinki.emu.cpu_frame"));
  const auto *actions = static_cast<const ShinkiEmuSessionControlV1*>(lookup("shinki.emu.session_control"));
  for (int pass = 1; pass <= 2; pass++) {

    struct Stats {
      unsigned preview=0, committed=0;
    } stats;
    CaptionV1 service{&stats,
      [](void *p, uint64_t, uint64_t, uint64_t, ShinkiEmuBytes src, ShinkiEmuBytes t) {
        assert(t.len==0);
        if(src.len) ++static_cast<Stats*>(p)->committed;
      },
      [](void *p, uint64_t, uint64_t, uint64_t, ShinkiEmuBytes, ShinkiEmuBytes) {
        ++static_cast<Stats*>(p)->preview;
      }};
    ShinkiEmuServiceEntry entries[] = {
      {{(const uint8_t *)"shinki.emu.caption", 18},1,sizeof(service), &service}};
    ShinkiEmuOpenRequest r{};
    r.header = {sizeof(r), 4};
    r.session_epoch = pass;
    r.game_path = {(const uint8_t *)argv[2], strlen(argv[2])};
    r.services = entries;
    r.service_count = 1;
    ShinkiEmuOpenResult out{};
    ShinkiEmuProbeResult p{};
    assert(!detect->probe(r.game_path, &p, &error));
    assert(!api->open(&r, &out, &error));
    Sleep(4500);
    ShinkiEmuFrameSurface f{};
    assert(!videoOut->frame(out.session, {}, &f, &error));
    assert(f.state == 1);
    printf("pass %d: %u x %u generation %llu\n", pass, f.info.raster.width,
           f.info.raster.height, (unsigned long long)f.identity.generation);
    if (argc == 4) {
      const void *raw = nullptr;
      const char *name = "shinki.emu.session_pause";
      assert(!api->extension({(const uint8_t *)name, strlen(name)}, 1, &raw));
      auto pause = (const ShinkiEmuSessionPauseV1 *)raw;
      assert(!pause->set_paused(out.session, 1, &error));
      Sleep(100);
      ShinkiEmuSessionState state{};
      assert(!api->state(out.session, &state, &error) && state.state == 2);
      for (auto id : {4098, 4096, 4097, 4099}) {
        int rc = actions->control(out.session, id, &error);
        printf("control %d status %d\n", id, rc);
        fflush(stdout);
        assert(!rc);
      }
      assert(!pause->set_paused(out.session, 0, &error));
      Sleep(600);
    }
    f.cpu.release(f.cpu.owner);
    api->cancel(out.session);
    assert(!api->close(out.session, &error));
    if (argc == 4)
      assert(stats.committed > 0 && stats.preview > 0);
    printf("previews %u commits %u\n", stats.preview, stats.committed);
  }
}
