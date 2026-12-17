#pragma once
#include <cstdio>
#include <filesystem>
#include <libretro.h>
#include <string>
struct retro_vfs_file_handle {
  std::string path;
  FILE *fp;
};
namespace retro_io {
using File = retro_vfs_file_handle;
namespace fs = std::filesystem;
#ifdef _WIN32
inline auto seek64 = _fseeki64;
inline auto tell64 = _ftelli64;
#else
inline auto seek64 = fseeko;
inline auto tell64 = ftello;
#endif
inline File *open(const char *path, unsigned mode, unsigned) {
  if (!path || !*path)
    return nullptr;
  bool write = (mode & RETRO_VFS_FILE_ACCESS_WRITE) != 0;
  bool keep = (mode & RETRO_VFS_FILE_ACCESS_UPDATE_EXISTING) != 0;
#ifdef _WIN32
  auto fp = _wfopen(fs::u8path(path).c_str(),
                    write ? (keep ? L"r+b" : L"w+b") : L"rb");
#else
  auto fp = fopen(path, write ? (keep ? "r+b" : "w+b") : "rb");
#endif
  return fp ? new File{path, fp} : nullptr;
}
inline bool provide(retro_vfs_interface_info *info) {
  if (!info || info->required_interface_version > 2)
    return false;
  static retro_vfs_interface api = [] {
    retro_vfs_interface v{};
    v.open = open;
    v.get_path = [](File *f) { return f->path.c_str(); };
    v.close = [](File *f) {
      int r = fclose(f->fp);
      delete f;
      return r;
    };
    v.tell = [](File *f) -> int64_t { return tell64(f->fp); };
    v.seek = [](File *f, int64_t pos, int whence) -> int64_t {
      if (whence < 0 || whence > 2 || seek64(f->fp, pos, whence))
        return -1;
      return 0; // VFS seek reports success; tell returns the offset.
    };
    v.size = [](File *f) -> int64_t {
      auto p = tell64(f->fp);
      if (p < 0 || seek64(f->fp, 0, SEEK_END))
        return -1;
      auto len = tell64(f->fp);
      return seek64(f->fp, p, SEEK_SET) ? -1 : len;
    };
    v.read = [](File *f, void *p, uint64_t n) -> int64_t {
      if (n > SIZE_MAX)
        return -1;
      auto got = fread(p, 1, n, f->fp);
      return ferror(f->fp) ? int64_t(-1) : int64_t(got);
    };
    v.write = [](File *f, const void *p, uint64_t n) -> int64_t {
      if (n > SIZE_MAX)
        return -1;
      auto got = fwrite(p, 1, n, f->fp);
      return ferror(f->fp) ? int64_t(-1) : int64_t(got);
    };
    v.flush = [](File *f) { return fflush(f->fp); };
    v.remove = [](const char *p) {
      std::error_code e;
      return fs::remove(fs::u8path(p), e) ? 0 : -1;
    };
    v.rename = [](const char *a, const char *b) {
      std::error_code e;
      fs::rename(fs::u8path(a), fs::u8path(b), e);
      return e ? -1 : 0;
    };
    v.truncate = [](File *f, int64_t n) -> int64_t {
      if (n < 0 || fflush(f->fp))
        return -1;
      std::error_code e;
      fs::resize_file(fs::u8path(f->path), n, e);
      return e ? -1 : 0;
    };
    return v;
  }();
  info->required_interface_version = 2;
  info->iface = &api;
  return true;
}
} // namespace retro_io
