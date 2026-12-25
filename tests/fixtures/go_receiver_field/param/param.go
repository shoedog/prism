package param

type repo interface {
	GetParam() string
	PutParam()
}

type one struct{}

func (one) GetParam() string { return "1" }
func (one) PutParam()        {}

type two struct{}

func (*two) GetParam() string { return "2" }
func (*two) PutParam()        {}

type half struct{}

func (half) GetParam() string { return "h" }

type getter struct{}

func (getter) GetParam() string { return "e" }

type emb struct{ getter }

func (emb) PutParam() {}

type Svc struct{ r repo }

func OnParam(s *Svc)     { s.r.GetParam() }
func OnValueParam(s Svc) { s.r.GetParam() }

func OnLocal() {
	s := &Svc{}
	s.r.GetParam()
}

func (s *Svc) OtherParam(t *Svc) { t.r.GetParam() }
