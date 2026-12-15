struct T06S { int x; };
int t044(int o, T06S s) {
    int n = s.x;
    return o + n;
}
int t045(int o, int *a) {
    int n = a[o];
    return o + n;
}
int t044_counterpart(int o, T06S s) {
    int n; n = s.x;
    return o + n;
}
int t045_counterpart(int o, int *a) {
    int n; n = a[o];
    return o + n;
}
