package api

const Size = 32

type I interface {
	Do()
	Sum() [Size]byte
}

func Use(i I) { i.Do(); i.Sum() }

type Direct struct{}

func (Direct) Do()                   {}
func (Direct) Sum() (out [Size]byte) { return }

type Labeled interface {
	Label()
	Width() [Size]byte
}

func UseLabel(i Labeled) { i.Label() }
