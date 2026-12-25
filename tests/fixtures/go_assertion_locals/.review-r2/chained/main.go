package main
type Field struct{}
func (Field) Mark() {}
type Container struct { field Field }
func (Container) Get() Field { return Field{} }
func local(v any) { x := v.(Container); x.field.Mark() }
func localMethod(v any) { x := v.(Container); x.Get().Mark() }
func direct(v any) { v.(Container).field.Mark() }
func directMethod(v any) { v.(Container).Get().Mark() }
func main() { local(Container{}); localMethod(Container{}); direct(Container{}); directMethod(Container{}) }
