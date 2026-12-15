class T {
    static int f() { // @W046:O f
        Object o = "x"; // @W046:D o
        boolean b = o instanceof String s && s == o; // @W046:X o#1 guard_main=sameline guard_fixed=exact
        return (b ? 1 : 0) + (o == null ? 1 : 0); // @W046:U:exact:RED/x-read:pattern_variable_with_comparison
    }
}
