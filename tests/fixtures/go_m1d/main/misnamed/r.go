// Package realname lives in directory misnamed.
package realname

type R struct{}

func (r *R) M(s string) string { return "realname.R.M" }
