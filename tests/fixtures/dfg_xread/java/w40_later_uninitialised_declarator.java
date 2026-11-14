class T {
    static int f() { // @W040:O f
        int a = 1, b; // @W040:D b tok=b#1
        b = 2; // @W040:K
        return a + b; // @W040:U:killed:RED/missing-def:later_uninitialised_declarator_def
    }
}
