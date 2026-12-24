// Package app has one function per form that declares a name in Go, and per block that ends its scope.
//
// Each line with a call `x.M()` says which method go/types binds: `// want A` when prism has to
// give that edge alone, Exact; `// go A` when prism may give no type (no other method Exact);
// `// open A` when prism has to give no Exact edge.
package app

import "example.test/kit/v2"

type own struct{}

type alias = kit.J

type defined kit.J

func (o own) M() int { return 0 }

var pv *kit.A

func param(x *kit.B) {
	x.M() // want B
	{
		x := kit.GetA()
		x.M() // want A
	}
	x.M() // want B
}

func closureParam() {
	x := kit.GetA()
	f := func(x *kit.B) {
		x.M() // want B
	}
	f(nil)
	x.M() // want A
}

func closureResult() {
	x := kit.GetA()
	f := func() (x *kit.B) {
		x.M() // want B
		return x
	}
	f()
	x.M() // want A
}

func namedResult() (x *kit.B) {
	x.M() // want B
	return x
}

func namedResultReused() (x kit.I) {
	x, err := kit.TryB()
	_ = err
	x.M() // go I
	return x
}

func parameterReused(x kit.I) {
	x, err := kit.TryB()
	_ = err
	x.M() // go I
}

func capture() {
	x := kit.GetA()
	func() {
		x.M() // want A
	}()
}

func nested(b bool) {
	x := kit.GetA()
	if b {
		x := kit.GetB()
		x.M() // want B
		{
			x := kit.GetA()
			x.M() // want A
		}
		x.M() // want B
	}
	x.M() // want A
}

func ifInit(b bool) {
	x := kit.GetA()
	if x := kit.GetB(); b {
		x.M() // want B
	} else if x.M() > 0 { // want B
		x.M() // want B
	} else {
		x.M() // want B
	}
	x.M() // want A
}

func forInit() {
	x := kit.GetA()
	for x := kit.GetB(); x.M() > 0; { // want B
		x.M() // want B
	}
	x.M() // want A
}

func rangeVar(list []*kit.B) {
	x := kit.GetA()
	for _, x := range list {
		x.M() // go B
	}
	x.M() // want A
}

func rangeHeader() {
	x := kit.GetA()
	for range x.M() { // want A
		x := kit.GetB()
		x.M() // want B
	}
}

func switchInit(n int) {
	x := kit.GetA()
	switch x := kit.GetB(); n {
	case x.M(): // want B
		x.M() // want B
	default:
		x.M() // want B
	}
	x.M() // want A
}

func switchClauses(n int) {
	x := kit.GetA()
	switch n {
	case 1:
		x := kit.GetB()
		x.M() // want B
	case x.M(): // want A
		x.M() // want A
	default:
		x := kit.GetB()
		x.M() // want B
	}
	x.M() // want A
}

func switchDefaultFirst(n int) {
	{
		pv := kit.GetA()
		_ = pv
	}
	switch {
	default:
		pv := kit.GetB()
		pv.M() // want B
	case n > 0:
		pv.M() // want A
	}
	pv.M() // want A
}

func typeSwitch(v kit.I) {
	x := kit.GetA()
	switch x := v.(type) {
	case *kit.B:
		x.M() // go B
	default:
		x.M() // go I
	}
	x.M() // want A
}

func selectReceive(ch chan *kit.B) {
	x := kit.GetA()
	select {
	case x := <-ch:
		x.M() // go B
	case x, ok := <-ch:
		_ = ok
		x.M() // go B
	}
	x.M() // want A
}

func selectDefault(ch chan int) {
	select {
	case <-ch:
	default:
		x := kit.GetA()
		x.M() // want A
	}
	x := kit.GetB()
	x.M() // want B
}

func selectDefaultPackageVar() {
	{
		pv := kit.GetA()
		_ = pv
	}
	select {
	default:
		pv := kit.GetB()
		_ = pv
	}
	pv.M() // want A
}

func labeled() {
	x := kit.GetA()
	goto L
L:
	x.M() // want A
	{
		x := kit.GetB()
		x.M() // want B
	}
}

func variables() {
	x := kit.GetA()
	{
		var x *kit.B
		x.M() // want B
	}
	{
		var (
			n int
			x = kit.B{}
		)
		_ = n
		x.M() // want B
	}
	{
		var x, y *kit.B
		_ = y
		x.M() // want B
	}
	x.M() // want A
}

func constant() {
	x := kit.GetA()
	{
		const x kit.K = 1
		x.M() // go K
	}
	x.M() // want A
}

func initializer() {
	x := kit.GetA()
	{
		x := kit.B{N: x.M()} // want A
		x.M()                // want B
	}
	{
		x := kit.GetB().N + x.M() // want A
		_ = x
	}
	{
		var x = kit.B{N: x.M()} // want A
		x.M()                   // want B
	}
}

func assigned(y *kit.A) {
	x := kit.GetA()
	x = y
	x.M() // want A
}

func literals() {
	x := &kit.A{}
	x.M() // want A
	{
		x := &kit.B{}
		x.M() // want B
	}
	x, err := kit.TryA()
	_ = err
	x.M() // want A
}

func reused() {
	x, err := kit.TryB()
	x.M() // want B
	x, n := kit.TryB()
	_, _ = err, n
	x.M() // want B
}

func second() {
	_, x := kit.TwoB()
	x.M() // go B
	{
		x := kit.GetA()
		x.M() // want A
	}
	x.M() // go B
}

func shadowedQualifier() {
	kit := kit.Host{}
	x := kit.Factory()
	x.M() // go A
}

func variableNotMethod() {
	x := kit.Factory()
	x.M() // go B
}

func makeA() *kit.A { return nil }

func bareCall() {
	x := makeA()
	x.M() // want A
}

func bareLocal(makeA func() *kit.B) {
	x := makeA()
	x.M() // go B
	{
		makeA := func() own { return own{} }
		x := makeA()
		x.M() // go own
	}
}

func bareLocalConstructor() {
	Newown := func() *kit.B { return kit.GetB() }
	x := Newown()
	x.M() // go B
}

func switchSameName(x kit.J) {
	switch x := x.(type) {
	case kit.I:
		_ = x
	default:
		x.M() // want B
	}
}

func switchOtherOperand(v kit.J) {
	x := kit.GetA()
	switch x := v.(type) {
	case nil:
		x.M() // want B
	case *kit.B, interface{ Third() }:
		x.M() // want B
	case kit.I:
		x.M() // go I
	default:
		x.M() // want B
	}
	x.M() // want A
}

func switchOfSwitch(v kit.J) {
	switch y := v.(type) {
	case nil:
	default:
		switch x := y.(type) {
		default:
			x.M() // want B
		}
	}
}

func switchOfCall() {
	x := kit.GetA()
	switch x := kit.GetJ().(type) {
	default:
		x.M() // go B
	}
	x.M() // want A
}

func (x own) hidden(bs []*kit.B) {
	x.M() // want own
	func(x *kit.B) {
		x.M() // want B
	}(bs[0])
	{
		x := kit.GetA()
		x.M() // want A
	}
	for _, x := range bs {
		x.M() // go B
	}
	if x, ok := any(bs).(*kit.B); ok {
		x.M() // go B
	}
	x.M() // want own
}

func likeAnImport(kit own) {
	kit.M() // want own
}

func likeAKeyword(self *kit.A) {
	this, cls := kit.TryB()
	_ = cls
	self.M() // want A
	this.M() // want B
	{
		cls := kit.GetB()
		cls.M() // want B
	}
}

func switchOneType(v any) {
	x := kit.GetA()
	switch x := v.(type) {
	case *kit.B:
		x.M() // want B
		func() {
			x.M() // want B
		}()
	case kit.K:
		x.M() // want K
	case kit.J:
		x.M() // open B
	case interface{ M() int }:
		x.M() // open I
	case defined:
		x.M() // open B
	case *kit.A, *kit.Host:
	case own:
		{
			x := kit.GetB()
			x.M() // want B
		}
	}
	x.M() // want A
}

func switchAnAlias(v any) {
	switch x := v.(type) {
	case alias:
		x.M() // open B
	}
}

func switchOfOneType(v any) {
	switch y := v.(type) {
	case *kit.B:
		switch x := any(y).(type) {
		case own:
			x.M() // want own
		}
	case kit.J:
		switch x := y.(type) {
		default:
			x.M() // open B
		}
	}
}
