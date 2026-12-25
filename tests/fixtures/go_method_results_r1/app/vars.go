//go:build !shadow

package app

type Holder struct{ F Bad }
type Bad struct{}

func (Bad) One() Wrong { return Wrong{} }

type Wrong struct{}

func (Wrong) Mark() {}

var pkg Holder

func local() { pkg.F.One().Mark() }
