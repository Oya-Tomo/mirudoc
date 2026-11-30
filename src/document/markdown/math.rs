use std::collections::HashMap;

use crate::document::markdown::translate::string;
use crate::typeset::{Manuscript, Typesetter};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Formula {
    pub latex: String,
    pub block: bool,
}

#[derive(Default)]
pub struct Formulas {
    verdicts: HashMap<String, Option<String>>,
}

impl Formulas {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn definitions(&mut self, formulas: &[Formula], typesetter: &mut Typesetter) -> String {
        let mut pending: Vec<(&str, String)> = Vec::new();
        for formula in formulas {
            let latex = formula.latex.as_str();
            if !self.verdicts.contains_key(latex) && pending.iter().all(|(seen, _)| *seen != latex)
            {
                pending.push((latex, tylax::latex_to_typst(latex)));
            }
        }
        let codes: Vec<&str> = pending.iter().map(|(_, code)| code.as_str()).collect();
        let together = !codes.is_empty() && compiles(&codes, typesetter);
        for (latex, code) in &pending {
            let usable = together || compiles(&[code], typesetter);
            self.verdicts
                .insert((*latex).to_owned(), usable.then(|| code.clone()));
        }
        let definitions = formulas
            .iter()
            .enumerate()
            .map(|(index, formula)| {
                let value = match self.verdicts.get(&formula.latex).cloned().flatten() {
                    Some(code) => format!("tex({}, block: {})", string(&code), formula.block),
                    None => {
                        let delimiter = if formula.block { "$$" } else { "$" };
                        format!(
                            "raw(block: {}, {})",
                            formula.block,
                            string(&format!("{delimiter}{}{delimiter}", formula.latex))
                        )
                    }
                };
                format!("#let mirudoc-formula-{index} = {value};\n")
            })
            .collect();
        self.verdicts
            .retain(|latex, _| formulas.iter().any(|formula| formula.latex == *latex));
        definitions
    }
}

fn compiles(codes: &[&str], typesetter: &mut Typesetter) -> bool {
    let text = codes
        .iter()
        .map(|code| format!("#math.equation(eval({}, mode: \"math\"))\n", string(code)))
        .collect();
    typesetter.set_manuscript(Manuscript {
        text,
        attachments: Vec::new(),
    });
    typesetter.compile().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TypstConfig;

    fn typesetter() -> Typesetter {
        let config = TypstConfig {
            system_fonts: false,
            ..TypstConfig::default()
        };
        Typesetter::for_manuscript(&std::env::temp_dir(), &config).expect("the temp dir exists")
    }

    fn formula(latex: &str, block: bool) -> Formula {
        Formula {
            latex: latex.to_owned(),
            block,
        }
    }

    #[test]
    fn usable_formulas_become_tex_and_the_rest_raw() {
        let mut typesetter = typesetter();
        let mut formulas = Formulas::new();
        let list = [
            formula("\\frac{a}{b}", false),
            formula("\\hbar", false),
            formula("\\frac{a", true),
            formula("\\undefinedcommand{x}", false),
            formula("\\xrightarrow{f}", true),
        ];
        let definitions = formulas.definitions(&list, &mut typesetter);
        let lines: Vec<&str> = definitions.lines().collect();
        assert_eq!(lines.len(), 5);
        assert!(
            lines[0].starts_with("#let mirudoc-formula-0 = tex("),
            "{}",
            lines[0]
        );
        assert!(lines[0].ends_with(", block: false);"));
        assert_eq!(
            lines[1],
            "#let mirudoc-formula-1 = raw(block: false, \"$\\\\hbar$\");"
        );
        assert!(lines[2].starts_with("#let mirudoc-formula-2 = raw(block: true, \"$$"));
        assert!(lines[3].contains("raw(block: false, \"$\\\\undefinedcommand{x}$\")"));
        assert!(
            lines[4].starts_with("#let mirudoc-formula-4 = tex("),
            "{}",
            lines[4]
        );
        assert!(lines[4].ends_with(", block: true);"));
    }

    #[test]
    fn verdicts_are_remembered_and_pruned() {
        let mut typesetter = typesetter();
        let mut formulas = Formulas::new();
        let first = [formula("x^2", false), formula("\\hbar", true)];
        formulas.definitions(&first, &mut typesetter);
        assert_eq!(formulas.verdicts.len(), 2);
        let second = [formula("x^2", true), formula("x^2", false)];
        let definitions = formulas.definitions(&second, &mut typesetter);
        assert_eq!(formulas.verdicts.len(), 1);
        assert!(definitions.contains("#let mirudoc-formula-0 = tex("));
        assert!(definitions.contains("#let mirudoc-formula-1 = tex("));
        assert_eq!(formulas.definitions(&[], &mut typesetter), "");
        assert!(formulas.verdicts.is_empty());
    }

    #[test]
    fn pseudo_random_formulas_each_get_a_definition() {
        let fragments = [
            "\\", "{", "}", "^", "_", "&", "$", "#", "%", "\"", "\\frac", "\\begin{", "\\end{",
            "\\left", "\\right", "matrix", "x", "Q", "7", "0", "α", "日", " ", "\\sqrt", "[", "]",
            "(", ")", "\\\\",
        ];
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let list: Vec<Formula> = (0..300)
            .map(|index| {
                let length = next() % 12 + 1;
                let latex = (0..length)
                    .map(|_| {
                        let pick = next() % fragments.len() as u64;
                        fragments[usize::try_from(pick).expect("the index fits")]
                    })
                    .collect();
                Formula {
                    latex,
                    block: index % 3 == 0,
                }
            })
            .collect();
        let mut typesetter = typesetter();
        let definitions = Formulas::new().definitions(&list, &mut typesetter);
        assert_eq!(definitions.lines().count(), list.len());
        for (index, line) in definitions.lines().enumerate() {
            assert!(
                line.starts_with(&format!("#let mirudoc-formula-{index} = ")),
                "{line}"
            );
        }
    }
}
