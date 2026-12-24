package build

type ByMethod struct{ Platform }

func (ByMethod) Do() {}

type ByInterface struct{ Namer }

func (ByInterface) Do() {}

type Leaf struct{}

func (Leaf) Name() string { return "" }

type ByMid struct{ Mid }

func (ByMid) Do() {}

type Stable struct{ Special }

func (Stable) Do() {}
