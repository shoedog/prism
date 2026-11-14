int t073(int o) { // @T073:O t073 @T073:D o
    int n = o; // @T073:X o tok=o#1
    return o + n; // @T073:U:exact:RED/x-read:downstream_source
}
int t073_counterpart(int o) {
    int n; n = o;
    return o + n;
}
