package main

import (
    "fmt"
    "os/exec"

    "github.com/gin-gonic/gin"
)

type Box struct{ f string }

func handler(c *gin.Context) {
    s1 := c.Param("a")
    s2 := c.Param("b")
    t := Box{}
    t.f = s2; relay2(t)
    parts := make([]string, 2)
    parts[1] = s2
    sink(parts)
    relay2(s1)
}

func relay2(x any) { relay1(x) }
func relay1(x any) { sink(x) }
func sink(x any) { exec.Command("sh", "-c", fmt.Sprint(x)).Run() }
