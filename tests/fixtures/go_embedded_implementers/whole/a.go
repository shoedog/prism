package whole

type I interface {
	Do()
	Name() string
}

func Use(i I) {
	i.Do()
	i.Name()
}

// A double that overrides one method of the interface it embeds.
type W struct{ I }

func (W) Do() {} // target
