package embfield

type repo interface {
	GetEmb() string
	PutEmb()
}

type one struct{}

func (one) GetEmb() string { return "1" }
func (one) PutEmb()        {}

type two struct{}

func (*two) GetEmb() string { return "2" }
func (*two) PutEmb()        {}

type half struct{}

func (half) GetEmb() string { return "h" }

type getter struct{}

func (getter) GetEmb() string { return "e" }

type emb struct{ getter }

func (emb) PutEmb() {}

type base struct{ r repo }

type ByValue struct{ base }

func (s *ByValue) Promoted() { s.r.GetEmb() }
func (s *ByValue) Spelled()  { s.base.r.GetEmb() }

type ByPointer struct{ *base }

func (s *ByPointer) PromotedPointer() { s.r.GetEmb() }

type OfIface struct{ repo }

func (s *OfIface) SpelledInterface() { s.repo.GetEmb() }

type Hidden struct {
	base
	r one
}

func (s *Hidden) OwnHidesPromoted() { s.r.GetEmb() }
