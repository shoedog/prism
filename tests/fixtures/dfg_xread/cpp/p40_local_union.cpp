void use(int);
void f(int c) { // @P40:O f @P40:D c
    union { int x; int y; };
    x = c; // @P40:U:exact:PIN/pin:local_union_members_inv4
    use(y);
}
