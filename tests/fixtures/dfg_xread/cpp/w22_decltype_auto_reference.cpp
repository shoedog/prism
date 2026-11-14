int f(int o) { // @W022:O f @W022:D o
    decltype(auto) r = (o); // @W022:X o tok=o#1
    r = 3;
    return o; // @W022:U:exact:RED/x-read:decltype_auto_reference_stale_exact_out_of_model_s11
}
