package nearer

type I interface {
	Do()
	Name() string
}

func Use(i I) {
	i.Do()
	i.Name()
}

type base struct{}

func (base) Name() string { return "" } // target

type mid struct{ base }

func (mid) Name() string { return "" } // target

type W struct{ mid }

func (W) Do() {} // target
