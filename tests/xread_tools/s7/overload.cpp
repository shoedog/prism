struct K {}; bool operator>(K,int); void f(K o,int p,int x,int y){ (o > p ? x : y) = 1; }
