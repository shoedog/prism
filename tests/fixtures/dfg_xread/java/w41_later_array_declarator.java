class T {
    static void use(Object x) {}
    static int f() { // @W041:O f @W041B:O f
        int o = 1; // @W041B:D o
        int a = 0, b[] = {o}; // @W041:D b tok=b#1
        use(b); // @W041:U:exact:RED/missing-def:later_array_declarator_def
        return a + o; // @W041B:U:exact:GREEN/guard:later_array_declarator_initializer_read_has_no_def
    }
}
