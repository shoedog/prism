package p17

type I interface {
	Do17()
	Name17() string
}

func Use(i I) {
	i.Do17()
	i.Name17()
}

type T struct{}

func (*T) Name17() string { return "" }
