package p28

type I interface {
	Do28()
	Name28() string
}

func Use(i I) {
	i.Do28()
	i.Name28()
}

type T struct{}
