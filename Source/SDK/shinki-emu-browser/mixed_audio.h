// SPDX-License-Identifier: GPL-3.0-only
#pragma once
#include <shinki_emu.h>
#include <algorithm>
#include <array>
#include <cstring>
#include <cstdint>

namespace browser_host {
// One engine thread supplies the mixed PCM. Let the host's consumption
// acknowledgements pace the mixer, even when the VM ticks faster than audio.
class MixedAudio {
  ShinkiEmuAudioOutputV1 sink{};
  static constexpr size_t ahead = 4800;  // 100 ms at 48 kHz, below the 16k ring.
  std::array<float, ahead * 2> pcm{};
 public:
  bool bind(const ShinkiEmuOpenRequest &r) {
    constexpr char key[] = "shinki.emu.audio_output";
    sink = {};
    if (!r.services) return false;
    for (size_t i = 0; i < r.service_count; ++i) {
      const auto &entry = r.services[i];
      if (!entry.name.data || entry.name.len != sizeof(key) - 1 ||
          std::memcmp(entry.name.data, key, sizeof(key) - 1)) continue;
      if (sink.write || entry.version != 1 || !entry.table ||
          entry.size < sizeof(sink) || uintptr_t(entry.table) % alignof(ShinkiEmuAudioOutputV1))
        return false;
      const auto &table = *static_cast<const ShinkiEmuAudioOutputV1 *>(entry.table);
      if (table.header.size < sizeof(sink) || table.header.version != 1 ||
          !table.write || !table.flush || !table.progress || !table.cancel)
        return false;
      sink = table;
    }
    return sink.write != nullptr;
  }

  template<class Mix>
  ShinkiEmuStatus pump(Mix mix) {
    if (!sink.write) return ShinkiEmuUNSUPPORTED;
    ShinkiEmuAudioProgressV1 clock{};
    if (auto rc = sink.progress(sink.context, &clock)) return rc;
    if (clock.played_frames > clock.accepted_frames) return ShinkiEmuCORE_ERROR;
    const auto pending = clock.accepted_frames - clock.played_frames;
    if (pending >= ahead) return ShinkiEmuOK;
    const size_t frames = ahead - static_cast<size_t>(pending);
    if (!mix(pcm.data(), frames)) return ShinkiEmuCORE_ERROR;
    if (auto rc = sink.write(sink.context, pcm.data(), frames)) return rc;
    return sink.flush(sink.context);
  }
};
}  // namespace browser_host
