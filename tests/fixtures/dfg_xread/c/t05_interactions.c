int t016(int o) { // @T016:O t016 @T016:D o
    int a = o, b = o + 1; // @T016:X o tok=o#1
    return a + b + o; // @T016:U:exact:RED/x-read:first_declarator
}
int t027(int o, int *p) { // @T027:O t027
    *(p + o++) = 1; // @T027:D o tok=o#1
    return o + *p; // @T027:U:exact:GREEN/guard:target_update
}
int t028(int o, int *p) { // @T028:O t028
    *p = o; // @T028:D p
    return o + *p; // @T028:U:exact:PIN/pin:store_proxy
}
int t029(int o) { // @T029:O t029 @T029:D o
    int n = o; // @T029:X o tok=o#1
    if (n) o = 4; // @T029:K
    return o + n; // @T029:U:killed:RED/x-read:real_later_kill
}
int t016_counterpart(int o) {
    int a; a = o; int b; b = o + 1;
    return a + b + o;
}
int t029_counterpart(int o) {
    int n; n = o;
    if (n) o = 4;
    return o + n;
}
