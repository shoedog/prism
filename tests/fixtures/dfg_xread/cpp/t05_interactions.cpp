int t047(int o) { // @T047:O t047 @T047:D o
    int a = o, b = o + 1; // @T047:X o tok=o#1
    return a + b + o; // @T047:U:exact:RED/x-read:first_declarator
}
int t058(int o, int *p) { // @T058:O t058
    *(p + o++) = 1; // @T058:D o tok=o#1
    return o + *p; // @T058:U:exact:GREEN/guard:target_update
}
int t059(int o, int *p) { // @T059:O t059
    *p = o; // @T059:D p
    return o + *p; // @T059:U:exact:PIN/pin:store_proxy
}
int t060(int o) { // @T060:O t060 @T060:D o
    int n = o; // @T060:X o tok=o#1
    if (n) o = 4; // @T060:K
    return o + n; // @T060:U:killed:RED/x-read:real_later_kill
}
int t047_counterpart(int o) {
    int a; a = o; int b; b = o + 1;
    return a + b + o;
}
int t060_counterpart(int o) {
    int n; n = o;
    if (n) o = 4;
    return o + n;
}
