class T {
    static int f() { // @W045:O f
        int o = 1; // @W045:D o
        int[] a = new int[o++]; // @W045:K
        return a.length + o; // @W045:U:killed:GREEN/guard:array_dimension_evaluated_update_stays_a_def
    }
}
