package iface

type I interface {
	Do()
	Name() string
}

func Use(i I) {
	i.Do()
	i.Name()
}

type namer interface{ Name() string }

// The embedded value supplies Name, and the source does not say which type it has.
type W struct{ namer }

func (W) Do() {} // target
