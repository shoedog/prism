package collision

import "example.com/methodresults/collision/outer"

func use(a outer.Outer) {
	a.Make().Mark() // STAY shallower-foreign-interface
}
