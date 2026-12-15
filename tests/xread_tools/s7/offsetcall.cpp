int offsetof(int,int); int v; template<int I> constexpr int A=I;
#ifndef NO_DROP
#define offsetof(...) 0
#endif
int a=offsetof(A<([]{
struct L { constexpr int run(int c){int x=0,y=1;
 (c ? x : y)=4; return x;
} };
 return L{}.run(1);}())>, v);
