class Paren {
    static int f(int o) {
        int a = 0, b = (o)++; /*@G01 o#1 absent: Java admits a direct identifier operand only. Grouping around the operand prevents an S5 gain. */
        return a + b + o;
    }
}
