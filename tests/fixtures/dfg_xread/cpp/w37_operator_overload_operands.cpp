struct S {};
int operator+(int& x, S) { x = 7; return x; }
int f(int o, S s) { // @W037:O f @W037:D o @W037B:O f @W037B:D s
    int n = o + s; // @W037:X o#1 @W037B:X s#1
    (void)s; // @W037B:U:exact:RED/x-read:class_operand_of_overloaded_operator
    return o + n; // @W037:U:exact:RED/x-read:overloaded_operator_write_out_of_model_s11
}
