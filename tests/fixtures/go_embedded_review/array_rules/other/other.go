package other

const Size = 8
const local = 8

type ForeignCompound struct{}

func (ForeignCompound) Compound() [local + 1]byte { return [local + 1]byte{} }

type ForeignCompoundWrapper struct{ ForeignCompound }

func (ForeignCompoundWrapper) CompoundTag() {}
