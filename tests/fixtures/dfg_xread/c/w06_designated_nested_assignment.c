struct S { int v; };
int f(int o, int q) { // @W006:O f @W006:D o @W006B:O f @W006B:D q
    struct S s = {.v = (o = q)}; // @W006:K @W006B:R q#1
    return o + q + s.v; // @W006:U:killed:GREEN/guard:designated_nested_assignment_own_capture @W006B:U:exact:GREEN/guard:designated_nested_assignment_value_read
}
