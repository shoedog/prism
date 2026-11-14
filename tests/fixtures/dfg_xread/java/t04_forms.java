class T04Forms {
    static int t093() { // @T093:O t093
        int o = 1; // @T093:D o
        int[] a = {o, 1}; // @T093:X o#1
        return o + a[0]; // @T093:U:exact:RED/x-read:array_element
    }
    static int t101() { // @T101:O t101
        int o = 1; // @T101:D o
        for (int i = o; i < 3; i++) { // @T101:X o tok=o#1
            o += i;
        }
        return o; // @T101:U:exact:RED/x-read:for_initializer
    }
    static int t101_counterpart() {
        int o = 1;
        int i; for (i = o; i < 3; i++) o += i;
        return o;
    }
    static int t104() { // @T104:O t104
        int o = 1; // @T104:D o
        int n = switch (o) { case 1 -> o; default -> 0; }; // @T104:R o#1 @T104:N o#1 @T104:N o#2
        return n + o; // @T104:U:exact:GREEN/control:switch_selector
    }
    static int t104_counterpart() {
        int o = 1;
        int n; n = switch (o) { case 1 -> o; default -> 0; };
        return n + o;
    }
    static int t106() { // @T106:O t106
        int o = 1; // @T106:D o
        java.util.function.IntSupplier l = () -> o; // @T106:R o#1 guard=cfg_incomplete @T106:N o#1
        return l.getAsInt() + o; // @T106:U:exact:GREEN/control:lambda_body
    }
    static int t109() { // @T109:O t109
        int o = 1; // @T109:D o
        int n = o; // @T109:X o tok=o#1
        o = 4; // @T109:K
        return n + o; // @T109:U:killed:RED/x-read:real_later_kill
    }
    static int t109_counterpart() {
        int o = 1;
        int n; n = o;
        o = 4;
        return n + o;
    }
    static int t114() { // @T114:O t114
        int o = 1; // @T114:D o
        java.util.List<Integer> n = java.util.List.of(o); // @T114:R o#1 @T114:N o#1
        return o + n.size(); // @T114:U:exact:GREEN/control:generic_call
    }
    static int t114_counterpart() {
        int o = 1;
        java.util.List<Integer> n; n = java.util.List.of(o);
        return o + n.size();
    }
}
