class T03Declarations {
    static int g(int x) { return x; }
    static int t090() { // @T090:O t090
        int o = 1;
        int a = o, b = o; // @T090:D b tok=b#1
        return a + b + o; // @T090:U:exact:RED/missing-def:later_declarator
    }
    static int t090_counterpart() {
        int o = 1;
        int a; a = o; int b; b = o;
        return a + b + o;
    }
    static int t091() { // @T091:O t091 @T091B:O t091
        int o = 1;
        int a = 0, b = o++; // @T091:D o tok=o#1 @T091B:D b tok=b#1
        return a + b + o; // @T091:U:exact:RED/missing-def:later_update @T091B:U:exact:RED/missing-def:later_declarator
    }
    static int t091_counterpart() {
        int o = 1;
        int a; a = 0; int b; b = o++;
        return a + b + o;
    }
    static int t094() { // @T094:O t094
        int o = 1; // @T094:D o
        String s = "o"; // @T094:N o#1
        return o + s.length(); // @T094:U:exact:RED/x-read:string_fragment
    }
    static int t095() { // @T095:O t095
        int o = 1; // @T095:D o
        char c = 'o'; // @T095:N o#1
        return o + c; // @T095:U:exact:GREEN/control:char_fragment
    }
    static int t096() { // @T096:O t096
        int o = 1; // @T096:D o
        int n = g(o); // @T096:X o#1
        return n + o; // @T096:U:exact:RED/x-read:call_argument
    }
    static int t096_counterpart() {
        int o = 1;
        int n; n = g(o);
        return n + o;
    }
    static int t098() { // @T098:O t098 @T098B:O t098
        int o = 1; // @T098:D o @T098B:D o
        int n = o > 0 ? // @T098:X o#1 @T098B:K
            o : 0; // @T098B:X o#1
        return n + o; // @T098:U:exact:RED/x-read:ternary_condition @T098B:U:exact:RED/x-read:condition_kills_branch main=killed
    }
    static int t098_counterpart() {
        int o = 1;
        int n; n = o > 0 ? o : 0;
        return n + o;
    }
    static int t099() { // @T099:O t099
        int o = 1;
        int n = o++; // @T099:D o tok=o#1
        return n + o; // @T099:U:exact:GREEN/guard:evaluated_update
    }
    static int t100() { // @T100:O t100
        int o = 1; // @T100:D o
        int n; n = o++;
        return n + o; // @T100:U:exact:PIN/pin:counterpart_update
    }
    static int t110() { // @T110:O t110
        int o = 1; // @T110:D o
        int n; n = o; // @T110:R o#1
        return n + o; // @T110:U:exact:GREEN/control:counterpart
    }
}
