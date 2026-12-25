package api

import "C"

type string = int

func use(a Factory) {
	a.Make().Mark()
}

func reachable() { use(Factory{Value: Right{}}) }
