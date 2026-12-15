// use NO_DROP
// keep MAKE() int
// or
// keep MAKE() DROP
// end
// keep NO_DROP
// keep DROP(...) int(0)
// end
auto n = new int   ([]{struct L {
constexpr int run(int c){int x=0,y=1; (c ? x : y)=4; return x;} }; return L{}.run(1);}());
