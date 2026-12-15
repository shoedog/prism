struct S {
    int v;
    S(int o) : v(o) { // @W033:O S @W033:D o
        int n = o; // @W033:X o tok=o#1
        (void)n;
        (void)o; // @W033:U:exact:RED/x-read:ctor_body_read_beside_member_initializer
    }
};
