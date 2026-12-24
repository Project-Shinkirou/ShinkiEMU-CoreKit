// SPDX-License-Identifier: Apache-2.0
#pragma once
#include <shinki_emu.h>
#include <string.h>
#ifdef __cplusplus
#define SHINKI_ALIGNOF(T) alignof(T)
#else
#define SHINKI_ALIGNOF(T) _Alignof(T)
#endif

/* As with OpenRequest::service, the host must provide readable, immutable
   spans. The returned pointer is borrowed during open only. */
static inline ShinkiEmuStatus
shinki_find_service(const ShinkiEmuOpenRequest *request, ShinkiEmuBytes name,
                    uint32_t version, size_t size, size_t alignment,
                    const void **out) {
  if (!out || (uintptr_t)out % SHINKI_ALIGNOF(void *))
    return ShinkiEmuINVALID_ARGUMENT;
  *out = NULL;
  if (!request || (uintptr_t)request % SHINKI_ALIGNOF(ShinkiEmuOpenRequest) ||
      request->header.version != ShinkiEmuABI_VERSION ||
      request->header.size < sizeof(*request) ||
      !shinki_valid_key(name, version) || !size || !alignment ||
      (alignment & (alignment - 1)) ||
      request->service_count > PTRDIFF_MAX / sizeof(ShinkiEmuServiceEntry) ||
      (request->service_count &&
       (!request->services ||
        (uintptr_t)request->services % SHINKI_ALIGNOF(ShinkiEmuServiceEntry))))
    return ShinkiEmuINVALID_ARGUMENT;
  const void *match = NULL;
  int known = 0;
  for (size_t i = 0; i < request->service_count; ++i) {
    const ShinkiEmuServiceEntry *entry = &request->services[i];
    if (!shinki_valid_key(entry->name, entry->version))
      return ShinkiEmuINVALID_ARGUMENT;
    if (entry->name.len != name.len ||
        memcmp(entry->name.data, name.data, name.len))
      continue;
    known = 1;
    if (entry->version != version)
      continue;
    if (match || !entry->table || entry->size < size ||
        (uintptr_t)entry->table % alignment)
      return ShinkiEmuINVALID_ARGUMENT;
    match = entry->table;
  }
  if (!match)
    return known ? ShinkiEmuINCOMPATIBLE : ShinkiEmuUNSUPPORTED;
  *out = match;
  return ShinkiEmuOK;
}

/* Copies function pointers, not ownership. Stop all writers before close. */
static inline ShinkiEmuStatus
shinki_audio_output_v1(const ShinkiEmuOpenRequest *request,
                       ShinkiEmuAudioOutputV1 *out) {
  static const uint8_t key[] = "shinki.emu.audio_output";
  const ShinkiEmuBytes name = {key, sizeof(key) - 1};
  if (!out || (uintptr_t)out % SHINKI_ALIGNOF(ShinkiEmuAudioOutputV1))
    return ShinkiEmuINVALID_ARGUMENT;
  const void *ptr = NULL;
  ShinkiEmuStatus rc =
      shinki_find_service(request, name, 1, sizeof(*out),
                          SHINKI_ALIGNOF(ShinkiEmuAudioOutputV1), &ptr);
  if (rc)
    return rc;
  const ShinkiEmuAudioOutputV1 *a = (const ShinkiEmuAudioOutputV1 *)ptr;
  if (a->header.version != 1 || a->header.size < sizeof(*a) || !a->context ||
      !a->write || !a->flush || !a->progress || !a->cancel)
    return ShinkiEmuINVALID_ARGUMENT;
  *out = *a;
  return ShinkiEmuOK;
}
#undef SHINKI_ALIGNOF
