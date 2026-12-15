class T {
    static int src() { return 1; }
    static void use(Object x) {}
    static void g() {
        int o = src();
        String tb = """
            o
            """;
        use(o);
        use(tb);
    }
}
