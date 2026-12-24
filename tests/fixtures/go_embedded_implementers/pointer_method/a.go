package pointer_method

type I interface {
	Do()
	Name() string
}

func Use(i I) {
	i.Do()
	i.Name()
}

type base struct{}

func (*base) Name() string { return "" } // target

// W is no I, *W is one.
type W struct{ base }

func (W) Do() {} // target
