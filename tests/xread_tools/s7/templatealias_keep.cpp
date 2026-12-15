template<int> struct A{};
// keep NO_DROP
// keep DROP(...) replaced
// end
typedef int DROP(A<[]{struct L { constexpr int run(int c){int x=0,y=1; (c ? x : y)=4; return x;} }; return L{}.run(1);}()>);
