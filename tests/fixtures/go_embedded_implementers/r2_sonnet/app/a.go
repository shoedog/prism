package app

import "example.test/e/r2_sonnet/lib"

func ConcreteStruct(w lib.Wrap)   { w.Ping() }
func ConcreteDeep(w lib.Deep)     { w.Ping() }
func ConcreteScalar(w lib.Scalar) { w.Ping() }
