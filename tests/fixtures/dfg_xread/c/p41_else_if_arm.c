void use(int);
void f(int c, int d) { // @P41:O f
    int o = 0; // @P41:D o
    if (c) {
        o = 1;
    } else if (d) {
        int n = o; // @P41:X o tok=o#1
        use(o); // @P41:U:exact:RED/x-read:else_if_arm_read_to_read
        use(n);
    }
}
