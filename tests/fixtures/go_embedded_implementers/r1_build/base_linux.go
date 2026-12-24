package build

type Platform struct{}

func (Platform) Name() string { return "" }

type Namer interface{ Name() string }
type Mid struct{ Leaf }

type Special struct{}

func (Special) Name() string { return "" }
