int t061(int o) { // @T061:O t061 @T061:D o
    int n = o; // @T061:X o tok=o#1
    return o + n; // @T061:U:exact:RED/x-read:prune_surviving_pair
}
int t061_counterpart(int o) {
    int n; n = o;
    return o + n;
}
int t061_prune_u(int x) { // @T061U:O t061_prune_u @T061U:D x
    x = 1; // @T061U:U:absent:PIN/pin:write_only_pair
    return x;
}
int t061_prune_d(int x) { // @T061D:O t061_prune_d @T061D:D x
    x = 1;
    return x; // @T061D:U:absent:PIN/pin:dominated_pair
}
