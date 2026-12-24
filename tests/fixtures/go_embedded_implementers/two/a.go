package two

type I interface {
	Do()
	Name() string
}

func Use(i I) {
	i.Do()
	i.Name()
}

type doer struct{}

func (doer) Do() {} // target

type named struct{}

func (named) Name() string { return "" } // target

// W has no method of its own.
type W struct {
	doer
	named
}
