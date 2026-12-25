package fields

import "example.test/fold/fields/middle"

type Outer struct{ Member middle.Holder }

func use(p Outer) { p.Member.Field.One().Mark() }
