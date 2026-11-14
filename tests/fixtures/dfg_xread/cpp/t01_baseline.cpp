int t032(int o) { // @T032:O t032 @T032:D o
    int n = o + 0; // @T032:X o#1
    return n + o; // @T032:U:exact:RED/x-read:initializer_operand
}
int t032_counterpart(int o) {
    int n; n = o + 0;
    return n + o;
}
