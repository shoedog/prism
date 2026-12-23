package one

import "os/exec"

func Run(cmd string) error { return exec.Command("sh", "-c", cmd).Run() }
