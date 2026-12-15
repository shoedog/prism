void use(float);
void f(unsigned bits) { // @P01:O f @P01B:O f
    float fv = 1.0f; // @P01B:D fv
    *(unsigned *)&fv = bits; // @P01:D fv tok=fv#1 @P01B:K
    use(fv); // @P01:U:exact:PIN/pin:pun_store_def_stays_s11 @P01B:U:killed:PIN/pin:pun_store_real_def_killed_s11
}
