package results

import ext "example.com/methodresults/external"

type Result struct{}
type Other struct{}

func (Result) Mark() {}
func (Other) Mark()  {}

type Base struct{}

func (Base) One() Result                    { return Result{} }
func (*Base) Two() (first, second Result)   { return }
func (Base) Odd() (bool, Other, Result)     { return false, Other{}, Result{} }
func (Base) Next() Base                     { return Base{} }
func (Base) NextTwo() (Base, bool)          { return Base{}, false }
func (Base) Pointer() *Result               { return &Result{} }
func (Base) Unnamed() struct{ Mark func() } { return struct{ Mark func() }{} }

func (a Base) receiver() {
	x := a.One()
	x.Mark() // RED receiver-one
	_, y := a.Two()
	y.Mark() // RED receiver-several
}

func parameter(a Base) {
	a.One().Mark() // RED parameter-chain
	var x = a.Pointer()
	x.Mark() // RED parameter-var
	_, y, _ := a.Odd()
	y.Mark() // RED parameter-several
}

func local() {
	a := Base{}
	x := a.One()
	x.Mark() // RED local-one
	_, y := a.Two()
	y.Mark() // RED local-several
	b := a.Next()
	b.One().Mark() // RED inferred-local-one
	c, _ := b.NextTwo()
	_, z := c.Two()
	z.Mark() // RED inferred-local-several
}

type Holder struct{ member Base }

func (h Holder) field(p Holder) {
	h.member.One().Mark() // RED receiver-field-one
	_, x := h.member.Two()
	x.Mark()              // RED receiver-field-several
	p.member.One().Mark() // RED parameter-field-one
	_, y := p.member.Two()
	y.Mark() // RED parameter-field-several
}

func factory() Base { return Base{} }

func produced(a Base) {
	a.Next().One().Mark() // RED produced-one
	// Calling a pointer-receiver method here needs a pointer-valued result.
	_, x := ptrFactory().Two()
	x.Mark()                     // RED produced-several
	factory().One().Mark()       // RED function-produced
	a.Next().Next().One().Mark() // RED builder
}

func ptrFactory() *Base { return &Base{} }

type Embed struct{ Base }
type Deep struct{ Embed }
type Compete struct {
	Deep
	Base
}
type Shallower struct{ Deep }

func (Shallower) One() Other { return Other{} }

func promoted(a Embed, b Deep, c Compete, d Shallower) {
	a.One().Mark() // RED promoted-one
	b.One().Mark() // RED promoted-two
	_, x := b.Two()
	x.Mark()       // RED promoted-pointer
	c.One().Mark() // RED promoted-shallower
	d.One().Mark() // RED own-shadows-promoted
}

type Interface interface {
	One() Result
	Odd() (bool, Other, Result)
}
type Embedded interface{ Interface }
type External interface{ ext.Foreign }
type Pair struct{ Interface }
type Markable interface{ Mark() }
type InterfaceResult interface{ Output() Markable }
type Alternate struct{}

func (Alternate) One() Other       { return Other{} }
func (Alternate) Output() Markable { return Result{} }
func (Base) Output() Markable      { return Other{} }

func interfaces(a Interface, b Embedded, c External, d Pair, e InterfaceResult) {
	a.One().Mark() // RED interface-own
	_, x, _ := b.Odd()
	x.Mark()                     // RED interface-embedded
	c.ForeignOne().ForeignMark() // RED external-interface-embed
	d.One().Mark()               // RED struct-embeds-interface
	e.Output().Mark()            // RED interface-result
}

type FieldShadows struct {
	Deep
	One func() Other
}

func different(a Alternate, b FieldShadows) {
	a.One().Mark() // RED same-name-other-owner
	b.One().Mark() // STAY function-field
}

type Alias = Base
type Defined Base
type ResultAlias = Result
type DefinedResult Result

func (DefinedResult) Mark()              {}
func (Defined) One() DefinedResult       { return DefinedResult{} }
func (Defined) Two() (bool, ResultAlias) { return false, Result{} }

func types(a Alias, b Defined) {
	a.One().Mark() // RED alias-owner
	b.One().Mark() // RED defined-owner-and-result
	_, x := b.Two()
	x.Mark() // RED result-alias
}

func scopes(a Base, b Alternate, i Interface) {
	x := a.One()
	x = Result{}
	x.Mark() // RED use-after-assignment
	{
		a := b
		y := a.One()
		y.Mark() // RED unread-copy
	}
	{
		a := Alternate{}
		x := a.One()
		x.Mark() // RED inner-scope
	}
	func() {
		x.Mark() // RED captured-result
		i = Base{}
		_, y, _ := i.Odd()
		y.Mark() // RED captured-and-reassigned-receiver
	}()
	for j := 0; j < 1; j++ {
		a = a.Next()
		a.One().Mark() // RED loop-assignment
	}
}

type Generic[T any] struct{}

func (Generic[T]) One() Result { return Result{} }

var typedPackageVar Base
var inferredPackageVar = Base{}

func unknown(a Base, g Generic[int], f func() Result) {
	value := a.One
	value().Mark()                  // STAY method-value
	f().Mark()                      // STAY function-value
	g.One().Mark()                  // STAY generic-owner
	a.Unnamed().Mark()              // STAY unnamed-result
	typedPackageVar.One().Mark()    // RED typed-package-var
	inferredPackageVar.One().Mark() // RED: the variable has the type of its value.
}

func chainDepth(a Base) {
	a.Next().Next().Next().Next().Next().Next().Next().One().Mark()        // RED: eight results fit.
	a.Next().Next().Next().Next().Next().Next().Next().Next().One().Mark() // STAY: the ninth result is withheld.
}
