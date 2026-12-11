int f(int o) {
    int a = 0, b = (o)++; /*@G01 o#1 grammar parenthesized operand: gain when the tree is update_expression(parenthesized_expression(identifier)) */
    return a + b + o;
}
