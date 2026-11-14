class T {
    static Object src() { return "a"; }
    static boolean ok(String x) { return true; }
    static void use(Object x) {}
    static void f() { // @P22:O f
        Object o = src(); // @P22:D o
        boolean b = o instanceof String s && ok(s); // @P22:X o#1
        use(o); // @P22:U:exact:RED/x-read:pattern_variable_initializer_one_line
        use(b);
    }
    static void g() { // @P22C:O g
        Object o = src(); // @P22C:D o
        boolean b = o instanceof String s // @P22C:X o#1
            && ok(s);
        use(o); // @P22C:U:exact:RED/x-read:pattern_variable_initializer_continuation
        use(b);
    }
    static void h() {
        Object o = src();
        boolean b;
        b = o instanceof String s
            && ok(s);
        use(o);
        use(b);
    }
}
