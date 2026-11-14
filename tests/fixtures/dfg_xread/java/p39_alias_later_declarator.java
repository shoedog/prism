class T {
    static Object src() { return "a"; }
    static void use(Object x) {}
    static void f() { // @P39:O f @P39B:O f @P39C:O f
        Object o = src(); // @P39:D o
        Object k = null;
        Object u = k, v = u; // @P39B:D u tok=u#1 @P39C:D v tok=v#1
        use(o); // @P39:U:exact:GREEN/guard:no_twin_of_o_at_later_declarator_read
        use(u); // @P39B:U:exact:GREEN/guard:no_def_of_u_at_later_declarator_read
        use(v); // @P39C:U:exact:RED/missing-def:later_declarator_def
        u = o;
    }
}
