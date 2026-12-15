int f(int *p, int i, int j, int v) { // @W007:O f @W007B:O f @W007C:O f
    *(p + (i = j)) = v; // @W007:D j tok=j#1 @W007B:D i tok=i#1 @W007C:D p tok=p#1
    return i + j + *p; // @W007:U:exact:PIN/pin:deref_target_assignment_operand_not_reached_by_plus_only_s11 @W007B:U:exact:PIN/pin:deref_target_nested_assignment_own_write @W007C:U:exact:PIN/pin:deref_target_pointer_proxy
}
