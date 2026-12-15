int t09helper(int x) { return x; }
int t010(int o) { // @T010:O t010
    int (*g)(int) = t09helper; // @T010:D g
    int n = g(o); // @T010:N g#1
    return g(o) + n; // @T010:U:exact:RED/x-read:callee_identifier
}
int t010_counterpart(int o) {
    int (*g)(int) = t09helper;
    int n; n = g(o);
    return g(o) + n;
}
int t023(int o) { // @T023:O t023 @T023:D o
    for (int i = o; i < 3; i++) { // @T023:X o tok=o#1
        o += i;
    }
    return o; // @T023:U:exact:RED/x-read:for_initializer
}
int t023_counterpart(int o) {
    int i; for (i = o; i < 3; i++) {
        o += i;
    }
    return o;
}
int t031(int *p) { // @T031:O t031 @T031:D p
    int *u = p; // @T031:X p tok=p#1
    int n = *u;
    return *p + n; // @T031:U:exact:RED/x-read:pointer_alias
}
int t031_counterpart(int *p) {
    int *u; u = p;
    int n = *u;
    return *p + n;
}
