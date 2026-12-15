import java.util.function.IntUnaryOperator;
class T {
    static int f() { // @W049:O f @W049B:O f
        int o = 1; // @W049B:D o
        IntUnaryOperator r = (var x) -> x + o; // @W049:D r tok=r#1
        return o + r.applyAsInt(1); // @W049:U:exact:RED/missing-def:lambda_arrow_text_hides_name @W049B:U:exact:GREEN/guard:lambda_capture_read_has_no_def
    }
}
