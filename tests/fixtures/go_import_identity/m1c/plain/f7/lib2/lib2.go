package lib2

type A2 struct{}

func (A2) M() [1]byte { return [1]byte{} }

func Build() A2 { return A2{} }
