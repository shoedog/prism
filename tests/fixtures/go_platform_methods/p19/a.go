package p19

type I interface {
	Do19()
	Name19() string
}

func Use(i I) {
	i.Do19()
	i.Name19()
}

type T struct{}

func (*T) Name19() string { return "" }
