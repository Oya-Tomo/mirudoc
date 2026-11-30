#let tex(code, block: false) = math.equation(block: block, eval(code, mode: "math"))

#let picture(path, alt: "", width: auto) = box(if width == auto {
  layout(region => {
    let natural = image(path, alt: alt)
    if measure(natural).width > region.width {
      image(path, alt: alt, width: region.width)
    } else {
      natural
    }
  })
} else {
  image(path, alt: alt, width: width)
})

#let missing-picture(alt, destination) = [\[#if alt == "" [image] else [#alt]\] (#destination)]
