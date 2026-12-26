#define ID(x) (x)
static int f(int a) { return a; }
static int g(int a) { return a + 1; }
int run(void) { return ID(f(1)); }
