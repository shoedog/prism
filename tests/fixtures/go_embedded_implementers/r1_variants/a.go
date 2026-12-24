package variants

type Leaf interface{ Extra() }
type Outer interface{ Mid }
type Base struct{}

func (Base) Name() string { return "" }

type Wrapper struct {
	Outer
	Base
}
