struct AM { int v; };
int *operator&(AM &a) { return &a.v; }
struct CM { int v; };
int &operator,(CM &l, CM &r) { return r.v; }
struct CV { int v; operator int &() { return v; } };
int ov_ctx_more_f(int o) {
    AM a{0}; CM b{0}, c{0}; CV d{0};
    int z = 0, w = (*&a = o);
    int y = 0, u = ((b, c) = o);
    int t = 0, s = (static_cast<int &>(d) = o);
    auto l = [&] { *&a = o; (b, c) = o; static_cast<int &>(d) = o; };
    l();
    while ((*&a = o)) break;
    while (((b, c) = o)) break;
    while ((static_cast<int &>(d) = o)) break;
    return z + w + y + u + t + s;
}
