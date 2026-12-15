void use(int *);
void f(int *o) { // @P16:O f @P16:D o
    int *u = 0;
    int *n = u; // @P16:N o tok=u#1
    use(o); // @P16:U:exact:RED/x-read:alias_read_twin_of_target main=exact
    u = o;
    use(u);
    use(n);
}
