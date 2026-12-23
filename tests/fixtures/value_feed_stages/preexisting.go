package main

import (
	"fmt"
	"net/http"
	"os/exec"
)

var version = "1.0.1" // elsewhere

func added(w http.ResponseWriter, r *http.Request) {
	name := r.FormValue("name") // seed
	command := fmt.Sprintf(
		"ls %s",
		name, // argument
	)
	cmd := exec.Command("sh", "-c", command) // sink
	cmd.Run()
}

func both(w http.ResponseWriter, r *http.Request) {
	flags := r.FormValue("flags") // seed
	command := flags
	name := r.FormValue("name") // second
	command = command +
		name
	cmd := exec.Command("sh", "-c", command) // sink
	cmd.Run()
}
