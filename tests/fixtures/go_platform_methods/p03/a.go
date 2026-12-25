package p03

type I interface {
	Do03()
	Name03() string
}

func Use(i I) {
	i.Do03()
	i.Name03()
}

type T struct{}
