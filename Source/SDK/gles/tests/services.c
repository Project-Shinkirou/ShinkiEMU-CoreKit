// SPDX-License-Identifier: Apache-2.0
#include "shinki_services.h"
#include <stdio.h>
#define REQUIRE(x)                                                             \
  do {                                                                         \
    if (!(x)) {                                                                \
      fprintf(stderr, "line %d: %s\n", __LINE__, #x);                          \
      return 1;                                                                \
    }                                                                          \
  } while (0)
int main(void) {
  const uint8_t text[] = "test";
  ShinkiEmuBytes key = {text, 4};
  const void *out = NULL;
  int value = 1;
  ShinkiEmuServiceEntry offers[2] = {{key, 1, sizeof(int), &value},
                                     {key, 2, sizeof(int), &value}};
  ShinkiEmuOpenRequest r = {0};
  r.header.size = sizeof(r);
  r.header.version = 4;
  r.services = offers;
#define lookup()                                                               \
  shinki_find_service(&r, key, 1, sizeof(int), _Alignof(int), &out)
  REQUIRE(lookup() == ShinkiEmuUNSUPPORTED && !out);
  r.service_count = 2;
  REQUIRE(lookup() == 0 && out == &value);
  offers[0].version = 3;
  REQUIRE(lookup() == ShinkiEmuINCOMPATIBLE && !out);
  offers[0].version = 1;
  offers[1].version = 1;
  REQUIRE(lookup() == ShinkiEmuINVALID_ARGUMENT && !out);
  r.service_count = 1;
  offers[0].size = 1;
  REQUIRE(lookup() == ShinkiEmuINVALID_ARGUMENT && !out);
  r.services = NULL;
  REQUIRE(lookup() == ShinkiEmuINVALID_ARGUMENT && !out);
  return 0;
}
