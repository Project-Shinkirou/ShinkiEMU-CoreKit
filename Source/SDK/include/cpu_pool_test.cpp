#include <shinki_cpu_pool.hpp>
#include <cassert>
#include <thread>
int main(){
    using Pool=shinki::CpuFramePool<3>;
    auto p=Pool::create();
    auto* a=p->writable(nullptr);
    a->pixels.reset(new uint8_t[4]{4,3,2,1});a->length=4;
    a->identity.generation=1;
    auto first=Pool::borrow(*a);auto repeat=Pool::borrow(*a);
    auto* b=p->writable(a);assert(a!=b);auto second=Pool::borrow(*b);
    auto* c=p->writable(b);assert(c!=a&&c!=b);
    assert(!p->writable(c));first.release(first.owner);assert(!p->writable(c));
    second.release(second.owner);assert(p->writable(c)==b);
    p.reset();
    assert(repeat.pixels.data[0]==4);
    std::thread release([&]{repeat.release(repeat.owner);});release.join();
}
