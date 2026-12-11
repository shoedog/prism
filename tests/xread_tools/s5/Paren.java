class Paren {
    static int f(int o) {
        int a = 0, b = (o)++; /*@G01 o#1 grammar parenthesized operand: gain when the tree has no ERROR and the operand strips to an identifier */
        return a + b + o;
    }
}
