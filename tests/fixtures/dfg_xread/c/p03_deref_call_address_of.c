void use(int);
int *id(int *x) { return x; }
void f(void) { // @P03:O f @P03B:O f
    int o = 0; // @P03B:D o
    *id(&o) = 5; // @P03:D o tok=o#1 @P03B:K
    use(o); // @P03:U:exact:PIN/pin:deref_call_address_of_def_stays_s11 @P03B:U:killed:PIN/pin:deref_call_address_of_real_def_killed_s11
}
