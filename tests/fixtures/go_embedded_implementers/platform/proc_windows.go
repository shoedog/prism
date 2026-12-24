package platform

type proc struct{ handle uintptr }

func (*proc) Do() {} // target
