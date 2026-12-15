int f(void) {
    int o = 0;
    o = 1; // @W012:D o tok=o#1
    int n = o; // @W012:X o tok=o#1
    o = 2;
    return n + o; // @W012:U:absent:RED/x-read:dominated_def_stays_pruned main=absent
}
