package platform

type I interface {
	Do()
	Name() string
}

func Use(i I) {
	i.Do()
	i.Name()
}

func (*proc) Name() string { return "" } // target
