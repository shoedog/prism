package platform_one

type I interface {
	Do()
	Name() string
}

func Use(i I) {
	i.Do()
	i.Name()
}
