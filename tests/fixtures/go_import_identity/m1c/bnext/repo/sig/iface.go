package sig

import (
	"example.org/ext/pkg/v2"
	"example.org/ext/zzz"
)

type I interface{ M(pkg.T) }

var _ other.T
