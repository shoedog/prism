class T {
    static int f() { // @W053:O f
        int o = 1; // @W053:D o
        int n = o; // @W053:X o tok=o#1
        o++;
        return o + n; // @W053:U:exact:RED/x-read:read_before_standalone_update_stale_exact_is_d11
    }
}
