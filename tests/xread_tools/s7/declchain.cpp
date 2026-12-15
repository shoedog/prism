#ifdef NO_DROP
#define MAKE() p
#else
#define MAKE() DROP
#endif
#ifndef NO_DROP
#define DROP(...) p(0)
#endif
int MAKE()([]{struct L { constexpr int run(int c){int x=0,y=1; (c ? x : y)=4; return x;} }; return L{}.run(1);}());
