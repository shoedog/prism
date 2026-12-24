package recv

type repo interface {
	GetRecv() string
	PutRecv()
}

type one struct{}

func (one) GetRecv() string { return "1" }
func (one) PutRecv()        {}

type two struct{}

func (*two) GetRecv() string { return "2" }
func (*two) PutRecv()        {}

type half struct{}

func (half) GetRecv() string { return "h" }

type getter struct{}

func (getter) GetRecv() string { return "e" }

type emb struct{ getter }

func (emb) PutRecv() {}

type Val struct{ r repo }

func (s Val) ByValue() { s.r.GetRecv() }

type Ptr struct{ r repo }

func (s *Ptr) ByPointer() { s.r.GetRecv() }

type Group struct{ a, b repo }

func (s *Group) Grouped() { s.b.GetRecv() }

func (s *Ptr) Paren()     { (s.r).GetRecv() }
func (s *Ptr) ParenBase() { (*s).r.GetRecv() }

type Lit struct {
	r interface{ GetRecv() string }
}

func (s *Lit) Literal() { s.r.GetRecv() }
