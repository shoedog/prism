package p12

type I interface {
	Do12()
	Name12() string
}

func Use(i I) {
	i.Do12()
	i.Name12()
}

type T struct{}

func (*T) Name12() string { return "" }
