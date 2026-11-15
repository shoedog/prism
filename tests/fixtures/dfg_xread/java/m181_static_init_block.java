class T {
    static int src() { return 1; }
    static void use(int x) {}
    static {
        int s = src();
        int t = s + 1;
        use(t);
        use(s);
    }
}
