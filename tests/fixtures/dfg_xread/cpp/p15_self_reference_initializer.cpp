void use(int);
void f(int c) { // @P15:O f @P15:D c
    int x = x; // @P15:N c tok=x#2
    x = c; // @P15:U:exact:RED/x-read:self_reference_twin_of_later_alias main=exact
    use(x);
}
