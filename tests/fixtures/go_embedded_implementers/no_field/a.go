package no_field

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

type mid struct{ base }

// The field Name hides the method.
type W struct {
	mid
	Name string
}

func (W) Do() {}
