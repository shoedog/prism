int f(int o, int q) { // @W002:O f @W002:D o @W002B:O f @W002B:D q
    int (*(*fp)(int o))(int q) = 0; // @W002:N o#1 @W002B:N q#1
    return o + q + (fp != 0); // @W002:U:exact:RED/x-read:nested_prototype_parameter_name @W002B:U:exact:RED/x-read:nested_prototype_parameter_name
}
