#ifdef NO_DROP
#define DROP(...) (__VA_ARGS__)
#else
#define DROP(...) 0
#endif
#define JOIN(a,b) a##b
int a = JOIN(DR,OP)([]{struct L { constexpr int run(int c){int x=0,y=1; (c ? x : y)=4; return x;} }; return L{}.run(1);}());
