package p11

type I interface {
	Do11()
	Name11() string
}

func Use(i I) {
	i.Do11()
	i.Name11()
}

type T struct{}

func (*T) Name11() string { return "" }
