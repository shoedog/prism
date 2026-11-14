void use(int);
void f(int o, int x) { // @P30:O f @P30:D o @P30A:O f @P30A:D x @P30B:O f @P30B:D x @P30C:O f @P30C:D o
    auto l = [&](int x) -> int { return x + o; };
    use(x); // @P30A:U:exact:GREEN/control:lambda_with_trailing_return_is_masked
    use(o); // @P30:U:exact:GREEN/control:lambda_with_trailing_return_is_masked
    auto m = [&](int x) { return x + o; }; // @P30B:N x#1 @P30C:X o#1 guard=cfg_incomplete
    use(x); // @P30B:U:exact:RED/x-read:lambda_parameter_name
    use(o); // @P30C:U:exact:RED/x-read:lambda_body_capture_read
    use(l(1) + m(1));
}
