package main

import (
    "example.com/app/b"
    "github.com/gin-gonic/gin"
)

func one(x any) {
    println(1)
    two(x)
    println(2)
}
func two(x any) {
    println(1)
    b.Exec(x)
    println(2)
}

func handler(c *gin.Context) {
    s := c.Param("cmd")
    one(s)
    m := map[string]any{}
    m["cmd"] = s
    b.Exec(m)
}
