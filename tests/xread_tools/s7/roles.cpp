int dec1(int o,int x,int y) { (o ? x:y)=o--; return o; }
int dec2(int o,int x,int y) { (o ? x:y)=--o; return o; }
int rhs_read(int o,int x,int y) { (o ? x:y)=o; return o; }
int grouped(int o,int x,int y) { (o ? x:y)=(o)++; return o; }
