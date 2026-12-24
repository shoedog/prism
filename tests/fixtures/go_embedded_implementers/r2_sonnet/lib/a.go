package lib

type Base struct{}

func (Base) Ping() {}

type Source struct{ X int }
type Defined Source
type Wrap struct {
	Base
	Defined
}
type Mid struct{ Defined }
type Deep struct {
	Base
	Mid
}

type Tag string
type ID Tag
type Scalar struct {
	Base
	ID
}

func (Scalar) Check() {}

type WithPing interface {
	Ping()
	Check()
}

var _ WithPing = Scalar{}

func UseScalar(i WithPing) { i.Check(); i.Ping() }

type Forwarded interface {
	Ping()
	Gate()
}

type Promoted struct{ Base }

func (Promoted) Gate() {}

type Holder struct{ Forwarded }

func ConcreteEmbedded(w Holder) { w.Ping() }
func ConcreteDirect(w Promoted) { w.Gate() }
