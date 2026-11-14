void use(int);
void f(void) { // @P02:O f @P02B:O f
    int o = 1; // @P02B:D o
    *&o = 5; // @P02:D o tok=o#1 @P02B:K
    use(o); // @P02:U:exact:PIN/pin:deref_address_of_def_stays_s11 @P02B:U:killed:PIN/pin:deref_address_of_real_def_killed_s11
}
