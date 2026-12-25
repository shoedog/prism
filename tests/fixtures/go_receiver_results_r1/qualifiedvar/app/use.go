package app

import "example.com/probe/qualifiedvar/p"

func Use() { _, x := p.F(); x.Mark() }
