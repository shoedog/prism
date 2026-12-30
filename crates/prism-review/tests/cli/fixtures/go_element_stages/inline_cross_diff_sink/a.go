package review

import ("net/http"; "os")

func read(r *http.Request, other string) {
    os.ReadFile(r.FormValue("file") + other)
}
