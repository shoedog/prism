package kit

type I interface{ M() int }

type A struct{ N int }

func (a *A) M() int { return 1 }

type B struct{ N int }

func (b *B) M() int { return 2 }

type K int

func (k K) M() int { return 3 }

func GetA() *A { return &A{} }

func GetB() *B { return &B{} }

func TryA() (*A, error) { return &A{}, nil }

func TryB() (*B, error) { return &B{}, nil }

func TwoB() (*B, *B) { return nil, nil }

// Factory is a variable, and Host has a method of its name.
var Factory = func() *B { return &B{} }

type Host struct{}

func (h Host) Factory() *A { return &A{} }

// J has one implementer, B: a call through J has the one edge to B.
type J interface {
	M() int
	Only()
}

func (b *B) Only() {}

func GetJ() J { return &B{} }
