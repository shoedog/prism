package no_ambiguous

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

type a struct{}

func (a) Name() string { return "" }

type b struct{}

func (b) Name() string { return "" }

// Two Name at one depth: neither is selected.
type W struct {
	a
	b
}

func (W) Do() {}
