import java.util.function.IntFunction;
class T {
    static void take(IntFunction<int[]> g) {}
    static void f() { // @W051:O f
        IntFunction<int[]> maker = int[]::new; // @W051:D maker tok=maker#1
        take(maker); // @W051:U:exact:GREEN/guard:array_constructor_reference_declared_name
    }
}
