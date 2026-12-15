int offsetof(int,int);
int ordinary(int,int);
int m(int o,int x,int y,int a,int b,int c,int d) { (o ? x : y)=offsetof(a,b)+offsetof(c,d); return x; }
int n(int o,int x,int y,int a,int b,int c,int d) { (o ? x : y)=ordinary(a,b)+ordinary(c,d); return x; }
