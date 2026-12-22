// Package ver: the import path ends in /v2, the package clause is ver.
package ver

type Ctx struct{}

func (c *Ctx) Log() string { return "ver.Ctx.Log" }
