class S03Nested {
    int fld = src() + 1;
    int f;
    static int src() { return 1; }
    static void use(int x) { }
    static void use(Object x) { }
    static int s178() { // @S178:O s178
        int o = src(); // @S178:D o
        use(new Object() { int g = o; }); // @S178:K
        return o; // @S178:U:killed:PIN/pin:anonymous_class_field_twin_call_argument
    }
    static int s179() { // @S179:O s179
        int o = src();
        Object obj = new Object() { int g = o; }; // @S179:D o tok=g#1 @S179B:D obj tok=obj#1
        use(o); // @S179:U:sameline:PIN/pin:anonymous_class_field_twin_declarator
        use(obj); // @S179B:U:exact:GREEN/guard:anonymous_class_declarator
        return 0;
    }
    S03Nested(int o) { // @S180:O S03Nested @S180:D o
        int n = o; // @S180:N o tok=o#1
        use(n);
        use(o); // @S180:U:absent:RED/x-read:constructor_parameter main=absent
    }
    static { int s = src(); int t = s + 1; use(t); use(s); }
    static int s182() { // @S182:O s182
        S03Nested o = new S03Nested(1); // @S182:D o
        S03Nested u = o; // @S182:X o tok=o#1
        u.f = 3; // @S182B:D o.f tok=u.f#1
        use(o.f); // @S182:U:exact:RED/x-read:reference_alias_initializer @S182B:U:alias_unstable:GREEN/guard:reference_alias_field_store
        use(u.f);
        return 0;
    }
}
