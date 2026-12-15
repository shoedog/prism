typedef unsigned long word;
int builtin(int o) {
    int u = o;
    int a = 0, b = u++; /*@W01 u#1 gain alias name with builtin keyword evidence: C-02 binding write, no twin of o expected */
    return o + a + b;
}
word typedefd(word o) {
    word u = o;
    word a = 0, b = u++; /*@W02 u#1 gain alias name without builtin evidence: C-02 Unsupported, a twin Def(o) is minted on this line */
    return o + a + b;
}
