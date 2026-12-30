package review

import ("net/http"; "os")

type I interface { M() string }
type A struct{}
type B struct{}

func (A) M() string {
    input := os.Getenv("OLD")
    return input
}
func (B) M() string { return "fixed" }

func join(m map[string]string) string { return m["path"] }

func run(i I, r *http.Request) {
    old := i.M()
    other := r.FormValue("other")
    m := map[string]string{}
    m["path"] = other
    name := join(m)
    os.ReadFile(old + name)
}
