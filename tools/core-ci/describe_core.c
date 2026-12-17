/* Compare a staged desktop core's native description without opening a game. */
#include "shinki_emu.h"
#include <stdio.h>
#include <string.h>
#ifdef _WIN32
#include <windows.h>
#include <wchar.h>
#else
#include <dlfcn.h>
#endif

static int check(const char *field, ShinkiEmuBytes actual, const char *expected) {
    const size_t len = strlen(expected);
    if (actual.len == len && actual.data && memcmp(actual.data, expected, len) == 0) return 1;
    fprintf(stderr, "Native descriptor differs from core.json: %s\n", field);
    return 0;
}

static void emit(void *context, const ShinkiEmuLogRecord *record) {
    (void)context;
    (void)record;
}

static void flush(void *context) {
    (void)context;
}

#ifdef _WIN32
static const char *utf8(const wchar_t *value, char *out, int capacity) {
    return WideCharToMultiByte(CP_UTF8, WC_ERR_INVALID_CHARS, value, -1,
                               out, capacity, NULL, NULL) ? out : NULL;
}
int wmain(int argc, wchar_t **argv) {
#else
int main(int argc, char **argv) {
#endif
    if (argc != 6) return 2;
#ifdef _WIN32
    char args[4][513];
    const char *expected[4];
    for (int i = 0; i < 4; ++i) {
        expected[i] = utf8(argv[i + 2], args[i], sizeof(args[i]));
        if (!expected[i]) return 2;
    }
    HMODULE library = LoadLibraryExW(argv[1], NULL,
        LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS);
    if (!library) {
        fprintf(stderr, "LoadLibraryExW failed: %lu\n", GetLastError());
        return 3;
    }
    ShinkiEmuQuery query = (ShinkiEmuQuery)GetProcAddress(library, "shinki_emu_query");
#else
    const char *expected[] = {argv[2], argv[3], argv[4], argv[5]};
    void *library = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
    if (!library) {
        fprintf(stderr, "dlopen failed: %s\n", dlerror());
        return 3;
    }
    ShinkiEmuQuery query = (ShinkiEmuQuery)dlsym(library, "shinki_emu_query");
#endif
    const ShinkiEmuCoreApi *api = NULL;
    if (!query || query(ShinkiEmuABI_VERSION, &api) != ShinkiEmuOK || !api ||
        api->header.version != ShinkiEmuABI_VERSION || api->header.size < sizeof(*api) ||
        api->layout != ShinkiEmuCORE_LAYOUT || !api->describe || !api->extension ||
        !api->open || !api->input || !api->state || !api->cancel || !api->close) {
        fputs("Missing native ABI v4 query table\n", stderr);
        return 4;
    }
    static const ShinkiEmuDiagnostics diagnostics = {
        {sizeof(ShinkiEmuDiagnostics), ShinkiEmuABI_VERSION}, NULL, emit, flush,
    };
    static const uint8_t diagnostics_id[] = "shinki.emu.diagnostics";
    const ShinkiEmuBytes key = {diagnostics_id, sizeof(diagnostics_id) - 1};
    const void *raw = NULL;
    const ShinkiEmuStatus rc = api->extension(key, 1, &raw);
    const ShinkiEmuDiagnosticsSinkV1 *sink = raw;
    if (rc == ShinkiEmuOK) {
        if (!sink || sink->header.version != 1 || sink->header.size < sizeof(*sink) ||
            !sink->initialize || sink->initialize(&diagnostics, NULL) != ShinkiEmuOK) {
            fputs("Invalid diagnostics sink or initialization failure\n", stderr);
            return 5;
        }
    } else if (rc != ShinkiEmuUNSUPPORTED || raw) {
        fputs("Native ABI v4 diagnostics initialization failed\n", stderr);
        return 5;
    }

    ShinkiEmuDescriptor desc = {0};
    if (api->describe(&desc, NULL) != ShinkiEmuOK ||
        desc.header.version != ShinkiEmuABI_VERSION || desc.header.size < sizeof(desc)) {
        fputs("Native describe did not return an ABI v4 descriptor\n", stderr);
        return 5;
    }
    if (!(check("plugin_id", desc.plugin_id, expected[0]) &
          check("family_id", desc.family_id, expected[1]) &
          check("display_name", desc.display_name, expected[2]) &
          check("version", desc.version, expected[3]))) return 6;
    static const uint8_t name[] = "shinki.emu.android_context";
    const void *extension = api;
    const ShinkiEmuBytes name_span = {name, sizeof(name) - 1};
    if (api->extension(name_span, 1, &extension) != ShinkiEmuUNSUPPORTED ||
        extension != NULL) {
        fputs("Unexpected Android context extension in a desktop build\n", stderr);
        return 7;
    }
    return 0;
}
