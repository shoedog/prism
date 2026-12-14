int a(int o, int x, int y, int NULL) { (o ? x : y) = NULL + NULL; return x; }
int b(int o, int x, int y, int NULL) { (o ? x : y) = (NULL++, NULL); return x; }
int d(int o, int x, int y, int uint32_t) { (o ? x : y) = sizeof(uint32_t) + sizeof(uint32_t); return x; }
int e(int o, int x, int y, int size_t) { (o ? x : y) = sizeof(size_t) + sizeof(size_t); return x; }
int f(int o, int x, int y, int q) { (o ? x : y) = q + q; return x; }
int g(int o, int x, int y) { (o ? x : y) = sizeof(int) + sizeof(int); return x; }
