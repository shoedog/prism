package p06

type I interface {
	Do06()
	Name06() string
}

func Use(i I) {
	i.Do06()
	i.Name06()
}

type T struct{}

func (*T) Name06() string { return "" }
