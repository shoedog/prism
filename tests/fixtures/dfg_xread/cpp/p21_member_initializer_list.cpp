void use(int);
struct K {
    int v, w;
    K(int o) : v(o), w(o + 1) { // @P21:O K @P21:D o
        use(o); // @P21:U:exact:GREEN/control:member_initializer_list_reads_have_no_def
        use(v);
    }
};
