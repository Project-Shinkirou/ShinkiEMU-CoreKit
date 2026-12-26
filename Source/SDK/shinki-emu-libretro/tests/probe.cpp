#include <shinki_emu.h>
#include <atomic>
#include <cassert>
#include <dlfcn.h>
#include <unistd.h>

static std::atomic<bool> entered, cancelled;
static bool fail, drain;
static std::atomic<bool> flushed;
int main(int argc, char **argv) {
  assert(argc == 2);
  auto mod = dlopen(argv[1], RTLD_NOW);
  assert(mod);
  auto query = (ShinkiEmuQuery)dlsym(mod, "shinki_emu_query");
  const ShinkiEmuCoreApi *api = nullptr;
  assert(query && query(3, &api) && !api);
  assert(!query(4, &api) && api->layout == ShinkiEmuCORE_LAYOUT);
  ShinkiEmuDescriptor descriptor{};
  assert(!api->describe(&descriptor, nullptr));
  const char output[] = "shinki.emu.caption_output";
  ShinkiEmuBytes captions{(const uint8_t *)output, sizeof(output) - 1};
  // The fixture has no capture callbacks even when the host offers captions.
  assert(descriptor.behavior(captions, 1) == ShinkiEmuUNSUPPORTED);
  const char key[] = "shinki.emu.audio_output";
  ShinkiEmuBytes name{(const uint8_t *)key, sizeof(key)-1};
  const void *marker = nullptr;
  assert(!api->extension(name, 1, &marker) && marker);
  ShinkiEmuAudioOutputV1 audio{{sizeof(audio), 1}, nullptr,
    [](void *, const float *pcm, size_t frames) {
      assert(frames == 800);
      for (size_t i = 0; i < frames; ++i)
        assert(pcm[2*i] == .5f && pcm[2*i+1] == -.25f);
      entered = true;
      if (drain) return 0;
      if (fail) return 6;
      while (!cancelled) usleep(1000);
      return 5;
    },
    [](void *) { flushed = true; return 0; },
    [](void *, ShinkiEmuAudioProgressV1 *) { return 1; },
    [](void *) { assert(!cancelled.exchange(true)); }};
  ShinkiEmuOpenRequest r{};
  ShinkiEmuOpenResult out{};
  r.header = {sizeof(r), 4};
  r.session_epoch = 1;
  assert(api->open(&r, &out, nullptr) == ShinkiEmuINCOMPATIBLE);
  ShinkiEmuServiceEntry entry{name, 1, sizeof(audio)-1, &audio};
  r.services = &entry;
  r.service_count = 1;
  assert(api->open(&r, &out, nullptr) == ShinkiEmuINVALID_ARGUMENT);
  entry.size = sizeof(audio);
  assert(api->open(&r, &out, nullptr) == ShinkiEmuINVALID_ARGUMENT);
  audio.context = &entered;
  for (int pass = 0; pass < 4; ++pass) {
    entered = cancelled = false;
    drain = pass == 3;
    fail = pass == 2;
    ++r.session_epoch;
    assert(!api->open(&r, &out, nullptr));
    while (!entered) usleep(1000);
    ShinkiEmuSessionState state{};
    if (fail) {
      int rc;
      while (!(rc = api->state(out.session, &state, nullptr))) usleep(1000);
      assert(rc == ShinkiEmuCORE_ERROR);
    } else {
      assert(!api->state(out.session, &state, nullptr));
    }
    if (drain) {
      const char pause[] = "shinki.emu.session_pause";
      const void *table = nullptr;
      assert(!api->extension({(const uint8_t *)pause, sizeof(pause)-1}, 1, &table));
      auto control = static_cast<const ShinkiEmuSessionPauseV1 *>(table);
      assert(!control->set_paused(out.session, 1, nullptr));
      while (!flushed) usleep(1000);
    }
    if (!pass) api->cancel(out.session);
    assert(!api->close(out.session, nullptr) && cancelled);
  }
  dlclose(mod);
}
