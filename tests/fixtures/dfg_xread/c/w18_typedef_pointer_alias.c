typedef int *P;
int f(P o) { // @W018:O f @W018:D o
    P u = o; // @W018:X o tok=o#1
    u = 0;
    return o != 0; // @W018:U:exact:RED/x-read:typedef_pointer_alias_initializer
}
