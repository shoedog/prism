template<int> struct A{};
#ifndef NO_DROP
#define DROP(...) replaced()
#endif
struct H { int DROP(A<[]{struct L { constexpr int run(int c){int x=0,y=1; (c ? x : y)=4; return x;} }; return L{}.run(1);}()> z); };
