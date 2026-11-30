# Sample document

This paragraph has *emphasis*, **strong text**, ~~struck text~~, `inline code`,
and a [link](https://example.com). A soft break joins this line
with the previous one.\
After a hard break.

## Lists

- First item
- Second item
  - Nested item
  - Another nested item
- Third item

3. Third
4. Fourth

- [ ] Open task
- [x] Done task

## Code

```rust
fn main() {
    println!("Hello, {}!", "world");
}
```

```mermaid
graph TD; A-->B;
```

    indented code block

## Quote and table

> A quoted paragraph
> that spans two lines.

| Left | Center | Right |
| :--- | :----: | ----: |
| a | b | c |
| longer cell | `code` | **bold** |

---

## Images and notes

![a pixel](pixel.png) and <img src="pixel.png" alt="html pixel" width="40"><br>
A footnote reference[^note] and an undefined one[^missing].

![broken](broken.png) ![missing](no-such-image.png) ![remote](https://example.com/a.png)

[^note]: The footnote text.

## Math

Inline $a^2 + b^2 = c^2$ and display:

$$
\sum_{i=1}^{n} \frac{1}{i^2}
$$

### Level three

#### Level four

##### Level five

###### Level six

The end of the document.
