//go:build !shadow

package app

import "fmt"

func unread() { fmt.Print(""); pkg.F.One().Mark() }
