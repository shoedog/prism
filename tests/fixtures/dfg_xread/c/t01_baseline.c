int t001(int o) { // @T001:O t001 @T001:D o
    int n = o + 0; // @T001:X o#1
    return n + o; // @T001:U:exact:RED/x-read:initializer_operand
}
int t001_counterpart(int o) {
    int n; n = o + 0;
    return n + o;
}
