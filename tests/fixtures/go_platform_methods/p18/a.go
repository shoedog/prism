package p18

type I interface {
	Do18()
	Name18() string
}

func Use(i I) {
	i.Do18()
	i.Name18()
}

type T struct{}

func (*T) Name18() string { return "" }
