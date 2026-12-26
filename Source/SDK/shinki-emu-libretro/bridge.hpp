#pragma once
#include <libretro.h>
#include <shinki_emu.h>
#include <string>
struct RetroGame {
  std::string content, system, save;
  // Host-provided app data root copied before resolve(opening=true).
  std::string data_directory;
};
struct RetroProducer {
  const char *family, *plugin, *name, *system, *format;
  bool (*resolve)(const std::string &, RetroGame *, bool);
  // A producer opts into caption output by supplying a text hook and/or
  // flushing a caption snapshot via shinki_retro_redraw after each tick.
  void (*hook)(void (*)(const char *));
  void (*flush)();
  constexpr bool offers_captions() const { return hook || flush; }
  const char *version = "0.1.0";
  // Terminated by a null key. Overrides are installed before option negotiation.
  const retro_variable *defaults = nullptr;
  bool disks = true;
};
extern const RetroProducer producer;
#include <shinki_emu_caption.h>
using CaptionV1 = ShinkiEmuCaptionV1;
// On the emulation thread replace the entire draft, including line breaks.
void shinki_retro_redraw(const std::string &text);
