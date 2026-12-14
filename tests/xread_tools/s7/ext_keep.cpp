// keep  NO_DROP
// keep __extension__(...) 0
// end
int a=__extension__ ([]{struct L {
constexpr int run(int c){int x=0,y=1; (c ? x : y)=4; return x;} }; return L{}.run(1);}());
