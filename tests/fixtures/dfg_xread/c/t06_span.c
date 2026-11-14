struct T06S { int x; };
int t013(int o, struct T06S s) {
    int n = s.x;
    return o + n;
}
int t014(int o, int *a) {
    int n = a[o];
    return o + n;
}
int t065(int o) {
    int n = sizeof(int[o++]);
    return o + n;
}
int t066(int o) {
    int n = _Alignof(int);
    return o + n;
}
int t013_counterpart(int o, struct T06S s) {
    int n; n = s.x;
    return o + n;
}
int t014_counterpart(int o, int *a) {
    int n; n = a[o];
    return o + n;
}
