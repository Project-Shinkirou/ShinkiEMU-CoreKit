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
  ShinkiEmuDiagnostics diag{};
  diag.header = {sizeof(diag), 4};
  assert(!api->initialize(&diag, &error));
  for (int pass = 1; pass <= 2; pass++) {

    struct Stats {
      int submit = 0, preview = 0, ack = 0, translated = 0, cancel = 0;
      uint64_t pending = 0;
      bool polled = false;
    } stats;
    ShinkiEmuAsyncTextServiceV1 translator{
        1,
        sizeof(translator),
        &stats,
        [](void *p, const ShinkiEmuTextRequest *r, ShinkiEmuError *) {
          auto &s = *(Stats *)p;
          assert(!s.pending && r->item_count == 1);
          s.pending = r->request_id;
          s.polled = false;
          ++s.submit;
          return 0;
        },
        [](void *p, uint64_t, uint64_t, uint64_t id, ShinkiEmuTextResult *out,
           ShinkiEmuError *) {
          auto &s = *(Stats *)p;
          assert(s.pending == id);
          if (!s.polled) {
            s.polled = true;
            return 10;
          }
          out->byte_count = 9000;
          out->item_count = 1;
          if (out->byte_capacity < 9000)
            return 4;
          memset(out->bytes, 'T', 9000);
          out->items[0] = {id, 0, 9000};
          return 0;
        },
        [](void *p, uint64_t, uint64_t, uint64_t id) {
          auto &s = *(Stats *)p;
          assert(s.pending == id);
          s.pending = 0;
          ++s.cancel;
          return 0;
        },
        [](void *p, uint64_t, uint64_t, uint64_t id) {
          auto &s = *(Stats *)p;
          assert(s.pending == id);
          s.pending = 0;
          ++s.ack;
          return 0;
        },
        [](void *, uint64_t, uint64_t) {}};

    CaptionV1 service{&stats,
                      [](void *p, uint64_t, uint64_t, uint64_t, ShinkiEmuBytes,
                         ShinkiEmuBytes t) {
                        if (t.len) {
                          assert(t.len == 9000 && t.data[8999] == 'T');
                          ++((Stats *)p)->translated;
                        }
                      },
                      [](void *p, uint64_t, uint64_t, uint64_t, ShinkiEmuBytes,
                         ShinkiEmuBytes) { ++((Stats *)p)->preview; }};
    ShinkiEmuServiceEntry entries[] = {
        {{(const uint8_t *)"shinki.emu.caption", 18},
         1,
         sizeof(service),
         &service},
        {{(const uint8_t *)"shinki.emu.async_text", 21},
         1,
         sizeof(translator),
         &translator}};
    ShinkiEmuOpenRequest r{};
    r.header = {sizeof(r), 4};
    r.session_epoch = pass;
    r.game_path = {(const uint8_t *)argv[2], strlen(argv[2])};
    r.services = entries;
    r.service_count = 2;
    ShinkiEmuOpenResult out{};
    ShinkiEmuProbeResult p{};
    assert(!api->probe(r.game_path, &p, &error));
    assert(!api->open(&r, &out, &error));
    Sleep(4500);
    ShinkiEmuFrameSurface f{};
    assert(!api->frame(out.session, {}, &f, &error));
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
        int rc = api->control(out.session, id, &error);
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
    assert(stats.ack == stats.translated &&
           stats.ack + stats.cancel == stats.submit);
    if (argc == 4)
      assert(stats.translated > 0 && stats.preview > 0);
    printf("previews %d translations %d\n", stats.preview, stats.translated);
  }
}
