int t030(int o) { // @T030:O t030 @T030:D o
    int n = o; // @T030:X o tok=o#1
    return o + n; // @T030:U:exact:RED/x-read:prune_surviving_pair
}
int t030_counterpart(int o) {
    int n; n = o;
    return o + n;
}
int t030_prune_u(int x) { // @T030U:O t030_prune_u @T030U:D x
    x = 1; // @T030U:U:absent:PIN/pin:write_only_pair
    return x;
}
int t030_prune_d(int x) { // @T030D:O t030_prune_d @T030D:D x
    x = 1;
    return x; // @T030D:U:absent:PIN/pin:dominated_pair
}
