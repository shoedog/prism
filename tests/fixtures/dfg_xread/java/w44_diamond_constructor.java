import java.util.ArrayList;
class T {
    static int f() { // @W044:O f
        int o = 2; // @W044:D o
        ArrayList<Integer> a = new ArrayList<>(o); // @W044:X o#1
        return o + a.size(); // @W044:U:exact:RED/x-read:diamond_constructor_argument
    }
}
