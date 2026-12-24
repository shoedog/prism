package api

const Size = 32

type I interface {
	Do()
	Sum() [32]byte
}

func Use(i I) { i.Do(); i.Sum() }

type Direct struct{}

func (Direct) Do()                 {}
func (Direct) Sum() (out [32]byte) { return }

type Nested interface {
	Tag()
	Transform(map[[32.0]byte][2][]byte)
}

func UseNested(i Nested) { i.Transform(nil) }
