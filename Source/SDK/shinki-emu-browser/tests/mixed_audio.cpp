#include "../mixed_audio.h"
#include <cassert>

int main() {
  browser_host::MixedAudio output;
  ShinkiEmuOpenRequest request{};
  assert(!output.bind(request));
  ShinkiEmuAudioProgressV1 clock{};
  ShinkiEmuAudioOutputV1 table{{sizeof(table), 1}, &clock,
    [](void *p, const float *samples, size_t n) {
      assert(n && samples[0] == .25f && samples[2*n-1] == -.5f);
      static_cast<ShinkiEmuAudioProgressV1 *>(p)->accepted_frames += n;
      return 0;
    },
    [](void *) { return 0; },
    [](void *p, ShinkiEmuAudioProgressV1 *out) {
      *out = *static_cast<ShinkiEmuAudioProgressV1 *>(p);
      return 0;
    }, [](void *) {}};
  const char key[] = "shinki.emu.audio_output";
  ShinkiEmuServiceEntry entry{{reinterpret_cast<const uint8_t *>(key),sizeof(key)-1},
                              1,sizeof(table),&table};
  request.services = &entry;
  request.service_count = 1;
  --entry.size;
  assert(!output.bind(request));
  ++entry.size;
  assert(output.bind(request));
  table = {};
  int calls = 0;
  auto mix = [&](float *samples, size_t n) {
    ++calls;
    for (size_t i=0;i<n;i++) { samples[2*i]=.25f; samples[2*i+1]=-.5f; }
    return true;
  };
  assert(output.pump(mix)==0 && clock.accepted_frames==4800);
  assert(output.pump(mix)==0 && calls==1);
  clock.played_frames = 800;
  assert(output.pump(mix)==0 && clock.accepted_frames==5600 && calls==2);
  clock.played_frames = 5601;
  assert(output.pump(mix)==ShinkiEmuCORE_ERROR && calls==2);
}
