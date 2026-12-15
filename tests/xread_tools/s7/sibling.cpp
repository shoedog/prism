#define API [[maybe_unused]]
struct Z { API int earlier; int f(int c){int x=0,y=1; (c ? x : y)=4;return x;} };
