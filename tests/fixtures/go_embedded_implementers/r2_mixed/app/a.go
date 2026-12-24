package app

type I interface {
	Do()
	Extra()
	Name() string
}

func Use(i I) { i.Do(); i.Extra(); i.Name() }
