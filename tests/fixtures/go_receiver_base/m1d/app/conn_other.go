//go:build !linux

package app

type conn struct{}

func (conn) Ping() string { return "app.conn.Ping(other)" }
