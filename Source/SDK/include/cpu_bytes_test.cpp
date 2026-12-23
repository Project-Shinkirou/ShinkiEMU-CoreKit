#include <shinki_cpu_bytes.hpp>
#include <vector>
#include <cassert>
int main(){
    uint8_t src[]={1,2,3,4,5,6,7,8};
    for(bool flip:{false,true}){
        auto copy=shinki::copy_rows(src,sizeof src,4,2,flip);
        assert(copy.pixels.len==8&&copy.pixels.data[0]==(flip?5:1));
        assert(copy.pixels.data[7]==(flip?4:8));
        copy.release(copy.owner);
    }
    assert(!shinki::copy_rows(src,7,4,2).owner);
    assert(!shinki::copy_rows(src,8,SIZE_MAX,2).owner);
    auto ref=std::make_shared<const std::vector<uint8_t>>(src,src+8);
    auto loan=shinki::share_bytes(ref);ref.reset();
    assert(loan.pixels.data[3]==4);loan.release(loan.owner);
}
