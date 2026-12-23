//go:build !x

package kd

var K = func() string { return "variable without tag x" }
