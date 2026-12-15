class T05Scope {
    static int t102() { // @T102:O t102
        int o = 1;
        for (int x : new int[]{o}) { // @T102:D x
            o += x; // @T102:U:absent:PIN/pin:enhanced_for
        }
        return o;
    }
    static int t105() { // @T105:O t105
        int o = 1; // @T105:D o
        java.util.function.IntUnaryOperator l = q -> { // @T105:K
            int z = q + o; // @T105:X o#1 guard=cfg_incomplete
            return z;
        };
        return l.applyAsInt(o); // @T105:U:exact:RED/x-read:outer_owner_killer main=killed
    }
    static void t05apply(java.util.function.IntUnaryOperator f) { f.applyAsInt(1); }
    static int t105_counterpart() {
        int o = 1;
        t05apply(q -> {
            int z = q + o;
            return z;
        });
        return o;
    }
    static int t107() { // @T107:O t107
        int o = 1; // @T107:D o
        java.util.function.IntUnaryOperator l = Math::abs;
        return l.applyAsInt(o); // @T107:U:exact:GREEN/control:method_reference
    }
    static int t108() { // @T108:O t108
        int o = 1; // @T108:D o
        int n = new int[]{o}[0]; // @T108:X o#1
        return o + n; // @T108:U:exact:RED/x-read:array_subscript
    }
    static int t108_counterpart() {
        int o = 1;
        int n; n = new int[]{o}[0];
        return o + n;
    }
    static int t111(int o) { // @T111:O t111 @T111:D o
        int k = 2;
        return o + k; // @T111:U:absent:PIN/pin:java_parameter
    }
    static int t112() { // @T112:O t112
        try { throw new RuntimeException(); } catch (RuntimeException e) { // @T112:D e
            return e.hashCode(); // @T112:U:absent:PIN/pin:java_catch
        }
    }
}
