package assertf

type repo interface {
	GetAssert() string
	PutAssert()
}

type one struct{}

func (one) GetAssert() string { return "1" }
func (one) PutAssert()        {}

type two struct{}

func (*two) GetAssert() string { return "2" }
func (*two) PutAssert()        {}

type half struct{}

func (half) GetAssert() string { return "h" }

type getter struct{}

func (getter) GetAssert() string { return "e" }

type emb struct{ getter }

func (emb) PutAssert() {}

type extra interface{ MoreAssert() }

func (one) MoreAssert() {}

type stray struct{}

func (stray) MoreAssert() {}

type Svc struct{ r repo }

func (s *Svc) AssertedField() { s.r.(extra).MoreAssert() }
