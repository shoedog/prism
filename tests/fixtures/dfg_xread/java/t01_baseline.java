class T01Baseline {
    static int t089() { // @T089:O t089
        int o = 1; // @T089:D o
        int n = o + 0; // @T089:X o#1
        return n + o; // @T089:U:exact:RED/x-read:initializer_operand
    }
    static int t089_counterpart() {
        int o = 1;
        int n; n = o + 0;
        return n + o;
    }
}
