package no_seal

// The interface is dep.Sealed: this `seal` is another name than dep's.
type base struct{}

func (base) seal() {}

type W struct{ base }

func (W) Do() {}
