package no_own_signature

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

func (base) Name() string { return "" }

type W struct{ base }

func (W) Do() {}

func (W) Name(int) string { return "" }
