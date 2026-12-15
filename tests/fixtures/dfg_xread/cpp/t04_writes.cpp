int t048(int o) { // @T048:O t048
    int a = 0, b = o++; // @T048:D o tok=o#1
    return o + a + b; // @T048:U:exact:RED/missing-def:later_update
}
int t049(int o) { // @T049:O t049
    int n = o++; // @T049:D o tok=o#1
    return o + n; // @T049:U:exact:GREEN/guard:evaluated_update
}
int t050(int o) { // @T050:O t050 @T050:D o
    int n = sizeof(o++); // @T050:X o#1
    return o + n; // @T050:U:exact:RED/x-read:unevaluated_update
}
int t051(int o) { // @T051:O t051
    int n = (o = 3); // @T051:D o tok=o#1
    return o + n; // @T051:U:exact:GREEN/guard:nested_assignment
}
int t052(int o) { // @T052:O t052 @T052:D o
    o++;
    return o; // @T052:U:exact:PIN/pin:standalone_update
}
int t053(int o) { // @T053:O t053 @T053:D o
    int n; n = o + 0; // @T053:R o#1
    return o + n; // @T053:U:exact:GREEN/control:counterpart
}
int t055(int o, int *a) { // @T055:O t055 @T055:D o
    a[o] = 1; // @T055:R o#1
    return o + a[0]; // @T055:U:exact:GREEN/control:subscript_index
}
int t056(int o, int *p) { // @T056:O t056 @T056:D o
    *(p + o) = 1; // @T056:X o#1
    return o + *p; // @T056:U:exact:RED/x-read:scalar_offset
}
int t057(int o, int *p) { // @T057:O t057 @T057:D o
    *(o + p) = 1; // @T057:X o#1
    return o + *p; // @T057:U:exact:RED/x-read:scalar_offset
}
int t050_counterpart(int o) {
    int n; n = sizeof(o++);
    return o + n;
}
