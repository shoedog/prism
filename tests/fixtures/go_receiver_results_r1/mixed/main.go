package probe

type A struct{}

func (A) Mark() {}

type B struct{}

func (B) Mark() {}
func Use()      { _, x := F(); x.Mark() }
