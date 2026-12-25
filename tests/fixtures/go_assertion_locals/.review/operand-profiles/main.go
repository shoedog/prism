package main

import "sync"

type Locker = sync.Locker
type Foreign interface{ Locker }
type Configured interface{ Extra }
type Want interface{ M() string }
type Good struct{}

func (Good) Lock()     {}
func (Good) Unlock()   {}
func (Good) N()        {}
func (Good) M() string { return "good" }

type Other struct{}

func (Other) M() string { return "other" }

func externalAlias(v Foreign) string {
	x, _ := v.(Want)
	return x.M()
}

func taggedInterface(v Configured) string {
	x, _ := v.(Want)
	return x.M()
}

func main() { println(externalAlias(Good{}), taggedInterface(Good{})) }
