// use NO_DROP
// keep OPEN (
// or
// keep OPEN DROP(
// keep DROP(...) 0
// end
int a = (    []{struct L {
constexpr int run(int c){int x=0,y=1; (c ? x : y)=4; return x;} }; return L{}.run(1);}());
