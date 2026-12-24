package no_signature

type I interface {
	Do()
	Name() string
}

func Use(i I) {
	i.Do()
	i.Name()
}

type Seen struct{}

func (Seen) Do() {} // target

func (Seen) Name() string { return "" } // target

type base struct{}

func (base) Name() int { return 0 }

type W struct{ base }

func (W) Do() {}

type namer interface{ Name() int }

type V struct{ namer }

func (V) Do() {}
