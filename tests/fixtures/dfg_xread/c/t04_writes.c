int t017(int o) { // @T017:O t017
    int a = 0, b = o++; // @T017:D o tok=o#1
    return o + a + b; // @T017:U:exact:RED/missing-def:later_update
}
int t018(int o) { // @T018:O t018
    int n = o++; // @T018:D o tok=o#1
    return o + n; // @T018:U:exact:GREEN/guard:evaluated_update
}
int t019(int o) { // @T019:O t019 @T019:D o
    int n = sizeof(o++); // @T019:X o#1
    return o + n; // @T019:U:exact:RED/x-read:unevaluated_update
}
int t020(int o) { // @T020:O t020
    int n = (o = 3); // @T020:D o tok=o#1
    return o + n; // @T020:U:exact:GREEN/guard:nested_assignment
}
int t021(int o) { // @T021:O t021 @T021:D o
    o++;
    return o; // @T021:U:exact:PIN/pin:standalone_update
}
int t022(int o) { // @T022:O t022 @T022:D o
    int n; n = o + 0; // @T022:R o#1
    return o + n; // @T022:U:exact:GREEN/control:counterpart
}
int t024(int o, int *a) { // @T024:O t024 @T024:D o
    a[o] = 1; // @T024:R o#1
    return o + a[0]; // @T024:U:exact:GREEN/control:subscript_index
}
int t025(int o, int *p) { // @T025:O t025 @T025:D o
    *(p + o) = 1; // @T025:X o#1
    return o + *p; // @T025:U:exact:RED/x-read:scalar_offset
}
int t026(int o, int *p) { // @T026:O t026 @T026:D o
    *(o + p) = 1; // @T026:X o#1
    return o + *p; // @T026:U:exact:RED/x-read:scalar_offset
}
int t019_counterpart(int o) {
    int n; n = sizeof(o++);
    return o + n;
}
