package b

import (
    "fmt"
    "os/exec"
)

func Exec(v any) {
    println(1)
    exec.Command("sh", "-c", fmt.Sprint(v)).Run()
    println(2)
}
