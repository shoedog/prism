package fold

type Good struct{}

func (Good) Mark() {}

type Bad struct{}

func (Bad) Mark() {}

type GoodBase struct{}

func (GoodBase) Build() Good { return Good{} }

type T struct{}

func (T) Build() Bad { return Bad{} }

type Builder interface{ Build() Good }

func generic[T Builder](x T) {
	x.Build().Mark()
	func() { x.Build().Mark() }()
	func() { func() { y := x.Build(); y.Mark() }() }()
}

type Generic[A Builder] struct{}

func (Generic[T]) genericMethod(x T) {
	// A receiver type parameter is also in scope in this signature.
	x.Build().Mark()
	func() { x.Build().Mark() }()
}
func local() {
	type T = GoodBase
	var x T
	x.Build().Mark()
	func() { x.Build().Mark() }()
	func() { func() { y := x.Build(); y.Mark() }() }()
	func(y T) { y.Build().Mark() }(x)
	func() { y := &T{}; y.Build().Mark() }()
}
func defined() {
	type T struct{ GoodBase }
	var x T
	x.Build().Mark()
	func() { x.Build().Mark() }()
}
func writtenBeforeShadow(x T) {
	{
		type T = GoodBase
		var y T
		_ = y
		x.Build().Mark()
		func() { x.Build().Mark() }()
	}
}

type Chain struct{}

func Start() Chain         { return Chain{} }
func (Chain) Step() Chain  { return Chain{} }
func (Chain) Finish() Good { return Good{} }
func depth() {
	Start().Step().Step().Step().Step().Step().Step().Step().Finish().Mark()
	Start().Step().Step().Step().Step().Step().Step().Step().Step().Finish().Mark()
}

func plainCapture(x T) {
	x.Build().Mark()
	func() { x.Build().Mark() }()
}
