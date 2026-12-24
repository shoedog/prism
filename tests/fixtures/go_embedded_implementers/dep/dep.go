package dep

type Base struct{}

func (Base) Name() string { return "" } // target

type Namer interface{ Name() string }

// Sealed can be implemented outside this package only by an embed: `seal` is its own name.
type Sealed interface {
	Do()
	seal()
}

type Open struct{}

func (Open) seal() {}

func Use(s Sealed) { s.Do() }
