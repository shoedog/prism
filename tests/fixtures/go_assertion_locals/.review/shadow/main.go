package main

type Need interface{ N() }
type Want interface{ M() string }
type A struct{}

func (A) N()        {}
func (A) M() string { return "A" }

type B struct{}

func (B) M() string { return "B" }
func shadowBuiltin() string {
	type any interface{ N() }
	var v any = A{}
	return func() string { x, _ := v.(Want); return x.M() }()
}
func shadowTarget(v Need) string {
	x, _ := v.(Want)
	type Want int
	_ = Want(0)
	return x.M()
}
func shadowNamed() string {
	type Need interface{ M() string }
	var v Need = B{}
	return func() string { x, _ := v.(Want); return x.M() }()
}

func generic[T interface{ M() string }](v any) string {
	x, _ := v.(T)
	return x.M()
}
func main() { println(shadowNamed(), shadowBuiltin(), shadowTarget(A{}), generic[B](B{})) }
