int t042(int o) { // @T042:O t042 @T042:D o
    const char *s = "o"; // @T042:N o#1
    return o + *s; // @T042:U:exact:RED/x-read:nonuse
}
int t043(int o) { // @T043:O t043 @T043:D o
    int n = 'o'; // @T043:N o#1
    return o + n; // @T043:U:exact:RED/x-read:nonuse
}
int t046(int o) { // @T046:O t046 @T046:D o
    int (*fp)(int o); // @T046:N o#1
    return o + (fp != 0); // @T046:U:exact:RED/x-read:nonuse
}
