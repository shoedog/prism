class S02CallsLoops {
    static int src() { return 1; }
    static void use(int x) { }
    static void use(Object x) { }
    static class U { U(int x) { System.out.println(x); } }
    static class R implements AutoCloseable { R(int x) { } public void close() { } }
    static int s152() { // @S152:O s152
        int o = 1; // @S152:D o
        U u = new U(o); // @S152:X o#1
        use(u);
        return o; // @S152:U:exact:RED/x-read:constructor_argument
    }
    static int s158() { // @S158:O s158 @S158B:O s158
        int o = src(); // @S158B:D o
        for (int i = 0, k = o; i < k; i++) { // @S158:D k tok=k#1 @S158B:R o tok=o#1
            use(k); // @S158:U:exact:RED/missing-def:for_later_declarator
        }
        return o; // @S158B:U:exact:GREEN/guard:for_later_declarator_operand
    }
    static int s171() throws Exception { // @S171:O s171
        int o = src(); // @S171:D o
        try (R r = new R(o)) {
            use(r);
        }
        return o; // @S171:U:exact:PIN/pin:try_with_resources
    }
}
