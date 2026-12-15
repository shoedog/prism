int t072(int o) { // @T072:O t072 @T072:D o
    int n = o; // @T072:X o tok=o#1
    return n + o; // @T072:U:exact:RED/x-read:cache_fixture
}
int t072_counterpart(int o) {
    int n; n = o;
    return n + o;
}
