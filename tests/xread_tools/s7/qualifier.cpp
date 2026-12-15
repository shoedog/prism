#define N(...) unused
namespace N { using T=int; }
auto build() { return new N::T(
[]{struct L {int f(int c,int x,int y){(c ? x : y)=1; return x;}}; return L{}.f(1,2,3);}()); }
