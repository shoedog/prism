package probe
import "os"
type I interface { Get() map[string]string }
type A struct{}
type B struct{}
func (A) Get() map[string]string {
    v := os.Getenv("OLD")
    m := make(map[string]string)
    m["path"] = v
    return m
}
func (B) Get() map[string]string { return nil }
func run(i I) {
    m := i.Get()
    os.ReadFile(m["path"])
}
