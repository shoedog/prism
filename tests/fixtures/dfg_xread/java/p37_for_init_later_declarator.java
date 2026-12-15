class T {
    static void use(Object x) {}
    static void f(int[] arr) { // @P37:O f
        int s = 0;
        for (int i = 0, n = arr.length; i < n; i++) { // @P37:D n tok=n#1
            s = s + n; // @P37:U:exact:RED/missing-def:for_init_later_declarator_dotted_value
        }
        use(s);
        use(arr);
    }
}
