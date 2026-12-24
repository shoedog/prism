package arraynames

// Deliberately invalid Go. No import in this file binds digest.
type Unknown struct{}

func (Unknown) Size() (out [digest.Size]byte) { return }

type UnknownWrapper struct{ Unknown }

func (UnknownWrapper) Tag() {}
