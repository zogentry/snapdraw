//! The vertex menu's draft, ranked suggestions and submission policy.
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LabelEffect {
    Ignore,
    Handled,
    Commit,
    Close,
}

#[derive(Default)]
struct Candidate {
    label: String,
    lower: String,
    element: bool,
    composite: bool,
}

#[wasm_bindgen]
#[derive(Default)]
pub struct LabelEditor {
    candidates: Vec<Candidate>,
    matches: Vec<u32>,
    draft: String,
    open: bool,
    focus: usize,
    navigated: bool,
}

#[wasm_bindgen]
impl LabelEditor {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, label: &str, element: bool, composite: bool) {
        self.candidates.push(Candidate {
            label: label.to_owned(),
            lower: label.to_lowercase(),
            element,
            composite,
        });
    }

    pub fn reset(&mut self, value: &str) {
        self.input(value);
        self.open = false;
    }

    pub fn input(&mut self, value: &str) {
        self.draft = value.to_owned();
        self.open = !value.is_empty();
        self.focus = 0;
        self.navigated = false;
        self.rank();
    }

    pub fn value(&self) -> String {
        self.draft.clone()
    }
    pub fn suggestions(&self) -> Vec<u32> {
        self.matches.clone()
    }
    pub fn showing(&self) -> bool {
        self.open && !self.matches.is_empty()
    }
    pub fn focused(&self) -> usize {
        self.focus
    }

    pub fn hover(&mut self, index: usize) {
        if index < self.matches.len() {
            self.focus = index;
        }
    }

    pub fn choose(&mut self, index: usize) -> LabelEffect {
        let Some(&id) = self.matches.get(index) else {
            return LabelEffect::Ignore;
        };
        self.draft = self.candidates[id as usize].label.clone();
        self.submit()
    }

    pub fn key(&mut self, key: &str) -> LabelEffect {
        match key {
            "ArrowDown" | "ArrowUp" if !self.matches.is_empty() => {
                self.navigated = true;
                self.focus = if key == "ArrowUp" {
                    self.focus.saturating_sub(1)
                } else {
                    (self.focus + 1).min(self.matches.len() - 1)
                };
                LabelEffect::Handled
            }
            "Enter" => {
                if let Some(&id) = self.matches.get(self.focus) {
                    let candidate = &self.candidates[id as usize];
                    if self.navigated || candidate.lower == self.draft.to_lowercase() {
                        return self.choose(self.focus);
                    }
                }
                self.submit()
            }
            "Tab" if self.showing() => {
                let completed = self.candidates[self.matches[0] as usize].label.clone();
                self.reset(&completed);
                LabelEffect::Handled
            }
            "Escape" if self.open => {
                self.open = false;
                self.navigated = false;
                LabelEffect::Handled
            }
            "Escape" => LabelEffect::Close,
            _ => LabelEffect::Ignore,
        }
    }
}

impl LabelEditor {
    fn rank(&mut self) {
        self.matches.clear();
        if self.draft.is_empty() {
            return;
        }
        let query = self.draft.to_lowercase();
        let short = self.draft.encode_utf16().count() == 1;
        let mut ranked = Vec::new();
        for (i, c) in self.candidates.iter().enumerate() {
            // Keep the recovered menu's stable ordering for equal scores, including
            // the lower-priority medicinal composites shown at the end of the list.
            let mut score = if c.label.starts_with(&self.draft) {
                100
            } else if c.lower.starts_with(&query) {
                50
            } else if c.lower.contains(&query) {
                10
            } else {
                0
            };
            if short && c.element {
                score += 20;
            }
            if c.composite {
                score += 5;
            }
            if c.lower == query
                && c.label.encode_utf16().count() == self.draft.encode_utf16().count()
            {
                score += 50;
            }
            if score > 0 {
                ranked.push((i as u32, score));
            }
        }
        ranked.sort_by_key(|&(_, score)| std::cmp::Reverse(score));
        self.matches
            .extend(ranked.into_iter().take(8).map(|(id, _)| id));
    }

    fn submit(&mut self) -> LabelEffect {
        self.open = false;
        if self.draft.is_empty() {
            return LabelEffect::Close;
        }
        if let Some(value) = CANONICAL
            .iter()
            .find(|s| s.eq_ignore_ascii_case(&self.draft))
        {
            self.draft = (*value).to_owned();
        }
        LabelEffect::Commit
    }
}

const CANONICAL: &[&str] = &[
    "Me", "Et", "nPr", "iPr", "nBu", "iBu", "sBu", "tBu", "nPent", "nHex", "nHept", "nOct",
    "iPent", "cPr", "cBu", "cPent", "cHex", "Cy", "Ph", "Bn", "Tol", "OMe", "OEt", "OiPr", "OtBu",
    "OAc", "OPh", "OBn", "OMs", "OTs", "OTf", "OTBS", "OTIPS", "OTES", "OTMS", "OTHP", "OPMB",
    "OMOM", "NMe2", "NEt2", "NHMe", "NHEt", "NHiPr", "NHPh", "NHBn", "NHAc", "NHBoc", "NHCbz",
    "NHFmoc", "NHTs", "NHMs", "NBoc", "NCbz", "SMe", "SEt", "SPh", "SBn", "SAc", "TMS", "TES",
    "TBS", "TBDPS", "TIPS", "Boc", "Cbz", "Fmoc", "Alloc", "Troc", "Ac", "Bz", "CHO", "COOMe",
    "COOEt", "COOtBu", "COOH", "CONH2", "CONMe2", "Ms", "Ts", "Tf", "Ns", "SO2Me", "SO2NH2", "CF3",
    "OCF3", "SCF3", "CHF2", "OCHF2", "NO2", "CN", "N3", "OH", "NH2", "SH",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn editor() -> LabelEditor {
        let mut e = LabelEditor::new();
        for (label, element, composite) in [
            ("C", true, false),
            ("O", true, false),
            ("OEt", false, true),
            ("OMe", false, true),
            ("iPr", false, false),
        ] {
            e.register(label, element, composite);
        }
        e
    }

    #[test]
    fn explicit_selection_and_raw_input() {
        let mut e = editor();
        e.input("O");
        assert_eq!(e.suggestions(), [1, 2, 3, 0]);
        assert_eq!(e.key("ArrowDown"), LabelEffect::Handled);
        assert_eq!(e.key("Enter"), LabelEffect::Commit);
        assert_eq!(e.value(), "OEt");
        e.reset("R_custom");
        assert_eq!(e.key("Enter"), LabelEffect::Commit);
        assert_eq!(e.value(), "R_custom");
        e.input("tbu");
        assert_eq!(e.key("Enter"), LabelEffect::Commit);
        assert_eq!(e.value(), "tBu");
    }

    #[test]
    fn cancel_tab_hover_and_empty_submission() {
        let mut e = editor();
        e.input("om");
        e.hover(5);
        assert_eq!(e.focused(), 0);
        assert_eq!(e.key("Tab"), LabelEffect::Handled);
        assert_eq!(e.value(), "OMe");
        assert!(!e.showing());
        assert_eq!(e.key("Tab"), LabelEffect::Ignore);
        e.input("O");
        assert_eq!(e.key("Escape"), LabelEffect::Handled);
        assert_eq!(e.key("Escape"), LabelEffect::Close);
        e.input("");
        assert_eq!(e.key("Enter"), LabelEffect::Close);
    }
}
