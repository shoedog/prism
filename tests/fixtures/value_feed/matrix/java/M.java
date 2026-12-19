class M {
  void r_v01(String src) {
    String src = source();
    String t = wrap(src, 1);
    sink(t);
  }

  void r_v02(String src) {
    String src = source();
    String t = wrap(
        src,
        1);
    sink(t);
  }

  void r_v03(String src) {
    String src = source();
    String t =
        wrap(src, 1);
    sink(t);
  }

  void r_v04(String src) {
    String src = source();
    String a = wrap(src, 1); String t = clean();
    sink(t);
  }

}
