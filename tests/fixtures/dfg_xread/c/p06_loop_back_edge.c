void use(int);
void f(int o, int k) { // @P06:O f @P06:D o
    while (k-- > 0) {
        use(o); // @P06:U:exact:RED/x-read:loop_back_read_to_read_edge main=exact
        int n = o; // @P06:X o tok=o#1
        use(n);
    }
}
