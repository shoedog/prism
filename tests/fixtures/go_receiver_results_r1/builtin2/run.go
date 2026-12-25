package probe

func F() (int, error) { return 0, makeError() }
func Use()            { _, x := F(); _ = x.Error() }
func NewB() error     { return makeError() }
func Loss()           { var x = NewB(); _ = x.Error() }
