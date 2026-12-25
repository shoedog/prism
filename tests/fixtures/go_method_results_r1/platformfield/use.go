package platformfield

import "example.test/fold/platformfield/middle"

type Outer struct{ Member middle.Holder }

func use(x Outer) { x.Member.Field.One().Mark() }
