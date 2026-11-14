int g(int);
int t033(int o) { // @T033:O t033 @T033:D o
    int n = o; // @T033:X o tok=o#1
    return o + n; // @T033:U:exact:RED/x-read:scalar_initializer
}
int t033_counterpart(int o) {
    int n; n = o;
    return o + n;
}
int t034(int o) { // @T034:O t034 @T034:D o
    int n = (int)o; // @T034:X o#1
    return o + n; // @T034:U:exact:RED/x-read:scalar_initializer
}
int t034_counterpart(int o) {
    int n; n = (int)o;
    return o + n;
}
int t035(int o) { // @T035:O t035 @T035:D o
    int n = o ? 1 : 0; // @T035:X o#1
    return o + n; // @T035:U:exact:RED/x-read:scalar_initializer
}
int t035_counterpart(int o) {
    int n; n = o ? 1 : 0;
    return o + n;
}
int t036(int o) { // @T036:O t036 @T036:D o
    int n = 1 ? o : 0; // @T036:X o#1
    return o + n; // @T036:U:exact:RED/x-read:scalar_initializer
}
int t036_counterpart(int o) {
    int n; n = 1 ? o : 0;
    return o + n;
}
int t037(int o) { // @T037:O t037 @T037:D o
    int n = (o, 1); // @T037:X o tok=o#1
    return o + n; // @T037:U:exact:RED/x-read:scalar_initializer
}
int t037_counterpart(int o) {
    int n; n = (o, 1);
    return o + n;
}
int t038(int o) { // @T038:O t038 @T038:D o
    int n = sizeof(o); // @T038:X o#1
    return o + n; // @T038:U:exact:RED/x-read:scalar_initializer
}
int t038_counterpart(int o) {
    int n; n = sizeof(o);
    return o + n;
}
int t039(int o) { // @T039:O t039 @T039:D o
    int n = &o != 0; // @T039:X o#1
    return o + n; // @T039:U:exact:RED/x-read:scalar_initializer
}
int t039_counterpart(int o) {
    int n; n = &o != 0;
    return o + n;
}
int t040(int o) { // @T040:O t040 @T040:D o
    int n = g(o); // @T040:X o#1
    return o + n; // @T040:U:exact:RED/x-read:scalar_initializer
}
int t040_counterpart(int o) {
    int n; n = g(o);
    return o + n;
}
