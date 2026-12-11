class Alias {
    static int later(int o) {
        int u = o;
        int a = 0, b = u++; /*@W01 u#1 gain alias name, no Java row for an update operand (X-UNRECOGNISED): a twin Def(o) is minted on this line */
        return o + a + b;
    }
    static int first(int o) {
        int u = o;
        int n = u++; /*@W02 u#1 present today's def on an alias name: today's twin decision (control) */
        return o + n;
    }
    static int masked(int off, byte[] bytes) {
        int i = off;
        int chunk = bytes[i++] & 0xFF; /*@W03 i#1 gain the guava BaseEncoding.encodeTo shape: a twin Def(off) is minted on this line */
        return chunk + i + off;
    }
}
