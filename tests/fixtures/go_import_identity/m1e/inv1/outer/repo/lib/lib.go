package lib

type T struct{}

func (T) M() [1]byte { return [1]byte{} }

func New() T { return T{} }

func F() [1]byte { return [1]byte{} }
