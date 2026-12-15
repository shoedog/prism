int f(int o) { // @W020:O f @W020:D o @W020B:O f
    int& r = o; // @W020:X o tok=o#1 @W020B:D r
    int n = r + 0; // @W020B:X r tok=r#1
    r = 5; // @W020:K @W020B:U:exact:RED/x-read:reference_read_fabricated_def
    return o + n; // @W020:U:killed:RED/x-read:reference_binding_target_twin_keeps_a_kill
}
