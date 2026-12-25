//go:build fast
package main
func (D) M() { println("D.M") }
func (D) N() {}
func extra() { local(D{}); direct(D{}) }
