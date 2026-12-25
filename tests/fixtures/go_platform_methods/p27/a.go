package p27

type I interface {
	Do27()
	Name27() string
}

func Use(i I) {
	i.Do27()
	i.Name27()
}

type T struct{}

func (*T) Name27() string { return "" }
