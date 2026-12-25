package main

import "io"

type Store interface{ io.Closer }

type Thing struct{}

func (Thing) Close() error { return nil }

func NewThing() Store { return Thing{} }

func NewOther() (s Store) { return Other{} }

type Other struct{}

func (Other) Close() error { return nil }

func use() {
	var u = NewThing()
	u.Close()
	t := NewOther()
	t.Close()
}

func main() { use() }
