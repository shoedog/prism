package hops

type repo interface {
	GetHops() string
	PutHops()
}

type one struct{}

func (one) GetHops() string { return "1" }
func (one) PutHops()        {}

type two struct{}

func (*two) GetHops() string { return "2" }
func (*two) PutHops()        {}

type half struct{}

func (half) GetHops() string { return "h" }

type getter struct{}

func (getter) GetHops() string { return "e" }

type emb struct{ getter }

func (emb) PutHops() {}

type inner struct{ r repo }

type mid struct{ in inner }

type Svc struct {
	v inner
	p *inner
	m mid
}

func (s *Svc) TwoValue()   { s.v.r.GetHops() }
func (s *Svc) TwoPointer() { s.p.r.GetHops() }
func (s *Svc) Three()      { s.m.in.r.GetHops() }
