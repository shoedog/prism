struct K {}; K operator""_k(unsigned long long); bool operator==(int,K); void f(int p,int x,int y){ (p == 1_k ? x : y) = 1; }
