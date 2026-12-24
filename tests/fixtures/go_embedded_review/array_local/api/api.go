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

type Base struct{}

func (Base) Sum() (out [Size]byte) { return }

type W struct{ Base }

func (W) Do() {}

var _ I = W{}
