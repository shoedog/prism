package lit

type repo interface {
	GetLit() string
	PutLit()
}

type one struct{}

func (one) GetLit() string { return "1" }
func (one) PutLit()        {}

type two struct{}

func (*two) GetLit() string { return "2" }
func (*two) PutLit()        {}

type half struct{}

func (half) GetLit() string { return "h" }

type getter struct{}

func (getter) GetLit() string { return "e" }

type emb struct{ getter }

func (emb) PutLit() {}

type Svc struct{ r repo }

func (s *Svc) InLiteral() {
	f := func() { s.r.GetLit() }
	f()
}

func (s *Svc) InGoAndDefer() {
	defer s.r.GetLit()
	go func() { s.r.GetLit() }()
}

func (s *Svc) MethodValue() {
	f := s.r.GetLit
	f()
}

func (s *Svc) AsArgument() { println(s.r.GetLit()) }
