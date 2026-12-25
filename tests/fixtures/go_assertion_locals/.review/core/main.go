package main

type Need interface{ N() }
type Want interface{ M() string }
type Good struct{}

func (Good) N()        {}
func (Good) M() string { return "good" }

type Other struct{}

func (Other) M() string { return "other" }

func receive(v Need, ch chan Want) string {
	x, _ := v.(Want)
	select {
	case x = <-ch:
	}
	return x.M()
}
func rangeWrite(v Need, ys []Want) string {
	x, _ := v.(Want)
	for _, x = range ys {
	}
	return x.M()
}
func redeclare(v Need) string {
	x, _ := v.(Want)
	x, y := Want(Other{}), 0
	_ = y
	return x.M()
}
func labelled(v Need) string {
	x, _ := v.(Want)
	goto L
L:
	(x) = Other{}
	return x.M()
}
func closed(v Need) string {
	x, _ := v.(Want)
	func() { x = Other{} }()
	return x.M()
}
func parens(v Need) string {
	x, _ := (v.(Want))
	return x.M()
}
func address(v Need) string {
	x, _ := v.(Want)
	*(&(x)) = Other{}
	return x.M()
}
func empty(v interface{}) string {
	x, _ := v.(Want)
	return x.M()
}
func bareAny(v any) string {
	x, _ := v.(Want)
	return x.M()
}
func chain(v Need) string {
	x, _ := v.(Want)
	return (x).M()
}

type Has struct{ V Need }

func (h Has) direct() string { return h.V.(Want).M() }
func (h Has) local() string  { x, _ := h.V.(Want); return x.M() }

type NImpl struct{}

func (NImpl) N() {}

type Mix struct{ Other }

func (Mix) N()            {}
func (Mix) M() string     { return "mix" }
func field(v Need) string { return v.(Want).M() }
func anon(v Need) string  { return v.(Want).M() }
func (h Has) narrowedRange(xs []Need) string {
	for _, v := range xs {
		return v.(Want).M()
	}
	return ""
}
func main() {
	c := make(chan Want, 1)
	c <- Other{}
	println(receive(Good{}, c), rangeWrite(Good{}, []Want{Other{}}), redeclare(Good{}), labelled(Good{}), closed(Good{}), address(Good{}))
	println(empty(Other{}), bareAny(Other{}), parens(Good{}), chain(Good{}))
	println(Has{Good{}}.direct(), Has{Good{}}.local(), field(Mix{}))
	println(Has{Good{}}.narrowedRange([]Need{struct {
		Other
		NImpl
	}{}}))
}
