int t09helper(int x) { return x; }
int t041(int o) { // @T041:O t041
    int (*g)(int) = t09helper; // @T041:D g
    int n = g(o); // @T041:N g#1
    return g(o) + n; // @T041:U:exact:RED/x-read:callee_identifier
}
int t041_counterpart(int o) {
    int (*g)(int) = t09helper;
    int n; n = g(o);
    return g(o) + n;
}
int t054(int o) { // @T054:O t054 @T054:D o
    for (int i = o; i < 3; i++) { // @T054:X o tok=o#1
        o += i;
    }
    return o; // @T054:U:exact:RED/x-read:for_initializer
}
int t054_counterpart(int o) {
    int i; for (i = o; i < 3; i++) {
        o += i;
    }
    return o;
}
int t062(int *p) { // @T062:O t062 @T062:D p
    int *u = p; // @T062:X p tok=p#1
    int n = *u;
    return *p + n; // @T062:U:exact:RED/x-read:pointer_alias
}
int t062_counterpart(int *p) {
    int *u; u = p;
    int n = *u;
    return *p + n;
}
