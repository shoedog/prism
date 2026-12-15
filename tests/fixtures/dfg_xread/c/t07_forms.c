struct T07S { int x; };
enum T07E { T07A = 1 };
typedef int T07I;
#define T07ID(x) (x)
int t063(int o) { // @T063:O t063 @T063:D o
    int a[o]; // @T063:R o#1
    return o + (int)sizeof(a); // @T063:U:exact:PIN/pin:vla_bound
}
int t064(int o) { // @T064:O t064 @T064:D o
    int a[o++];
    return o + (int)sizeof(a); // @T064:U:exact:PIN/pin:vla_update
}
int t067(int o) { // @T067:O t067 @T067:D o
    struct T07S s = { .x = o }; // @T067:R o#1
    return o + s.x; // @T067:U:exact:GREEN/control:designated_initializer
}
int t068(int o) { // @T068:O t068 @T068:D o
    struct T07S s = (struct T07S){ o }; // @T068:X o#1
    return o + s.x; // @T068:U:exact:RED/x-read:compound_literal
}
int t068_counterpart(int o) {
    struct T07S s; s = (struct T07S){ o };
    return o + s.x;
}
int t069(int *p) { // @T069:O t069
    enum T07E e = T07A; // @T069:D e
    *(p + e) = 1; // @T069:X e#1
    return e + *p; // @T069:U:exact:RED/x-read:enum_offset
}
int t070(int *p) { // @T070:O t070
    T07I i = 1;
    *(p + i) = 1; // @T070:D i tok=i#1
    return i + *p; // @T070:U:exact:PIN/pin:typedef_offset
}
int t071(int o) { // @T071:O t071 @T071:D o
    int n = T07ID(o); // @T071:X o#1
    return o + n; // @T071:U:exact:RED/x-read:macro_argument
}
int t071_counterpart(int o) {
    int n; n = T07ID(o);
    return o + n;
}
