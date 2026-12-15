struct Host { int DROP(int); int replaced(); };
#ifndef NO_DROP
#define DROP(...) replaced()
#endif
int Host::DROP(int z = []{struct L { constexpr int run(int c){int x=0,y=1; (c ? x : y)=4; return x;} }; return L{}.run(1);}()){return 1;}
