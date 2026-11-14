class T {
    static int f() { // @W047:O f @W047B:O f
        int o = 1; // @W047:D o
        int n = switch (o) { // @W047:K @W047B:D n tok=n#1
            case 0 -> { o = 2; yield o; }
            default -> o;
        };
        return n + o; // @W047:U:killed:GREEN/guard:switch_arrow_assignment_own_capture @W047B:U:exact:RED/missing-def:switch_arrow_text_hides_name
    }
}
