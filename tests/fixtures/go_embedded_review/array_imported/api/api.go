package api

const Size = 32

type Summer interface {
	Sum() [Size]byte
}

type I interface {
	Do()
	Summer
}

func Use(i I) { i.Do(); i.Sum() }

type Labeled interface {
	Label()
	Width() [Size]byte
}

func UseLabel(i Labeled) { i.Label() }
