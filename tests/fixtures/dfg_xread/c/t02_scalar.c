int g(int);
int t002(int o) { // @T002:O t002 @T002:D o
    int n = o; // @T002:X o tok=o#1
    return o + n; // @T002:U:exact:RED/x-read:scalar_initializer
}
int t002_counterpart(int o) {
    int n; n = o;
    return o + n;
}
int t003(int o) { // @T003:O t003 @T003:D o
    int n = (int)o; // @T003:X o#1
    return o + n; // @T003:U:exact:RED/x-read:scalar_initializer
}
int t003_counterpart(int o) {
    int n; n = (int)o;
    return o + n;
}
int t004(int o) { // @T004:O t004 @T004:D o
    int n = o ? 1 : 0; // @T004:X o#1
    return o + n; // @T004:U:exact:RED/x-read:scalar_initializer
}
int t004_counterpart(int o) {
    int n; n = o ? 1 : 0;
    return o + n;
}
int t005(int o) { // @T005:O t005 @T005:D o
    int n = 1 ? o : 0; // @T005:X o#1
    return o + n; // @T005:U:exact:RED/x-read:scalar_initializer
}
int t005_counterpart(int o) {
    int n; n = 1 ? o : 0;
    return o + n;
}
int t006(int o) { // @T006:O t006 @T006:D o
    int n = (o, 1); // @T006:X o tok=o#1
    return o + n; // @T006:U:exact:RED/x-read:scalar_initializer
}
int t006_counterpart(int o) {
    int n; n = (o, 1);
    return o + n;
}
int t007(int o) { // @T007:O t007 @T007:D o
    int n = sizeof(o); // @T007:X o#1
    return o + n; // @T007:U:exact:RED/x-read:scalar_initializer
}
int t007_counterpart(int o) {
    int n; n = sizeof(o);
    return o + n;
}
int t008(int o) { // @T008:O t008 @T008:D o
    int n = &o != 0; // @T008:X o#1
    return o + n; // @T008:U:exact:RED/x-read:scalar_initializer
}
int t008_counterpart(int o) {
    int n; n = &o != 0;
    return o + n;
}
int t009(int o) { // @T009:O t009 @T009:D o
    int n = g(o); // @T009:X o#1
    return o + n; // @T009:U:exact:RED/x-read:scalar_initializer
}
int t009_counterpart(int o) {
    int n; n = g(o);
    return o + n;
}
