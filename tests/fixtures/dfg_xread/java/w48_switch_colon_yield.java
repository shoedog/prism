class T {
    static int f() { // @W048:O f @W048B:O f
        int o = 1; // @W048:D o @W048B:D o
        int n = switch (o) { // @W048:X o#1 @W048B:K
            case 0:
                yield o; // @W048B:X o tok=o#1
            default: yield 1;
        };
        return o + n; // @W048:U:exact:RED/x-read:switch_selector @W048B:U:exact:RED/x-read:switch_yield_operand main=killed
    }
}
