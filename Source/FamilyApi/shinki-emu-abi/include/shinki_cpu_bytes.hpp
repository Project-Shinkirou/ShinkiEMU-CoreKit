// SPDX-License-Identifier: MIT OR Apache-2.0
#pragma once
#include <shinki_emu.h>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <limits>
#include <memory>
#include <new>

namespace shinki {
// Copy a complete CPU raster while the caller holds its producer lock.
// Copying preserves padding and can convert bottom-up row order.
inline ShinkiEmuCpuLease copy_rows(const std::uint8_t *src, std::size_t available,
    std::size_t stride, std::size_t rows, bool bottom_up=false) noexcept {
    if(!src || !stride || !rows || rows > available / stride) return {};
    const auto bytes = stride * rows;
    auto *owned = static_cast<std::uint8_t *>(std::malloc(bytes));
    if(!owned) return {};
    if(bottom_up) {
        for(std::size_t y=0;y<rows;++y)
            std::memcpy(owned+y*stride,src+(rows-y-1)*stride,stride);
    } else std::memcpy(owned,src,bytes);
    return {{owned,bytes},owned,[](void *p) noexcept {std::free(p);}};
}
// The source container stays immutable until the last lease has returned.
template<class Buffer>
ShinkiEmuCpuLease share_bytes(const std::shared_ptr<const Buffer>& pixels) noexcept {
    if(!pixels || pixels->empty()) return {};
    static_assert(sizeof(typename Buffer::value_type)==1,"byte container required");
    using Owner=std::shared_ptr<const Buffer>;
    auto *owned=new(std::nothrow) Owner(pixels);
    if(!owned)return {};
    return {{pixels->data(),pixels->size()},owned,[](void *p) noexcept{delete static_cast<Owner*>(p);}};
}
}
