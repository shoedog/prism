class T {
    static int f() { // @W042:O f
        int o = 1; // @W042:D o
        var a = new int[]{o++}; // @W042:K
        return a[0] + o; // @W042:U:killed:GREEN/guard:array_creation_evaluated_update_stays_a_def
    }
}
