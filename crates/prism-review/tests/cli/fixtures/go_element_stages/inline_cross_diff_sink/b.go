package review

import "net/http"

func join(m map[string]string) string { return m["path"] }

func handler(r *http.Request) {
    other := r.FormValue("other")
    m := map[string]string{}
    m["path"] = other
    path := join(m)
    read(r, path)
}
