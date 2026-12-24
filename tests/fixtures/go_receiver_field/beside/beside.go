package beside

type repo interface {
	GetBeside() string
	PutBeside()
}

type one struct{}

func (one) GetBeside() string { return "1" }
func (one) PutBeside()        {}

type two struct{}

func (*two) GetBeside() string { return "2" }
func (*two) PutBeside()        {}

type half struct{}

func (half) GetBeside() string { return "h" }

type getter struct{}

func (getter) GetBeside() string { return "e" }

type emb struct{ getter }

func (emb) PutBeside() {}

type Svc struct {
	r  repo
	c  one
	p  *two
	fn func() string
}

func (s *Svc) Interface()       { s.r.GetBeside() }
func (s *Svc) Concrete()        { s.c.GetBeside() }
func (s *Svc) ConcretePointer() { s.p.GetBeside() }
func (s *Svc) FuncField()       { s.fn() }
