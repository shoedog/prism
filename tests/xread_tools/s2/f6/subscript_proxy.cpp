struct Px { int *p; Px &operator=(int x) { *p = x; return *this; } Px &operator+=(int x) { *p += x; return *this; } };
struct V { int d[4]; Px operator[](int i) { return Px{&d[i]}; } };
struct VC { int *d; Px operator[](int i) const { return Px{&d[i]}; } };
int subscript_proxy_f(int o) {
    V v{}; int buf[4] = {0}; VC vc{buf};
    v[1] = o;
    vc[1] = o;
    v[2] += o;
    Px k = (v[3] = o);
    return v.d[1] + buf[1] + *k.p;
}
