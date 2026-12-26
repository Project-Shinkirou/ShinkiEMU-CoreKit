#pragma once
// The Worker owns one session. Always use the current heap after Wasm growth.
namespace browser_host {
EM_JS(int, capabilities, (), {
  const s = Module.portable;
  return s ? 1 | (s.audio ? 2 : 0) | (s.commit ? 4 : 0) : 0;
});
EM_JS(int, fileOp, (const char *op, const uint8_t *path, size_t len, double index,
                   const uint8_t *data, size_t size, size_t *count, uint64_t *bytes,
                   uint32_t *kind), {
  return Module.portable.file(HEAPU8, UTF8ToString(op), path, len, index,
                              data, size, count, bytes, kind);
});
using Bytes = ShinkiEmuBytes;
inline int context;
inline const ShinkiEmuFileCommitV1 commit{
    {sizeof(commit), 1}, &context,
    [](void *, uint32_t id, Bytes p, Bytes src) {
      if (!id || (src.len && !src.data)) return ShinkiEmuINVALID_ARGUMENT;
      return fileOp("submit", p.data, p.len, id, src.data, src.len, nullptr, nullptr, nullptr);
    },
    [](void *, uint32_t id) {
      return fileOp("poll", nullptr, 0, id, nullptr, 0, nullptr, nullptr, nullptr);
    },
    [](void *, uint32_t id) {
      return fileOp("cancel", nullptr, 0, id, nullptr, 0, nullptr, nullptr, nullptr);
    }};
inline const ShinkiEmuFileTreeV1 files{
    {sizeof(files), 1}, &context,
    [](void *, Bytes p, uint32_t i, uint8_t *out, size_t cap, size_t *n, uint64_t *size, uint32_t *kind) {
      if (!n || !size || !kind || (cap && !out)) return ShinkiEmuINVALID_ARGUMENT;
      return fileOp("entry", p.data, p.len, i, out, cap, n, size, kind);
    },
    [](void *, Bytes p, uint64_t off, uint8_t *out, size_t cap, size_t *n) {
      if (!n || (cap && !out) || off > 9007199254740991ULL) return ShinkiEmuINVALID_ARGUMENT;
      return fileOp("read", p.data, p.len, double(off), out, cap, n, nullptr, nullptr);
    },
    [](void *, Bytes p, Bytes src) {
      if (src.len && !src.data) return ShinkiEmuINVALID_ARGUMENT;
      return fileOp("write", p.data, p.len, 0, src.data, src.len, nullptr, nullptr, nullptr);
    },
    [](void *, Bytes p) {
      return fileOp("remove", p.data, p.len, 0, nullptr, 0, nullptr, nullptr, nullptr);
    },
    [](void *, Bytes, Bytes) { return ShinkiEmuUNSUPPORTED; },
    [](void *, Bytes) { return ShinkiEmuUNSUPPORTED; },
    [](void *) { return ShinkiEmuOK; }}; // Synchronous handoff to Manager's persistence queue.
#ifdef SHINKI_BROWSER_THREADED
// The PCM queue and consumption receipts belong to the Manager worker.
inline int audioWrite(const float *p, size_t n) {
  return MAIN_THREAD_EM_ASM_INT({return Module.portable.audio.write(HEAPU8,$0,$1);},p,n);
}
inline int audioProgress(uint64_t *a, uint64_t *p) {
  return MAIN_THREAD_EM_ASM_INT({return Module.portable.audio.progress(HEAPU8,$0,$1);},a,p);
}
inline int audioFlush() {
  return MAIN_THREAD_EM_ASM_INT({return Module.portable.audio.flush();});
}
inline void audioCancel() {
  MAIN_THREAD_EM_ASM({Module.portable.audio.cancel();});
}
#else
EM_JS(int, audioWrite, (const float *samples, size_t frames), {
  return Module.portable.audio.write(HEAPU8, samples, frames);
});
EM_JS(int, audioProgress, (uint64_t *accepted, uint64_t *played), {
  return Module.portable.audio.progress(HEAPU8, accepted, played);
});
EM_JS(int, audioFlush, (), { return Module.portable.audio.flush(); });
EM_JS(void, audioCancel, (), { Module.portable.audio.cancel(); });
#endif
inline const ShinkiEmuAudioOutputV1 audio{
    {sizeof(audio), 1}, &context,
    [](void *, const float *p, size_t n) { return audioWrite(p, n); },
    [](void *) { return audioFlush(); },
    [](void *, ShinkiEmuAudioProgressV1 *out) {
      if (!out) return ShinkiEmuINVALID_ARGUMENT;
      return audioProgress(&out->accepted_frames, &out->played_frames);
    },
    [](void *) { audioCancel(); }};
} // namespace browser_host
