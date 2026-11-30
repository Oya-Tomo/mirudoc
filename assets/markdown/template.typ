#let template(palette: (:), settings: (:), body) = {
  set page(fill: palette.background)
  set text(fill: palette.text, size: settings.font-size, lang: settings.lang)
  set text(font: settings.font) if settings.font.len() > 0
  set par(leading: 0.75em, spacing: 1.2em)

  set heading(numbering: settings.heading-numbering)
  show heading: set text(fill: palette.heading, weight: "bold")
  show heading: set block(above: 1.6em, below: 0.9em)
  show heading.where(level: 1): set text(size: 2em)
  show heading.where(level: 2): set text(size: 1.5em)
  show heading.where(level: 3): set text(size: 1.25em)
  show heading.where(level: 4): set text(size: 1em)
  show heading.where(level: 5): set text(size: 0.875em)
  show heading.where(level: 6): set text(size: 0.85em, fill: palette.muted)
  show heading: it => if it.level <= 2 {
    block(width: 100%, inset: (bottom: 0.3em), stroke: (bottom: 0.5pt + palette.border), it)
  } else {
    it
  }

  set raw(theme: settings.syntax-theme)
  show raw: set text(font: settings.code-font) if settings.code-font.len() > 0
  show raw: set text(fill: palette.code-text)
  show raw.where(block: true): it => block(
    width: 100%,
    fill: palette.code-background,
    inset: 1em,
    radius: 6pt,
    it,
  )
  show raw.where(block: false): it => box(
    fill: palette.code-background,
    inset: (x: 0.3em),
    outset: (y: 0.3em),
    radius: 3pt,
    it,
  )

  show quote.where(block: true): it => block(
    inset: (left: 1em, y: 0.2em),
    stroke: (left: 0.25em + palette.border),
    text(fill: palette.muted, it.body),
  )

  set table(stroke: 0.5pt + palette.border, inset: (x: 0.8em, y: 0.5em))
  show table.cell.where(y: 0): set text(weight: "bold")

  show link: set text(fill: palette.link)

  set list(indent: 0.4em, body-indent: 0.6em)
  set enum(indent: 0.4em, body-indent: 0.6em)

  set line(stroke: 0.25em + palette.border)

  set footnote.entry(separator: line(length: 30%, stroke: 0.5pt + palette.border))
  show footnote.entry: set text(fill: palette.muted)

  show math.equation: set text(fill: palette.text)

  body
}
