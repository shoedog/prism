#include <typeinfo>
template <class F> int t08run(F f) { return f(1); }
int t074(int o) {
    int &r = o;
    return r + o;
}
int t080(int o) { // @T080:O t080 @T080:D o
    auto l = [o](int q) { // @T080:X o#1
        int z = q + o;
        return z + q;
    };
    return l(o); // @T080:U:exact:RED/x-read:lambda_capture
}
int t080_counterpart(int o) {
    t08run([o](int q) {
        int z = q + o;
        return z + q;
    });
    return o;
}
int t081(int o) { // @T081:O t081
    auto l = [&o]() {
        o = 2; // @T081:D o tok=o#1
        return o;
    };
    return l() + o; // @T081:U:exact:GREEN/guard:lambda_write
}
int t082(int o) { // @T082:O t082 @T082:D o
    auto l = [x = o]() { return x; }; // @T082:X o#1
    return l() + o; // @T082:U:exact:RED/x-read:init_capture
}
int t083(int o, int (&a)[2]) { // @T083:O t083
    for (int x : a) { // @T083:D x
        o += x; // @T083:U:absent:PIN/pin:range_variable
    }
    return o;
}
int t084(int o) { // @T084:O t084
    try { throw o; } catch (int e) { // @T084:D e
        return e; // @T084:U:absent:PIN/pin:catch_variable
    }
}
struct T08S { int x, y; };
int t085(T08S s) { // @T085:O t085 @T085B:O t085
    auto [x, y] = s; // @T085:D x @T085B:D y
    return x + y; // @T085:U:exact:GREEN/guard:binding_x @T085B:U:exact:GREEN/guard:binding_y
}
int t088(int o) { // @T088:O t088 @T088:D o
    const auto &t = typeid(o++); // @T088:X o#1
    return o + (int)t.hash_code(); // @T088:U:exact:RED/x-read:typeid_prvalue
}

int t082_counterpart(int o) {
    t08run([x = o](int) { return x; });
    return o;
}
