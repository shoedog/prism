class Updates {
    int field;
    static int g(int x) { return x; }

    static int later(int o) {
        int a = 0, b = o--; /*@A01 o#1 gain later declarator, postfix */
        int c = 0, d = ++o; /*@A02 o#1 gain later declarator, prefix */
        return a + b + c + d;
    }

    static int masked(int o, int i, int[] arr, String s) {
        int a = arr[i++]; /*@A03 i#1 gain first declarator: the legacy walk stops at the array access */
        char ch = s.charAt(i++); /*@A04 i#1 gain first declarator: the dot masks the legacy walk */
        int n = g(o++); /*@C01 o#1 present first declarator, already reached */
        return a + ch + n + o;
    }

    static int forInit(int o) {
        int t = 0;
        for (int i = 0, j = o++; i < j; i++) { /*@A05 o#1 gain for-init later declarator */ /*@C02 i#3 absent the for update clause is not inside a declaration */
            t += i;
        }
        return t + o;
    }

    static int creation(int o) {
        int[] a = null, b = new int[o++]; /*@A06 o#1 gain array dimension, later declarator */
        int[] c = null, d = new int[]{o--}; /*@A07 o#1 gain array initializer, later declarator */
        return a == null && c == null ? b.length + d.length + o : 0;
    }

    int member() {
        int a = 0, b = field++; /*@A08 field#1 gain bare implicit member (decision 12.3) */
        int c = 0, d = this.field++; /*@C03 field#1 absent path update keeps today's contributions (none) */
        return a + b + c + d;
    }

    static int lambdaInit() {
        java.util.function.IntSupplier s0 = () -> 0, s1 = () -> { int k = 0; k++; return k; }; /*@A09 k#2 gain update statement in an initializer lambda, later declarator */
        java.util.function.IntSupplier s2 = () -> { int q = 0; q++; return q; }; /*@A10 q#2 gain same in a first declarator: the arrow masks the legacy walk */
        return s0.getAsInt() + s1.getAsInt() + s2.getAsInt();
    }

    static int anonymous(int o) {
        Object x = null, y = new Object() {
            int m(int v) {
                v++; /*@C04 v#1 absent the carrier stops at the anonymous-class method (open question Q1) */
                int p = 0, q = v--; /*@A11 v#1 gain the method's own declaration is a carrier */
                return p + q + v;
            }
        };
        return o + (x == y ? 0 : 1);
    }

    static int controls(int o, int i, int[] arr) {
        o++; /*@C05 o#1 absent standalone update (#839) */
        ++arr[i]; /*@C06 arr#1 absent standalone path update */
        g(arr[i++]); /*@C07 i#1 absent update in an expression statement */
        int a = 0, b = ++arr[i]; /*@C08 arr#1 absent path update keeps today's contributions (none) */
        int c = o--, z; /*@C09 o#1 present first declarator, already reached */ /*@C10 z#1 absent a later uninitialized sibling gets no def */
        int e = 0, f = arr[i++], y; /*@A12 i#1 gain plain update inside an index, later declarator */ /*@C11 y#1 absent a later uninitialized sibling gets no def */
        return a + b + c + e + f + o;
    }
}
