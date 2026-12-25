package p02

type I interface {
	Do02()
	Name02() string
}

func Use(i I) {
	i.Do02()
	i.Name02()
}

type T struct{}
