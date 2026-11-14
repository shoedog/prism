import java.util.function.IntSupplier;
class T {
    static int f() { // @W043:O f @W043B:O f
        Integer o = 1; // @W043:D o @W043B:D o
        Integer u = o; // @W043:X o tok=o#1 @W043B:K
        IntSupplier g = u::intValue; // @W043B:N o tok=u#1
        return o + g.getAsInt(); // @W043:U:exact:RED/x-read:method_reference_receiver_chain @W043B:U:exact:RED/x-read:method_reference_receiver_twin main=killed
    }
}
