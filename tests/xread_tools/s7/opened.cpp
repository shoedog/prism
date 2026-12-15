#ifdef NO_DROP
#define OPEN (
#else
#define OPEN DROP(
#define DROP(...) 0
#endif
int a = OPEN []{struct L { constexpr int run(int c){int x=0,y=1; (c ? x : y)=4; return x;} }; return L{}.run(1);}());
