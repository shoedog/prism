package main

import "os/exec"

type runner struct{}

func (r *runner) run(cmd string) {
	exec.Command(cmd) // @SINK
}

func main() {
	var r runner
	t := acquire() // @SRC
	r.run(t)
}

func acquire() string { return "value" }
