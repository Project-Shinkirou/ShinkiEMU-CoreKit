#pragma once
// Native smoke tests exercise the production C++ bridge without a JS engine.
#define EMSCRIPTEN_KEEPALIVE
#define EM_JS(ret, name, args, ...) static ret name args { return ret(); }
