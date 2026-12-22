package app

import (
	"example.com/m1d/misnamed"
	bytes "example.com/m1d/mybytes"
)

// CL63: `bytes` is an in-repository package here (alias); never a standard-library receiver.
func CL63() string { b := new(bytes.Buffer); return b.String() }

// CL52: unaliased import whose clause (realname) differs from its directory (misnamed).
func CL52() string { x := &realname.R{}; return x.M("a") }
