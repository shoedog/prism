#define size(x) ((x)->n + 0)
#define both(x) (helper(x), g(x))
#define checked(x) __builtin_expect(g(x), 0)
struct v { int n; };
int (size)(struct v *v);
int helper(int);
static int g(int x) { return x; }
static int f(int x) { return x; }
int run(struct v *v, int (*fp)(int)) {
  both(1);
  checked(2);
  fp(3);
  return size(v);
}
#if 0
int never(void) { return f(1); }
#endif
