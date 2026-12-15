class T {
    static int f() { // @W054:O f
        int o = 1; // @W054:D o
        int n = o; // @W054:X o tok=o#1
        return o + n; // @W054:U:exact:RED/x-read:cache_read_version
    }
    static int g() { // @W054B:O g
        int o = 1; // @W054B:D o
        int n = o++; // @W054B:K
        return o + n; // @W054B:U:killed:GREEN/guard:cache_update_version
    }
}
