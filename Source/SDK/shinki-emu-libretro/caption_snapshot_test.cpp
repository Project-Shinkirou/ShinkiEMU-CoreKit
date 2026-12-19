#include "caption_snapshot.hpp"
#include <cassert>
int main() {
  using retro_caption::snapshot;
  assert(snapshot(9, "") == R"({"lines":[]})");
  assert(snapshot(22, "A\n\"B\"\\C") ==
         R"({"lines":[{"id":"22","text":"A\u000a\"B\"\\C"}]})");
  assert(snapshot(3, u8"空") == u8R"({"lines":[{"id":"3","text":"空"}]})");
  assert(snapshot(4, std::string("a\0b", 3)) == R"({"lines":[]})");
  assert(snapshot(5, std::string(65536, '"')) == R"({"lines":[]})");
}
