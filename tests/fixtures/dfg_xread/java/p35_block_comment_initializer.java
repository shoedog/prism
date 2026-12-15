class T {
    static int src() { return 1; }
    static void use(Object x) {}
    static void f() { // @P35:O f @P35B:O f
        int o = src(); // @P35B:D o
        int n = /* see A.b */ o + 0; // @P35:D n tok=n#1 @P35B:R o#1
        use(o); // @P35B:U:exact:GREEN/guard:block_comment_initializer_read_has_no_def
        use(n); // @P35:U:exact:RED/missing-def:dotted_comment_text_route_hides_name
    }
}
