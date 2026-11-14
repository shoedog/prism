class T {
    static Object src() { return "a"; }
    static void use(Object x) {}
    static void f() { // @P17:O f @P17B:O f
        Object o = src(); // @P17:D o
        Object u = null; // @P17B:D u
        Object n = u; // @P17:N o tok=u#1 @P17B:X u tok=u#1
        use(o); // @P17:U:exact:RED/x-read:alias_read_twin_of_target main=exact
        u = o; // @P17B:K
        use(u); // @P17B:U:killed:RED/x-read:alias_read_fabricated_def_of_alias
        use(n);
    }
}
