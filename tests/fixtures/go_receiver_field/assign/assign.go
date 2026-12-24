package assign

type repo interface {
	GetAssign() string
	PutAssign()
}

type one struct{}

func (one) GetAssign() string { return "1" }
func (one) PutAssign()        {}

type two struct{}

func (*two) GetAssign() string { return "2" }
func (*two) PutAssign()        {}

type half struct{}

func (half) GetAssign() string { return "h" }

type getter struct{}

func (getter) GetAssign() string { return "e" }

type emb struct{ getter }

func (emb) PutAssign() {}

type Svc struct{ r repo }

func (s *Svc) FieldAssigned() {
	s.r = one{}
	s.r.GetAssign()
}

func (s *Svc) WholeAssigned() {
	*s = Svc{r: &two{}}
	s.r.GetAssign()
}

func (s *Svc) FieldChecked() {
	if x, ok := s.r.(one); ok {
		x.GetAssign()
	}
}
