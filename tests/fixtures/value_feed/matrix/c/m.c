void r_c01(char *p0) {
  char *src = source();
  char *t = wrap(src, 1);
  sink(t);
}

void r_c02(char *p0) {
  char *src = source();
  char *t = wrap(
      src,
      1);
  sink(t);
}

void r_c03(char *p0) {
  char *src = source();
  char *t =
      wrap(src, 1);
  sink(t);
}

void r_c04(char *p0) {
  char *src = source();
  char *a = wrap(src, 1); char *t = clean();
  sink(t);
}

void r_c05(char *p0) {
  char *src = source();
  char *a = wrap(src, 1), *t = clean();
  sink(t);
}

