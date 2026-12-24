package app

type I interface {
	Do()
	Name() string
}

type Base struct{}

func (Base) Name() string { return "" }

type W struct{ Base }

func (W) Do() {}

var _ I = W{}

type Direct struct{}

func (Direct) Do()          {}
func (Direct) Name() string { return "" }

type S struct{ I }

func LoadInterface() I { return nil }
func LoadForwarder() S { return S{} }

func Interface(i I) { i.Name() }
func Forward(s S)   { s.Name() }
