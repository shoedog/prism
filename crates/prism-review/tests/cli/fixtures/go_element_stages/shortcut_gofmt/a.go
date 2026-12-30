package review

import (
	"net/http"
	"os"
)

func join(m map[string]string) string { return m["path"] }
func handler(r *http.Request) {
	s := r.FormValue("file")
	t := r.FormValue("other")
	x := "default"
	if t != "" {
		x = t
	}
	y := "/" + x
	z := y + ".txt"
	w := "/legacy" + z
	m := map[string]string{}
	m["path"] = t
	name := join(m)
	os.ReadFile(s + w + name)
}
