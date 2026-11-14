class T {
    static int f() { // @W052:O f
        int[] o = {0}; // @W052:D o
        int[] u = o; // @W052:X o tok=o#1
        u[0] = 1;
        return o[0]; // @W052:U:exact:RED/x-read:array_alias_initializer
    }
}
