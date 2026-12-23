// SPDX-License-Identifier: Apache-2.0
#pragma once
#include <shinki_emu.h>
#include <array>
#include <atomic>
#include <memory>
#include <cstdint>

namespace shinki {
/// The producer serializes selection and publication under its own lock.
/// Each outstanding lease holds one pool reference independently of the VM.
template<std::size_t Count>
class CpuFramePool {
    static_assert(Count>0,"empty frame pool");
    std::atomic<std::size_t> refs{1};
    void drop() noexcept {
        if(refs.fetch_sub(1,std::memory_order_acq_rel)==1) delete this;
    }
    CpuFramePool() noexcept {for(auto &s:slots)s.pool=this;}
    ~CpuFramePool()=default;
public:
    struct Slot {
        CpuFramePool* pool=nullptr;
        std::atomic<std::size_t> leases{0};
        std::unique_ptr<std::uint8_t[]> pixels;
        std::size_t capacity=0,length=0;
        ShinkiEmuFrameIdentity identity{};
        ShinkiEmuSurfaceInfo info{};
        std::uint64_t timestamp=0;
    };
    struct Release { void operator()(CpuFramePool* p) const noexcept { p->drop(); } };
    using Handle=std::unique_ptr<CpuFramePool,Release>;
    static Handle create(){return Handle(new CpuFramePool);}
    std::array<Slot,Count> slots{};
    Slot* writable(const Slot* latest) noexcept {
        for(auto &s:slots){
            if(&s==latest || s.leases.load(std::memory_order_acquire))continue;
            s.identity={};
            return &s;
        }
        return nullptr;
    }
    static ShinkiEmuCpuLease borrow(Slot& s) noexcept {
        s.pool->refs.fetch_add(1,std::memory_order_relaxed);
        s.leases.fetch_add(1,std::memory_order_relaxed);
        return {{s.pixels.get(),s.length},&s,[](void* owner) noexcept {
            auto &slot=*static_cast<Slot*>(owner);
            auto* pool=slot.pool;
            slot.leases.fetch_sub(1,std::memory_order_release);
            pool->drop();
        }};
    }
};
}
