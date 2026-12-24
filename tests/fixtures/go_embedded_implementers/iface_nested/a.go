package iface_nested

type I interface {
	Do()
	Name() string
}

func Use(i I) {
	i.Do()
	i.Name()
}

type namer interface{ Name() string }

type named interface {
	namer
	Name() string
}

// One embedded value has Name by two declarations: that is not ambiguous. The name of an
// interface in an interface is no field.
type both interface {
	namer
	named
}

type W struct{ both }

func (W) Do() {} // target
