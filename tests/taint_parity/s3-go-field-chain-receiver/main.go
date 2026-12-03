package main

import "os/exec"

type Svc struct{}

func (s *Svc) Run(c string) {
    exec.Command(c) // @SINK
}

type S struct{ svc *Svc }

func (h *S) go1() {
    t := acquire() // @SRC
    h.svc.Run(t)
}

func acquire() string { return "value" }
