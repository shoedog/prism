//go:build !x

package alt

import "os/exec"

func Run(cmd string) error { return exec.Command("sh", "-c", cmd).Run() }
