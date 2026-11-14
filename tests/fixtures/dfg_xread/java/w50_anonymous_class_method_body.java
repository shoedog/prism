class T {
    static int f() { // @W050:O f
        int o = 1; // @W050:D o
        Object obj = new Object() { // @W050:K
            int m(int x) {
                int z = x + o; // @W050:X o tok=o#1 guard=cfg_incomplete
                return z;
            }
        };
        return o + (obj == null ? 0 : 1); // @W050:U:exact:RED/x-read:anonymous_class_method_body_capture_read main=killed
    }
}
