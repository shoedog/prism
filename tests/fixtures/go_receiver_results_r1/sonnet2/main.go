package main

import (
	"net/http"
	"os"
	"os/exec"
)

type Store interface{ Get() string }

type Env struct{}

func (Env) Get() string {
	y := os.Getenv("Q")
	return y
}

type Mem struct{}

func (Mem) Get() string { return "m" }

func NewEnv() Store { return Env{} }

func H(w http.ResponseWriter, r *http.Request) {
	v := load()
	exec.Command("sh", "-c", v).Run()
}

func load() string {
	var s = NewEnv()
	t := s.Get()
	return t
}

func main() {}
