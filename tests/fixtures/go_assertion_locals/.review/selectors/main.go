package main

import "sync"

type Contract interface{ Dispatch() string }
type Impl struct{}

func (Impl) Dispatch() string { return "interface" }

type InterfaceCarrier struct{ Contract }

func embeddedInterface(v any) string {
	x, _ := v.(InterfaceCarrier)
	return x.Dispatch()
}

type Leaf struct{}

func (Leaf) Deep() string { return "recursive" }

type Branch struct{ Leaf }
type Recursive struct {
	*Recursive
	Branch
}

func recursive(v any) string {
	x, _ := v.(Recursive)
	return x.Deep()
}

type ForeignCarrier struct{ sync.Mutex }

func unreadEmbed(v any) {
	x, _ := v.(*ForeignCarrier)
	x.Lock()
	x.Unlock()
}

func main() {
	println(embeddedInterface(InterfaceCarrier{Impl{}}), recursive(Recursive{}))
	unreadEmbed(&ForeignCarrier{})
	println("locked and unlocked")
}
