package vary

type Interface interface {
	Do()
	Name() string
}

func Call(i Interface) { i.Do(); i.Name() }

type Base struct{}

func (Base) Name() string { return "" }

type Wrapper struct{ Base }

func (Wrapper) Do() {}

var _ Interface = Wrapper{}

type Optional interface {
	Do()
	Fuzz()
}

type DeclaredOnly interface{ Do() }

func CallDeclared(i DeclaredOnly) { i.Do() }
