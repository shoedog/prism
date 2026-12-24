package no_ambiguous_iface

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

type b struct{}

func (b) Name() string { return "" }

type W struct {
	namer
	b
}

func (W) Do() {}
