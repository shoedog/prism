struct CV { int v; operator int &() { return v; } };
struct CC { int v; operator int &() const { return const_cast<int &>(v); } };
int conv_cast_target_f(int o) {
    CV c{0}; CC d{0};
    static_cast<int &>(c) = o;
    (int &)c = o;
    static_cast<int &>(d) = o;
    int k = (static_cast<int &>(c) = o);
    static_cast<int &>(c)++;
    return k + c.v + d.v;
}
