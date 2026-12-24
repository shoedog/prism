package arraynames

// Deliberately invalid Go. A duplicated file-scope name cannot bind this length.
import (
	digest "crypto/sha256"
	digest "crypto/sha512"
)

type Duplicate struct{}

func (Duplicate) Size() (out [digest.Size]byte) { return }

type DuplicateWrapper struct{ Duplicate }

func (DuplicateWrapper) Tag() {}
