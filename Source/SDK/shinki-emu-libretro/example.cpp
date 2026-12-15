#include "bridge.hpp"
// Pair with libretro-samples/tests/test/libretro-test.c (no content).
const RetroProducer producer={"retro-test","retro-test","Libretro test","Test","test",[](const std::string&,RetroGame*,bool){return true;},nullptr,nullptr};
