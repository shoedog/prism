struct K {bool operator++();}; void f(K o,int p,int x,int y){ (++o && p ? x : y) = 1; }
