class S01DottedInitializers {
    static int src() { return 1; }
    static void use(int x) { }
    static void use(Object x) { }
    static int s147() { // @S147:O s147 @S147B:O s147
        int o = src(); // @S147B:D o
        int a[] = { o, 1 }; // @S147:D a tok=a#1 @S147B:R o#1
        use(a); // @S147:U:exact:RED/missing-def:c_style_array_declarator
        return o; // @S147B:U:exact:GREEN/guard:c_style_array_masked_operand
    }
    static int s149() { // @S149:O s149
        int o = 1; // @S149:D o
        String s = "o" + o; // @S149:N o#1 @S149:R o#2 guard_main=sameline guard_fixed=exact
        System.out.println(s);
        return o; // @S149:U:exact:RED/x-read:string_concatenation
    }
    static int s166() { // @S166:O s166
        int o = src(); // @S166:D o
        int[] a = new int[o]; // @S166:X o#1
        use(a[0]);
        return o; // @S166:U:exact:RED/x-read:array_creation_size
    }
    static int s174(int[] arr) { // @S174:O s174 @S174B:O s174 @S174C:O s174
        double d = 1.5; // @S174:D d tok=d#1
        String s = "a.b"; // @S174B:D s tok=s#1
        int n = arr.length; // @S174C:D n tok=n#1
        use(d); // @S174:U:exact:RED/missing-def:float_literal_dot
        use(s); // @S174B:U:exact:RED/missing-def:string_literal_dot
        use(n); // @S174C:U:exact:RED/missing-def:field_access_dot
        return 0;
    }
    static int s176() { // @S176:O s176
        int o = 1; // @S176:D o
        int[] arr = {1, 2};
        int n = arr.length + o; // @S176:R o#1
        use(n);
        return o; // @S176:U:exact:GREEN/guard:field_access_masked_operand
    }
    static int s177() { // @S177:O s177
        int o = 1; // @S177:D o
        int[] arr = {1, 2};
        int n = arr[o]; // @S177:R o#1
        use(n);
        return o; // @S177:U:exact:GREEN/guard:array_index_masked_operand
    }
}
