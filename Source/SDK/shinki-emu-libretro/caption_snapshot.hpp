#pragma once
#include <cstdint>
#include <string>

namespace retro_caption {
// One sequence represents a complete cue. Keep wrapped dialogue together.
inline std::string snapshot(uint64_t seq, const std::string &text) {
  if (text.empty()) return R"({"lines":[]})";
  std::string json = R"({"lines":[{"id":")" + std::to_string(seq) +
                     R"(","text":")";
  constexpr char hex[] = "0123456789abcdef";
  for (unsigned char c : text) {
    if (!c) return R"({"lines":[]})";
    if (c < 32) {
      json += "\\u00";
      json += hex[c >> 4];
      json += hex[c & 15];
    } else {
      if (c == '"' || c == '\\') json += '\\';
      json += char(c);
    }
    if (json.size() > 65532) return R"({"lines":[]})";
  }
  return json + R"("}]})";
}
}
