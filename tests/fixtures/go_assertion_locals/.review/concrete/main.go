package main

type E struct{}

func (E) M() string { return "E" }

type Base struct{ E }
type D Base
type I = interface{ M() string }
type S = struct{ E }
type Named interface{ M() string }
type DefinedInterface Named

func direct(v any) string                             { return v.(D).M() }
func local(v any) string                              { x, _ := v.(D); return x.M() }
func literal(v any) string                            { x, _ := v.(struct{ E }); return x.M() }
func aliasStruct(v any) string                        { x, _ := v.(S); return x.M() }
func aliasInterface(v any) string                     { x, _ := v.(I); return x.M() }
func definedInterface(v any) string                   { x, _ := v.(DefinedInterface); return x.M() }
func generic[T interface{ M() string }](v any) string { x, _ := v.(T); return x.M() }
func variable(v any) string                           { var x, _ = v.(D); return x.M() }
func main() {
	println(direct(D{}), local(D{}), literal(S{}), aliasStruct(S{}), aliasInterface(E{}), definedInterface(E{}), generic[E](E{}), variable(D{}))
}
