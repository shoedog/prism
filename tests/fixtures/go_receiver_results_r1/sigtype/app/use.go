package app

import . "example.com/probe/sigtype/p"

func F() (int, A) { return 0, A{} }
func Use()        { _ = P; _, x := F(); x.Mark() }
