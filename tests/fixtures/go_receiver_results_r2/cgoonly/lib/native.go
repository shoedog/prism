package lib

import "C"

type Record struct{}

func (Record) Mark() int { return 1 }

type Other struct{}

func (Other) Mark() int { return 2 }

func F() (int, Record) { return 0, Record{} }
