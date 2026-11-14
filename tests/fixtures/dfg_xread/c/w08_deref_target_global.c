int g;
int f(int *p) { // @W008:O f @W008B:O f
    *(p + g) = 1; // @W008:D g tok=g#1 @W008B:D p tok=p#1
    return g + *p; // @W008:U:exact:PIN/pin:deref_target_global_scalar_a4 @W008B:U:exact:PIN/pin:deref_target_pointer_proxy
}
