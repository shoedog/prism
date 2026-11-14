int t011(int o) { // @T011:O t011 @T011:D o
    const char *s = "o"; // @T011:N o#1
    return o + *s; // @T011:U:exact:RED/x-read:nonuse
}
int t012(int o) { // @T012:O t012 @T012:D o
    int n = 'o'; // @T012:N o#1
    return o + n; // @T012:U:exact:RED/x-read:nonuse
}
int t015(int o) { // @T015:O t015 @T015:D o
    int (*fp)(int o); // @T015:N o#1
    return o + (fp != 0); // @T015:U:exact:RED/x-read:nonuse
}
