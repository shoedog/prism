package p13

type I interface {
	Do13()
	Name13() string
}

func Use(i I) {
	i.Do13()
	i.Name13()
}

type T struct{}

func (*T) Name13() string { return "" }
