package no_defined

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

type own struct{}

func (own) Name() string { return "" }

// A defined type has none of the methods of its source type.
type W own

func (W) Do() {}
