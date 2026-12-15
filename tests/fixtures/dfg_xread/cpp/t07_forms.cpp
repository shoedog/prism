int t075(int o) { // @T075:O t075 @T075:D o
    auto n = o; // @T075:X o tok=o#1
    return n + o; // @T075:U:exact:RED/x-read:auto_initializer
}
int t075_counterpart(int o) {
    int n; n = o;
    return n + o;
}
int t076(int o) { // @T076:O t076 @T076:D o
    int n(o); // @T076:N o#1
    return n + o; // @T076:U:exact:RED/x-read:vexing_parse_direct_init
}
int t076_counterpart(int o) {
    int n; n = o;
    return n + o;
}
int t077(int o) { // @T077:O t077 @T077:D o
    int n{o}; // @T077:X o#1
    return n + o; // @T077:U:exact:RED/x-read:brace_initializer
}
int t078(int o) { // @T078:O t078 @T078:D o
    if (int n = o) return n; // @T078:R o#1
    return o; // @T078:U:exact:GREEN/control:condition_declaration
}
int t079(int o) { // @T079:O t079 @T079:D o
    int *p = new int(o); // @T079:X o#1
    int n = *p; delete p; return o + n; // @T079:U:exact:RED/x-read:new_argument
}
int t079_counterpart(int o) {
    int *p; p = new int(o);
    int n = *p; delete p; return o + n;
}
int t086(int o) { // @T086:O t086 @T086:D o
    int n = noexcept(o++); // @T086:X o#1
    return o + n; // @T086:U:exact:RED/x-read:noexcept_update
}
int t086_counterpart(int o) {
    int n; n = noexcept(o++);
    return o + n;
}
int t087(int o) { // @T087:O t087 @T087:D o
    int n = sizeof(decltype(o++)); // @T087:X o#1
    return o + n; // @T087:U:exact:RED/x-read:decltype_update
}
int t087_counterpart(int o) {
    int n; n = sizeof(decltype(o++));
    return o + n;
}
