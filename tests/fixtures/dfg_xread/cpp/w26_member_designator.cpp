struct S { int o; };
int f(int o) { // @W026:O f @W026:D o
    int S::*pm = &S::o; // @W026:N o#1
    return o + (pm != nullptr); // @W026:U:exact:RED/x-read:qualified_member_designator
}
