package few

type single interface {
	GetSingle() string
	PutSingle()
}

type only struct{}

func (only) GetSingle() string { return "" }
func (only) PutSingle()        {}

type nobody interface {
	GetNobody() string
	PutNobody()
}

type almost struct{}

func (almost) GetNobody() string { return "" }

type tested interface {
	GetTested() string
	PutTested()
}

type Svc struct {
	s single
	n nobody
	t tested
	e error
}

func (s *Svc) OneImplementer() { s.s.GetSingle() }
func (s *Svc) NoImplementer()  { s.n.GetNobody() }
func (s *Svc) OnlyInTests()    { s.t.GetTested() }
func (s *Svc) StandardError()  { _ = s.e.Error() }

type myErr struct{}

func (myErr) Error() string { return "" }
