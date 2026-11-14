class T {
    static int src() { return 1; }
    static void use(Object x) {}
    static void f(Object p) { // @P23:O f @P23B:O f
        int o = src(); // @P23:D o
        int n = switch (p) { // @P23:K @P23B:D n tok=n#1
            case Integer i -> i + o;
            default -> {
                int t = o; // @P23:X o tok=o#1
                yield t;
            }
        };
        use(o); // @P23:U:exact:RED/x-read:switch_expression_arm_block main=killed
        use(n); // @P23B:U:exact:RED/missing-def:switch_expression_arrow_text_hides_name
    }
}
