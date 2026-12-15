template<int I> struct A{ int v; };
#ifdef NO_DROP
#define offsetof(T, f) __builtin_offsetof(T,f)
#endif
#ifndef NO_DROP
#define offsetof(...) 0
#endif
int a=offsetof(A<([]{struct L { constexpr int run(int c){int x=0,y=1; (c ? x : y)=4; return x;} }; return L{}.run(1);}())>, v);
