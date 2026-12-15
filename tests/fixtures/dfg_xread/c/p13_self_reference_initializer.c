void use(int);
void f(int c) { // @P13:O f @P13:D c
    int x = x; // @P13:N c tok=x#2
    x = c; // @P13:U:exact:RED/x-read:self_reference_twin_of_later_alias main=exact
    use(x);
}
