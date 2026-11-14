class T02Scalar {
    static int t092() { // @T092:O t092
        int o = 1; // @T092:D o
        var n = o; // @T092:X o tok=o#1
        return n + o; // @T092:U:exact:RED/x-read:scalar_initializer
    }
    static int t092_counterpart() {
        int o = 1;
        int n; n = o;
        return n + o;
    }
    static int t097() { // @T097:O t097
        int o = 1; // @T097:D o
        int n = (int)(long)o; // @T097:X o#1
        return n + o; // @T097:U:exact:RED/x-read:scalar_initializer
    }
    static int t097_counterpart() {
        int o = 1;
        int n; n = (int)(long)o;
        return n + o;
    }
    static int t103() { // @T103:O t103
        int o = 1; // @T103:D o
        final int n = o; // @T103:X o tok=o#1
        return n + o; // @T103:U:exact:RED/x-read:scalar_initializer
    }
    static int t103_counterpart() {
        int o = 1;
        int n; n = o;
        return n + o;
    }
    static int t113() { // @T113:O t113
        int o = 1; // @T113:D o
        @Deprecated int n = o; // @T113:X o tok=o#1
        return n + o; // @T113:U:exact:RED/x-read:scalar_initializer
    }
    static int t113_counterpart() {
        int o = 1;
        int n; n = o;
        return n + o;
    }
}
