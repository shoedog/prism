package shadow

type repo interface {
	GetShadow() string
	PutShadow()
}

type one struct{}

func (one) GetShadow() string { return "1" }
func (one) PutShadow()        {}

type two struct{}

func (*two) GetShadow() string { return "2" }
func (*two) PutShadow()        {}

type half struct{}

func (half) GetShadow() string { return "h" }

type getter struct{}

func (getter) GetShadow() string { return "e" }

type emb struct{ getter }

func (emb) PutShadow() {}

type other struct{ r one }

type Svc struct{ r repo }

func (s *Svc) InnerBlock() {
	{
		s := other{}
		s.r.GetShadow()
	}
	s.r.GetShadow()
}

func (s *Svc) ClosureParam() {
	f := func(s other) { s.r.GetShadow() }
	f(other{})
}

func (s *Svc) LocalOfFieldName() {
	r := one{}
	r.GetShadow()
	s.r.GetShadow()
}

func (s *Svc) ParamOfFieldName(r *two) {
	r.GetShadow()
	s.r.GetShadow()
}

func (s *Svc) LocalType() {
	type repo struct{ one }
	s.r.GetShadow()
	_ = repo{}
}

func (s *Svc) SameTypeLocal(t *Svc) {
	s = t
	s.r.GetShadow()
}
