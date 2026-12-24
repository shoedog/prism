package app

func Carried() {
	type I struct{}
	i := LoadInterface()
	i.Name()
}

func ForwardFallback() {
	type S struct{}
	s := LoadForwarder()
	s.Name()
}
