int f(int *p, int *q) { // @W021:O f @W021:D p
    int *&r = p; // @W021:X p tok=p#1
    r = q;
    *r = 2;
    return *p; // @W021:U:exact:RED/x-read:pointer_reference_initializer
}
