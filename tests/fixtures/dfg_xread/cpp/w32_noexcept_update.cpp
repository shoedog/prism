int f(int o) { // @W032:O f @W032:D o
    bool b = noexcept(o = 2) && noexcept(o++); // @W032:K
    return o + b; // @W032:U:exact:GREEN/control:noexcept_operands_leave_the_parameter_o_reaching
}
