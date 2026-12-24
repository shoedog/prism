//go:build tag_e && tag_f && tag_g && tag_h && tag_i

package app

func Use(i I) { i.Do(); i.Name() }
