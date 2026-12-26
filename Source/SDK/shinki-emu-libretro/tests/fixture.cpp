#include "../bridge.hpp"
const RetroProducer producer{"test", "test", "Test", "Test", "test",
  [](const std::string &, RetroGame *, bool) { return true; }, nullptr, nullptr};

// Cover text hooks, snapshot-only adapters and cores without either source.
constexpr bool has_captions(bool hook, bool flush) {
  RetroProducer p{};
  if (hook) p.hook = [](void (*)(const char *)) {};
  if (flush) p.flush = [] {};
  return p.offers_captions();
}
static_assert(!has_captions(false, false));
static_assert(has_captions(false, true));
static_assert(has_captions(true, false));
static_assert(has_captions(true, true));

static retro_audio_sample_batch_t emit;
void retro_set_audio_sample_batch(retro_audio_sample_batch_t fn) { emit = fn; }
void retro_set_environment(retro_environment_t) {}
void retro_set_video_refresh(retro_video_refresh_t) {}
void retro_set_audio_sample(retro_audio_sample_t) {}
void retro_set_input_poll(retro_input_poll_t) {}
void retro_set_input_state(retro_input_state_t) {}
void retro_init() {}
void retro_deinit() {}
void retro_reset() {}
void retro_get_system_info(retro_system_info *) {}
void retro_get_system_av_info(retro_system_av_info *out) {
  out->timing = {60, 44100};
}
unsigned retro_api_version() { return 1; }
bool retro_load_game(const retro_game_info *) { return true; }
void retro_unload_game() {}
void *retro_get_memory_data(unsigned) { return nullptr; }
size_t retro_get_memory_size(unsigned) { return 0; }
size_t retro_serialize_size() { return 0; }
bool retro_serialize(void *, size_t) { return false; }
bool retro_unserialize(const void *, size_t) { return false; }
void retro_run() {
  int16_t pcm[735 * 2];
  for (int i = 0; i < 735; ++i) {
    pcm[2*i] = 16384;
    pcm[2*i+1] = -8192;
  }
  emit(pcm, 735);
}
