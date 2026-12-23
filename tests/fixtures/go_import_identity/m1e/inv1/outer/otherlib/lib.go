package lib

type T struct{}

func (T) M() [2]byte { return [2]byte{} }

func New() T { return T{} }

func F() [2]byte { return [2]byte{} }
