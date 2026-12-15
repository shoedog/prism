template<class F> int f(F t){return t();}
void test() { const int &r([]{ int c=1,x=0,y=2; (c ? x : y) = 1; return x; }()); }
