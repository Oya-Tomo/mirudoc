use std::collections::HashMap;
use std::mem;
use std::ops::Range;

use pulldown_cmark::{Alignment, CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

use crate::document::markdown::math::Formula;

#[derive(Debug, Clone, Copy)]
pub struct Syntax {
    pub tables: bool,
    pub footnotes: bool,
    pub strikethrough: bool,
    pub task_lists: bool,
    pub math: bool,
}

pub struct Translation {
    pub typst: String,
    pub formulas: Vec<Formula>,
    pub blocks: Vec<Range<usize>>,
}

pub fn translate(
    markdown: &str,
    syntax: Syntax,
    attach: &mut dyn FnMut(&str) -> Option<String>,
) -> Translation {
    Translator::new(markdown, syntax, attach).run()
}

struct Translator<'a> {
    markdown: &'a str,
    options: Options,
    attach: &'a mut dyn FnMut(&str) -> Option<String>,
    output: String,
    footnotes: HashMap<String, usize>,
    definitions: String,
    defining: Vec<(usize, String)>,
    lists: Vec<(usize, bool)>,
    items: Vec<bool>,
    code: Option<(String, String)>,
    html: Option<String>,
    alt: Option<(String, String, usize)>,
    formulas: Vec<Formula>,
    blocks: Vec<Range<usize>>,
}

impl<'a> Translator<'a> {
    fn new(
        markdown: &'a str,
        syntax: Syntax,
        attach: &'a mut dyn FnMut(&str) -> Option<String>,
    ) -> Self {
        let mut options = Options::empty();
        options.set(Options::ENABLE_TABLES, syntax.tables);
        options.set(Options::ENABLE_FOOTNOTES, syntax.footnotes);
        options.set(Options::ENABLE_STRIKETHROUGH, syntax.strikethrough);
        options.set(Options::ENABLE_TASKLISTS, syntax.task_lists);
        options.set(Options::ENABLE_MATH, syntax.math);
        let mut footnotes = HashMap::new();
        for event in Parser::new_ext(markdown, options) {
            if let Event::Start(Tag::FootnoteDefinition(label)) = event {
                let index = footnotes.len();
                footnotes.entry(label.to_lowercase()).or_insert(index);
            }
        }
        Self {
            markdown,
            options,
            attach,
            output: String::new(),
            footnotes,
            definitions: String::new(),
            defining: Vec::new(),
            lists: Vec::new(),
            items: Vec::new(),
            code: None,
            html: None,
            alt: None,
            formulas: Vec::new(),
            blocks: Vec::new(),
        }
    }

    fn run(mut self) -> Translation {
        for (event, range) in Parser::new_ext(self.markdown, self.options).into_offset_iter() {
            let unit = self.alt.is_none()
                && match &event {
                    Event::Start(Tag::Item) => {
                        self.items.iter().filter(|&&item| !item).count() == self.lists.len()
                    }
                    Event::Start(Tag::List(_) | Tag::FootnoteDefinition(_)) => false,
                    Event::Start(_) | Event::Rule => self.items.is_empty(),
                    _ => false,
                };
            let marker = format!("#metadata({})<mirudoc-block>", self.blocks.len());
            let item = matches!(event, Event::Start(Tag::Item));
            if unit {
                let start = match event {
                    Event::Start(Tag::CodeBlock(CodeBlockKind::Indented)) => self.markdown
                        [..range.start]
                        .rfind('\n')
                        .map_or(0, |newline| newline + 1),
                    _ => range.start,
                };
                self.blocks.push(start..range.end);
                if !item {
                    self.output.push_str(&marker);
                }
            }
            match event {
                Event::Start(tag) => {
                    self.start(tag);
                    if unit && item {
                        self.output.push_str(&marker);
                    }
                }
                Event::End(tag) => self.end(tag),
                Event::Text(text) => self.text(&text),
                Event::Code(code) => {
                    if let Some((_, alt, _)) = &mut self.alt {
                        alt.push_str(&code);
                    } else {
                        self.output.push_str(&format!("#raw({});", string(&code)));
                    }
                }
                Event::InlineMath(latex) => self.math(&latex, false),
                Event::DisplayMath(latex) => self.math(&latex, true),
                Event::Html(html) => match &mut self.html {
                    Some(block) => block.push_str(&html),
                    None => self.html(&html),
                },
                Event::InlineHtml(html) => self.html(&html),
                Event::FootnoteReference(label) => {
                    let index = self.footnotes.get(&label.to_lowercase()).copied();
                    match index.filter(|_| self.defining.is_empty() && self.alt.is_none()) {
                        Some(index) => self
                            .output
                            .push_str(&format!("#footnote(mirudoc-footnote-{index});")),
                        None => self.text(&format!("[^{label}]")),
                    }
                }
                Event::SoftBreak => self.text(" "),
                Event::HardBreak => {
                    if self.alt.is_some() {
                        self.text(" ");
                    } else {
                        self.output.push_str("#linebreak();");
                    }
                }
                Event::Rule => self.output.push_str("\n#line(length: 100%);\n"),
                Event::TaskListMarker(checked) => self.text(if checked { "☑ " } else { "☐ " }),
            }
        }
        self.output
            .push_str(&format!("#metadata({})<mirudoc-block>", self.blocks.len()));
        Translation {
            typst: self.definitions + &self.output,
            formulas: self.formulas,
            blocks: self.blocks,
        }
    }

    fn start(&mut self, tag: Tag<'a>) {
        if let Some((_, _, depth)) = &mut self.alt {
            *depth += 1;
            return;
        }
        if matches!(tag, Tag::Paragraph)
            && self.items.last() == Some(&true)
            && let Some((_, loose)) = self.lists.last_mut()
        {
            *loose = true;
        }
        self.items.push(matches!(tag, Tag::Item));
        match tag {
            Tag::Paragraph
            | Tag::TableRow
            | Tag::MetadataBlock(_)
            | Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition
            | Tag::Superscript
            | Tag::Subscript => {}
            Tag::Heading { level, .. } => self
                .output
                .push_str(&format!("\n#heading(level: {})[", level as usize)),
            Tag::BlockQuote(_) => self.output.push_str("\n#quote(block: true)["),
            Tag::CodeBlock(kind) => {
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => info
                        .split_whitespace()
                        .next()
                        .unwrap_or_default()
                        .to_owned(),
                    CodeBlockKind::Indented => String::new(),
                };
                self.code = Some((lang, String::new()));
            }
            Tag::HtmlBlock => self.html = Some(String::new()),
            Tag::List(first) => {
                self.output.push_str(match first {
                    Some(_) => "\n#enum(",
                    None => "\n#list(",
                });
                self.lists.push((self.output.len(), false));
                if let Some(first) = first {
                    self.output.push_str(&format!("start: {first}, "));
                }
            }
            Tag::Item => self.output.push('['),
            Tag::FootnoteDefinition(label) => {
                let saved = mem::take(&mut self.output);
                self.defining.push((
                    self.footnotes
                        .get(&label.to_lowercase())
                        .copied()
                        .expect("every definition was collected beforehand"),
                    saved,
                ));
            }
            Tag::Table(alignments) => {
                let columns = alignments.len();
                let alignments: String = alignments
                    .iter()
                    .map(|alignment| match alignment {
                        Alignment::None => "auto, ",
                        Alignment::Left => "left, ",
                        Alignment::Center => "center, ",
                        Alignment::Right => "right, ",
                    })
                    .collect();
                self.output.push_str(&format!(
                    "\n#table(columns: {columns}, align: ({alignments}), "
                ));
            }
            Tag::TableHead => self.output.push_str("table.header("),
            Tag::TableCell => self.output.push('['),
            Tag::Emphasis => self.output.push_str("#emph["),
            Tag::Strong => self.output.push_str("#strong["),
            Tag::Strikethrough => self.output.push_str("#strike["),
            Tag::Link { dest_url, .. } => {
                if (1..=8000).contains(&dest_url.len()) {
                    self.output
                        .push_str(&format!("#link({})[", string(&dest_url)));
                } else {
                    self.output.push_str("#[");
                }
            }
            Tag::Image { dest_url, .. } => {
                self.alt = Some((dest_url.into_string(), String::new(), 0));
            }
        }
    }

    fn end(&mut self, tag: TagEnd) {
        if let Some((destination, alt, depth)) = &mut self.alt {
            if *depth > 0 {
                *depth -= 1;
                return;
            }
            let destination = mem::take(destination);
            let alt = mem::take(alt);
            self.alt = None;
            self.picture(&destination, &alt, None);
            self.items.pop();
            return;
        }
        self.items.pop();
        match tag {
            TagEnd::TableRow
            | TagEnd::MetadataBlock(_)
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::Superscript
            | TagEnd::Subscript
            | TagEnd::Image => {}
            TagEnd::Paragraph => self.output.push_str("\n\n"),
            TagEnd::Heading(_) | TagEnd::BlockQuote(_) => self.output.push_str("];\n"),
            TagEnd::Table => self.output.push_str(");\n"),
            TagEnd::CodeBlock => {
                if let Some((lang, code)) = self.code.take() {
                    let code = code.strip_suffix('\n').unwrap_or(&code);
                    let lang = if lang.is_empty() {
                        String::new()
                    } else {
                        format!("lang: {}, ", string(&lang))
                    };
                    self.output
                        .push_str(&format!("\n#raw(block: true, {lang}{});\n", string(code)));
                }
            }
            TagEnd::HtmlBlock => {
                if let Some(html) = self.html.take() {
                    self.html(&html);
                }
                self.output.push_str("\n\n");
            }
            TagEnd::List(_) => {
                if let Some((offset, true)) = self.lists.pop() {
                    self.output.insert_str(offset, "tight: false, ");
                }
                self.output.push_str(");\n");
            }
            TagEnd::Item | TagEnd::TableCell => self.output.push_str("], "),
            TagEnd::FootnoteDefinition => {
                if let Some((index, saved)) = self.defining.pop() {
                    let body = mem::replace(&mut self.output, saved);
                    self.definitions
                        .push_str(&format!("#let mirudoc-footnote-{index} = [{body}];\n"));
                }
            }
            TagEnd::TableHead => self.output.push_str("), "),
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough | TagEnd::Link => {
                self.output.push_str("];");
            }
        }
    }

    fn text(&mut self, text: &str) {
        if let Some((_, code)) = &mut self.code {
            code.push_str(text);
        } else if let Some((_, alt, _)) = &mut self.alt {
            alt.push_str(text);
        } else {
            self.output.push_str(&format!("#{};", string(text)));
        }
    }

    fn math(&mut self, latex: &str, block: bool) {
        if self.alt.is_some() {
            let delimiter = if block { "$$" } else { "$" };
            self.text(&format!("{delimiter}{latex}{delimiter}"));
            return;
        }
        self.output
            .push_str(&format!("#mirudoc-formula-{};", self.formulas.len()));
        self.formulas.push(Formula {
            latex: latex.to_owned(),
            block,
        });
    }

    fn html(&mut self, html: &str) {
        if self.alt.is_some() {
            return;
        }
        let mut rest = html;
        while let Some(start) = rest.find('<') {
            rest = &rest[start..];
            if let Some(comment) = rest.strip_prefix("<!--") {
                let Some(end) = comment.find("-->") else {
                    return;
                };
                rest = &comment[end + 3..];
                continue;
            }
            let end = rest.find('>').unwrap_or(rest.len());
            let tag = &rest[1..end];
            rest = &rest[(end + 1).min(rest.len())..];
            let name_end = tag
                .find(|c: char| c.is_ascii_whitespace() || c == '/')
                .unwrap_or(tag.len());
            match tag[..name_end].to_ascii_lowercase().as_str() {
                "br" => self.output.push_str("#linebreak();"),
                "img" => {
                    let mut attributes = HashMap::new();
                    let mut cursor = &tag[name_end..];
                    loop {
                        cursor = cursor
                            .trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
                        if cursor.is_empty() {
                            break;
                        }
                        let name_end = cursor
                            .find(|c: char| c.is_ascii_whitespace() || c == '=' || c == '/')
                            .unwrap_or(cursor.len());
                        let name = cursor[..name_end].to_ascii_lowercase();
                        cursor = cursor[name_end..].trim_start();
                        let Some(value) = cursor.strip_prefix('=') else {
                            attributes.insert(name, String::new());
                            continue;
                        };
                        let value = value.trim_start();
                        let (value, remainder) = match value.chars().next() {
                            Some(quote @ ('"' | '\'')) => {
                                let inner = &value[1..];
                                let close = inner.find(quote).unwrap_or(inner.len());
                                (&inner[..close], &inner[(close + 1).min(inner.len())..])
                            }
                            _ => {
                                let close = value
                                    .find(|c: char| c.is_ascii_whitespace())
                                    .unwrap_or(value.len());
                                (&value[..close], &value[close..])
                            }
                        };
                        attributes.insert(name, value.to_owned());
                        cursor = remainder;
                    }
                    let Some(source) = attributes.get("src") else {
                        continue;
                    };
                    let width = attributes.get("width").and_then(|width| {
                        let width = width.trim();
                        if let Some(percent) = width.strip_suffix('%') {
                            let percent = percent.trim().parse::<f64>().ok()?;
                            (percent.is_finite() && percent > 0.0).then(|| format!("{percent}%"))
                        } else {
                            let pixels = width.strip_suffix("px").unwrap_or(width).trim();
                            let pixels = pixels.parse::<f64>().ok()?;
                            (pixels.is_finite() && pixels > 0.0)
                                .then(|| format!("{}pt", pixels * 0.75))
                        }
                    });
                    let alt = attributes.get("alt").cloned().unwrap_or_default();
                    self.picture(source, &alt, width.as_deref());
                }
                _ => {}
            }
        }
    }

    fn picture(&mut self, destination: &str, alt: &str, width: Option<&str>) {
        let output = match (self.attach)(destination) {
            Some(path) => {
                let width = width.map_or_else(String::new, |width| format!(", width: {width}"));
                format!("#picture({}, alt: {}{width});", string(&path), string(alt))
            }
            None => format!(
                "#missing-picture({}, {});",
                string(alt),
                string(destination)
            ),
        };
        self.output.push_str(&output);
    }
}

pub fn string(text: &str) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');
    for character in text.chars() {
        match character {
            '\\' => literal.push_str("\\\\"),
            '"' => literal.push_str("\\\""),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            character if character.is_control() => {
                literal.push_str(&format!("\\u{{{:x}}}", u32::from(character)));
            }
            character => literal.push(character),
        }
    }
    literal.push('"');
    literal
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Syntax {
        Syntax {
            tables: true,
            footnotes: true,
            strikethrough: true,
            task_lists: true,
            math: true,
        }
    }

    fn convert_with(markdown: &str, syntax: Syntax) -> String {
        let typst = translate(markdown, syntax, &mut |destination| {
            (destination == "ok.png").then(|| "images/0.png".to_owned())
        })
        .typst;
        unmarked(&typst)
    }

    fn unmarked(typst: &str) -> String {
        let mut rest = typst;
        let mut output = String::new();
        while let Some(start) = rest.find("#metadata(") {
            output.push_str(&rest[..start]);
            let end = rest[start..]
                .find(")<mirudoc-block>")
                .expect("every marker is labelled");
            rest = &rest[start + end + ")<mirudoc-block>".len()..];
        }
        output + rest
    }

    fn markers(typst: &str) -> Vec<(usize, &str)> {
        typst
            .match_indices("#metadata(")
            .map(|(start, _)| {
                let tail = &typst[start + "#metadata(".len()..];
                let end = tail
                    .find(")<mirudoc-block>")
                    .expect("every marker is labelled");
                let number = tail[..end].parse().expect("markers are numbered");
                (number, &tail[end + ")<mirudoc-block>".len()..])
            })
            .collect()
    }

    fn convert(markdown: &str) -> String {
        convert_with(markdown, all())
    }

    #[test]
    fn string_escapes_typst_literals() {
        assert_eq!(string("plain"), "\"plain\"");
        assert_eq!(string("a\"b"), "\"a\\\"b\"");
        assert_eq!(string("a\\b"), "\"a\\\\b\"");
        assert_eq!(string("a\nb\r\tc"), "\"a\\nb\\r\\tc\"");
        assert_eq!(string("#let $x$ *y*"), "\"#let $x$ *y*\"");
        assert_eq!(string("\u{0}\u{7f}"), "\"\\u{0}\\u{7f}\"");
    }

    #[test]
    fn text_is_emitted_only_through_string_literals() {
        assert_eq!(convert("a #b ]; c"), "#\"a #b \";#\"]\";#\"; c\";\n\n");
    }

    #[test]
    fn headings_and_inline_styles() {
        let output = convert("## Title *em* **strong** ~~gone~~ `code`");
        assert_eq!(
            output,
            "\n#heading(level: 2)[#\"Title \";#emph[#\"em\";];#\" \";#strong[#\"strong\";];\
             #\" \";#strike[#\"gone\";];#\" \";#raw(\"code\");];\n"
        );
    }

    #[test]
    fn code_blocks_keep_the_language() {
        let output = convert("```rust\nfn main() {}\n```\n\n```mermaid\ngraph TD;\n```");
        assert!(output.contains("#raw(block: true, lang: \"rust\", \"fn main() {}\");"));
        assert!(output.contains("#raw(block: true, lang: \"mermaid\", \"graph TD;\");"));
        assert!(convert("    indented\n").contains("#raw(block: true, \"indented\");"));
    }

    #[test]
    fn lists_keep_nesting_start_and_looseness() {
        let output = convert("- a\n  - b\n- c\n");
        assert_eq!(
            output,
            "\n#list([#\"a\";\n#list([#\"b\";], );\n], [#\"c\";], );\n"
        );
        let ordered = convert("3. x\n4. y\n");
        assert!(ordered.starts_with("\n#enum(start: 3, [#\"x\";], "));
        let loose = convert("- a\n\n- b\n");
        assert!(loose.starts_with("\n#list(tight: false, [#\"a\";\n\n], "));
    }

    #[test]
    fn task_lists_get_boxes() {
        let output = convert("- [ ] open\n- [x] done\n");
        assert!(output.contains("#\"☐ \";#\"open\";"));
        assert!(output.contains("#\"☑ \";#\"done\";"));
    }

    #[test]
    fn tables_keep_alignment_and_header() {
        let output = convert("| a | b | c |\n|:--|:-:|--:|\n| 1 | 2 | 3 |\n");
        assert_eq!(
            output,
            "\n#table(columns: 3, align: (left, center, right, ), table.header([#\"a\";], \
             [#\"b\";], [#\"c\";], ), [#\"1\";], [#\"2\";], [#\"3\";], );\n"
        );
    }

    #[test]
    fn quotes_rules_links_and_breaks() {
        let output = convert("> q\n\n---\n\n[t](https://e.com) a\\\nb\nc");
        assert!(output.contains("\n#quote(block: true)[#\"q\";\n\n];\n"));
        assert!(output.contains("\n#line(length: 100%);\n"));
        assert!(output.contains("#link(\"https://e.com\")[#\"t\";];"));
        assert!(
            output.contains("#\" a\";#linebreak();#\"b\";#\" \";#\"c\";"),
            "{output}"
        );
        assert!(convert("[t]()").contains("#[#\"t\";];"));
    }

    #[test]
    fn footnotes_are_bound_before_the_body() {
        let output = convert("x[^n] y[^undefined]\n\n[^n]: note[^n]\n");
        assert!(output.starts_with("#let mirudoc-footnote-0 = [#\"note\";#\"[^n]\";\n\n];\n"));
        assert!(output.contains("#footnote(mirudoc-footnote-0);"));
        assert!(!output.contains("mirudoc-footnote-1"), "{output}");
        assert!(output.contains("#\"^undefined\";"), "{output}");
    }

    #[test]
    fn disabled_extensions_stay_text() {
        let none = Syntax {
            tables: false,
            footnotes: false,
            strikethrough: false,
            task_lists: false,
            math: false,
        };
        let output = convert_with(
            "~~s~~ $x$ x[^n]\n\n[^n]: d\n\n- [ ] t\n\n| a |\n|---|\n",
            none,
        );
        assert!(!output.contains("#strike"));
        assert!(!output.contains("mirudoc-formula"));
        assert!(!output.contains("#footnote"));
        assert!(!output.contains("☐"));
        assert!(!output.contains("#table"));
    }

    #[test]
    fn formulas_are_collected_and_referenced() {
        let translation = translate(
            "$a$ and $$\\frac{1}{2}$$ ![$b$](gone.png)",
            all(),
            &mut |_| None,
        );
        assert_eq!(
            unmarked(&translation.typst),
            "#mirudoc-formula-0;#\" and \";#mirudoc-formula-1;#\" \";\
             #missing-picture(\"$b$\", \"gone.png\");\n\n"
        );
        assert_eq!(
            translation.formulas,
            [
                Formula {
                    latex: "a".to_owned(),
                    block: false
                },
                Formula {
                    latex: "\\frac{1}{2}".to_owned(),
                    block: true
                },
            ]
        );
    }

    #[test]
    fn images_attach_or_fall_back() {
        assert!(
            convert("![alt *x*](ok.png)").contains("#picture(\"images/0.png\", alt: \"alt x\");")
        );
        assert!(
            convert("![alt](https://e.com/a.png)")
                .contains("#missing-picture(\"alt\", \"https://e.com/a.png\");")
        );
    }

    #[test]
    fn html_images_and_breaks() {
        let output = convert("a<br>b <img src=\"ok.png\" alt='A' width=\"200\">");
        assert!(output.contains("#\"a\";#linebreak();#\"b \";"));
        assert!(output.contains("#picture(\"images/0.png\", alt: \"A\", width: 150pt);"));
        let block = convert("<p align=\"center\">\n  <img src=ok.png width=50%>\n</p>\n");
        assert_eq!(
            block,
            "#picture(\"images/0.png\", alt: \"\", width: 50%);\n\n"
        );
        assert!(convert("<img src=\"ok.png\" width=\"wide\">").contains("alt: \"\");"));
        assert!(
            convert("<!-- <img src=\"ok.png\"> -->\n<div>x</div>\n")
                .chars()
                .all(|c| c == '\n')
        );
        assert!(
            convert("<img alt=\"x\" src=\"gone.png\">")
                .contains("#missing-picture(\"x\", \"gone.png\");")
        );
    }

    #[test]
    fn html_blocks_end_the_paragraph_and_inline_html_stays_inline() {
        assert_eq!(
            convert("<img src=\"ok.png\" alt=\"x\" width=\"160\">\n\nSVG text:\n"),
            "#picture(\"images/0.png\", alt: \"x\", width: 120pt);\n\n#\"SVG text:\";\n\n"
        );
        assert_eq!(
            convert("a<br>b <img src=\"ok.png\"> c\n"),
            "#\"a\";#linebreak();#\"b \";#picture(\"images/0.png\", alt: \"\");#\" c\";\n\n"
        );
    }

    #[test]
    fn blocks_cover_the_source_of_each_unit() {
        let markdown = "# Title\n\nPara one\ncontinues.\n\n```rust\nfn main() {}\n```\n\n\
                        | a | b |\n|---|---|\n| 1 | 2 |\n\n> quoted\n>\n> - inner\n\n\
                        - parent\n  - child\n- [ ] task\n\nText[^n]\n\n[^n]: note\n\n---\n\n\
                        <div>\nhtml\n</div>\n\n$$\nx^2\n$$\n";
        let translation = translate(markdown, all(), &mut |_| None);
        let units: Vec<&str> = translation
            .blocks
            .iter()
            .map(|range| markdown[range.clone()].trim_end_matches('\n'))
            .collect();
        assert_eq!(
            units,
            [
                "# Title",
                "Para one\ncontinues.",
                "```rust\nfn main() {}\n```",
                "| a | b |\n|---|---|\n| 1 | 2 |",
                "> quoted\n>\n> - inner",
                "- parent\n  - child",
                "- child",
                "- [ ] task",
                "Text[^n]",
                "---",
                "<div>\nhtml\n</div>",
                "$$\nx^2\n$$",
            ]
        );
        let markers = markers(&translation.typst);
        assert_eq!(markers.len(), translation.blocks.len() + 1);
        assert!(
            markers
                .iter()
                .enumerate()
                .all(|(index, &(number, _))| index == number),
            "{markers:?}"
        );
        let definition = translation
            .typst
            .split("#let mirudoc-footnote-0 = [")
            .nth(1)
            .and_then(|rest| rest.split("];\n").next())
            .expect("the footnote is defined");
        assert!(!definition.contains("#metadata("), "{definition}");
        assert!(
            translation.typst.contains("\n#list(["),
            "{}",
            translation.typst
        );
    }

    #[test]
    fn markers_go_first_in_list_items_and_are_never_followed_by_text() {
        let translation = translate("- a\n  - b\n", all(), &mut |_| None);
        assert_eq!(
            translation.typst,
            "\n#list([#metadata(0)<mirudoc-block>#\"a\";\n\
             #list([#metadata(1)<mirudoc-block>#\"b\";], );\n], );\n\
             #metadata(2)<mirudoc-block>"
        );
        let markdown = "# H\n\npara *em* `c`\n\n- \n- x\n\n1. y\n\n```\nz\n```\n\n\
                        <img src=\"a.png\">\n\n> q\n\n---\n\n| a |\n|---|\n\n$x$ ![i](a.png)\n";
        let typst = translate(markdown, all(), &mut |_| None).typst;
        for (number, rest) in markers(&typst) {
            assert!(
                rest.is_empty() || rest.starts_with(['#', '\n', ']']),
                "marker {number} is followed by {rest:?}"
            );
        }
    }

    #[test]
    fn units_inside_quotes_and_footnotes_are_not_split() {
        let markdown = "> - a\n>   - b\n\n[^n]: - c\n";
        let translation = translate(markdown, all(), &mut |_| None);
        let units: Vec<&str> = translation
            .blocks
            .iter()
            .map(|range| markdown[range.clone()].trim_end_matches('\n'))
            .collect();
        assert_eq!(units, ["> - a\n>   - b"]);
    }

    #[test]
    fn indented_code_blocks_keep_the_indentation_of_their_first_line() {
        let markdown = "Text\n\n    first\n    second\n\n- item\n  - nested\n";
        let translation = translate(markdown, all(), &mut |_| None);
        let units: Vec<&str> = translation
            .blocks
            .iter()
            .map(|range| markdown[range.clone()].trim_end_matches('\n'))
            .collect();
        assert_eq!(
            units,
            [
                "Text",
                "    first\n    second",
                "- item\n  - nested",
                "- nested"
            ]
        );
        let first = translate("    only\n", all(), &mut |_| None);
        assert_eq!(first.blocks.first(), Some(&(0..9)));
        assert_eq!(first.blocks.len(), 1);
    }
}
