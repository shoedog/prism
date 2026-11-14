int f(int *p, int *i) { // @W009:O f @W009B:O f
    int z = 0;
    {
        int i = 1; // @W009B:D i
        *(p + i) = 2; // @W009:D i tok=i#1 @W009B:K
        z = i; // @W009:U:exact:PIN/pin:deref_target_offset_shadows_pointer_parameter @W009B:U:killed:PIN/pin:deref_target_offset_shadows_pointer_parameter
    }
    return z + *i;
}
