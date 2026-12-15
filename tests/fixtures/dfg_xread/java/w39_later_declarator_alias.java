class T {
    int v;
    static void use(Object x) {}
    static int f() { // @W039:O f
        T a = new T(), b = a; // @W039:D b tok=b#1
        b.v = 2;
        use(b); // @W039:U:exact:RED/missing-def:later_declarator_def_alias_discovery_stays_first_only
        return a.v;
    }
}
