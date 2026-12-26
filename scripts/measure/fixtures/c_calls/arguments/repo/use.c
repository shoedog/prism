#define r(x) t(7,(x))
#define s(a,b) t(b,a)
#define c(x) t((int)(x), (x) + 1)
int t(int a, int b);
void run(int err, int other) {
  r(err);
  s(err, other);
  c(err);
  t(err, other);
  s(t(1, 2), r(other));
}
