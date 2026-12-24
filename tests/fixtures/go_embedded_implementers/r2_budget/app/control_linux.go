//go:build tag_e && tag_f && tag_g && tag_h

package app

func UseControl(i I) { i.Do(); i.Name() }
