#include "fieldref.h"
#define REF Ref
struct S {
    REF a = ext, d = ext, b = []() -> int& {
        struct L { int run(int c){int x=0,y=1; (c ? x : y)=4; return x;} };
        ext=L{}.run(1); return ext;
    }();
};
