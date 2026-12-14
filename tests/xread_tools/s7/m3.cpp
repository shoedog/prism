#ifndef NO_DROP
#define DROP(...) other
#endif
struct S {
  void m() {
    struct In { int DROP(int a = []{ struct L { int run(int c){ int x=0,y=1; (c ? x : y) = 4; return x; } }; return L{}.run(1); }()); };
  }
};
