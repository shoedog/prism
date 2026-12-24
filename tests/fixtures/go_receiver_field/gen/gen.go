package gen

type repo interface {
	GetGen() string
	PutGen()
}

type one struct{}

func (one) GetGen() string { return "1" }
func (one) PutGen()        {}

type two struct{}

func (*two) GetGen() string { return "2" }
func (*two) PutGen()        {}

type half struct{}

func (half) GetGen() string { return "h" }

type getter struct{}

func (getter) GetGen() string { return "e" }

type emb struct{ getter }

func (emb) PutGen() {}

type store[T any] interface {
	GetGen() string
	PutGen()
	Keep(T)
}

type mem[T any] struct{}

func (mem[T]) GetGen() string { return "m" }
func (mem[T]) PutGen()        {}
func (mem[T]) Keep(T)         {}

type ints struct{}

func (ints) GetGen() string { return "i" }
func (ints) PutGen()        {}
func (ints) Keep(int)       {}

type Svc struct{ s store[int] }

func (s *Svc) FieldGeneric() { s.s.GetGen() }

type Box[T any] struct {
	r repo
	t T
}

func (s *Box[T]) OwnerGeneric() { s.r.GetGen() }

var _ = mem[int]{}
