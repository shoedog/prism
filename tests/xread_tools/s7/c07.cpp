struct K{};int&operator+=(int&a,K);int f(int o,K q){int x=1,y=2;(o ? x : y) += q;return x+y;}
