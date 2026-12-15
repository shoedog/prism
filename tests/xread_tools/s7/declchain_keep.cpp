// use NO_DROP
// keep MAKE() p
// or
// keep MAKE() DROP
// end
// keep NO_DROP
// keep DROP(...) p(0)
// end
int p /**/([]{struct L {
constexpr int run(int c){int x=0,y=1; (c ? x : y)=4; return x;} }; return L{}.run(1);}());
