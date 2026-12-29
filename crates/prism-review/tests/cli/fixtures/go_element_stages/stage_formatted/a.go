package review

import (
	"net/http"
	"os"
)

func old(r *http.Request) {
	s := r.FormValue("file")
	path := string(
		s,
	)
	read(path)
}

func join(m map[string]string) string { return m["path"] }

func newer(r *http.Request) {
	t := r.FormValue("other")
	m := map[string]string{}
	m["path"] = t
	name := join(m)
	read(name)
}

func read(path string) { os.ReadFile(path) }
