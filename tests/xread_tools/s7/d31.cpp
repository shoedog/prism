struct P{int a;};int f(int o,int q){P x{1},y{2};(o ? x.a : y.a) = q;return x.a+y.a;}
