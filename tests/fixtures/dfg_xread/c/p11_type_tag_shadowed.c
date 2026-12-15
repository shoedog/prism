struct node { int v; };
void use(int);
void f(int node) { // @P11:O f @P11:D node
    int n = (int)sizeof(struct node); // @P11:N node#1
    use(node); // @P11:U:exact:RED/x-read:struct_tag_named_like_parameter
    use(n);
}
