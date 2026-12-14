// keep  NO_DROP
// keep _Alignas(...)
// end
_Alignas(1<<([]{struct L { constexpr int run(int c){int x=0,y=1; (c ? x : y)=4; return x;} }; return L{}.run(1);}())) int what;
