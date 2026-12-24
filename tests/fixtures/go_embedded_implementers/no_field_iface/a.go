package no_field_iface

type I interface {
	Do()
	Name() string
}

func Use(i I) {
	i.Do()
	i.Name()
}

type Seen struct{}

func (Seen) Do() {} // target

func (Seen) Name() string { return "" } // target

type namer interface{ Name() string }

type label struct{ Name string }

// Name is a field and a method at one depth: neither is promoted.
type W struct {
	namer
	label
}

func (W) Do() {}
