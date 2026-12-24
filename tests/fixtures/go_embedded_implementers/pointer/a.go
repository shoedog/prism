package pointer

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

type W struct{ *base }

func (*W) Do() {} // target
