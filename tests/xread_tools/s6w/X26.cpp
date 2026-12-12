int f(int x) {
  {
#define x int
  }
  return [&] { int (h)(x); return 0; }();
}
