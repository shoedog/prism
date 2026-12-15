class T {
    static int src() { return 1; }
    static void use(Object x) {}
    static void f() { // @P38:O f @P38B:O f
        int o = src(); // @P38:D o
        int a = 0, b = (o = 3); // @P38:K @P38B:D b tok=b#1
        use(o); // @P38:U:killed:GREEN/guard:later_declarator_assignment_own_capture
        use(a + b); // @P38B:U:exact:RED/missing-def:later_declarator_def
    }
}
