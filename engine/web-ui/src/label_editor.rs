//! The vertex menu's draft, ranked suggestions and submission policy.
use snapdraw_core::policy::LabelRankingPolicy;
use snapdraw_core::{canonicalize_label_case, SuggestionKind};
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
    policy: LabelRankingPolicy,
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
                self.open = true;
                self.focus = if key == "ArrowUp" {
                    self.focus.saturating_sub(1)
                } else {
                    (self.focus + 1).min(self.matches.len() - 1)
                };
                LabelEffect::Handled
            }
            "Enter" => {
                if self.showing() {
                    return self.choose(self.focus);
                }
                self.submit()
            }
            "Tab" if self.showing() => {
                let id = self
                    .matches
                    .get(self.focus)
                    .copied()
                    .unwrap_or(self.matches[0]);
                let completed = self.candidates[id as usize].label.clone();
                self.reset(&completed);
                LabelEffect::Handled
            }
            "Escape" if self.open => {
                self.open = false;
                LabelEffect::Handled
            }
            "Escape" => LabelEffect::Close,
            _ => LabelEffect::Ignore,
        }
    }
}

impl LabelEditor {
    /// Construct a `LabelEditor` with an explicit [`LabelRankingPolicy`] (dependency injection).
    #[must_use]
    pub fn with_policy(policy: LabelRankingPolicy) -> Self {
        Self {
            policy,
            ..Self::default()
        }
    }

    /// Populate all registered label suggestions from `snapdraw-core`.
    pub fn with_catalog(policy: LabelRankingPolicy) -> Self {
        let mut editor = Self::with_policy(policy);
        for item in snapdraw_core::get_all_label_suggestions() {
            editor.register(
                &item.label,
                item.kind == SuggestionKind::Element,
                item.kind == SuggestionKind::Composite,
            );
        }
        editor
    }

    fn rank(&mut self) {
        self.matches.clear();
        if self.draft.is_empty() || self.policy.max_suggestions == 0 {
            return;
        }
        let query = self.draft.to_lowercase();
        let mut ranked = Vec::new();
        for (i, c) in self.candidates.iter().enumerate() {
            // Keep the recovered menu's stable ordering for equal scores, including
            // the lower-priority medicinal composites shown at the end of the list.
            if let Some(score) = self.policy.score_candidate(
                &self.draft,
                &query,
                &c.label,
                &c.lower,
                c.element,
                c.composite,
            ) {
                ranked.push((i as u32, score));
            }
        }
        ranked.sort_by_key(|&(_, score)| std::cmp::Reverse(score));
        self.matches.extend(
            ranked
                .into_iter()
                .take(self.policy.max_suggestions)
                .map(|(id, _)| id),
        );
    }

    fn submit(&mut self) -> LabelEffect {
        self.open = false;
        if self.draft.is_empty() {
            return LabelEffect::Close;
        }
        if let Some(value) = canonicalize_label_case(&self.draft) {
            self.draft = value.to_owned();
        }
        LabelEffect::Commit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use snapdraw_core::{get_all_label_suggestions, SuggestionKind};

    fn editor() -> LabelEditor {
        let mut e = LabelEditor::new();
        for (label, element, composite) in [
            ("C", true, false),
            ("O", true, false),
            ("OEt", false, true),
            ("OMe", false, true),
            ("Boc", false, false),
            ("iPr", false, false),
        ] {
            e.register(label, element, composite);
        }
        e
    }

    fn full_catalog_editor() -> LabelEditor {
        let mut e = LabelEditor::new();
        for item in get_all_label_suggestions() {
            e.register(
                &item.label,
                item.kind == SuggestionKind::Element,
                item.kind == SuggestionKind::Composite,
            );
        }
        e
    }

    #[test]
    fn enter_commits_top_or_focused_suggestion_and_escape_allows_raw() {
        let mut e = editor();
        e.input("bo");
        assert!(e.showing());
        assert_eq!(e.focused(), 0);
        assert_eq!(e.key("Enter"), LabelEffect::Commit);
        assert_eq!(e.value(), "Boc");

        e.input("om");
        assert!(e.showing());
        assert_eq!(e.key("Enter"), LabelEffect::Commit);
        assert_eq!(e.value(), "OMe");

        e.input("O");
        assert_eq!(e.suggestions(), [1, 2, 3, 4]);
        assert_eq!(e.key("Enter"), LabelEffect::Commit);
        assert_eq!(e.value(), "O");

        e.input("O");
        assert_eq!(e.key("ArrowDown"), LabelEffect::Handled);
        assert_eq!(e.key("Enter"), LabelEffect::Commit);
        assert_eq!(e.value(), "OEt");

        e.input("O");
        e.hover(2);
        assert_eq!(e.key("Enter"), LabelEffect::Commit);
        assert_eq!(e.value(), "OMe");

        e.input("om");
        assert_eq!(e.key("Escape"), LabelEffect::Handled);
        assert!(!e.showing());
        assert_eq!(e.key("Enter"), LabelEffect::Commit);
        assert_eq!(e.value(), "om");

        for raw in ["Q", "X", "R_custom"] {
            e.input(raw);
            assert!(
                e.suggestions().is_empty(),
                "unmatched label '{raw}' must not match unrelated elements/composites"
            );
            assert!(!e.showing());
            assert_eq!(e.key("Enter"), LabelEffect::Commit);
            assert_eq!(e.value(), raw);
        }
        e.input("tbu");
        assert_eq!(e.key("Enter"), LabelEffect::Commit);
        assert_eq!(e.value(), "tBu");
    }

    #[test]
    fn full_catalog_enter_commits_top_suggestion_and_preserves_custom_inputs() {
        let mut e = full_catalog_editor();
        for (typed, expected) in [
            ("bo", "Boc"),
            ("om", "OMe"),
            ("O", "O"),
            ("N", "N"),
            ("nb", "Nb"),
            ("NB", "NBoc"),
            ("nbo", "NBoc"),
            ("cf", "Cf"),
            ("cf3", "CF3"),
            ("Q", "Q"),
            ("R1", "R1"),
        ] {
            e.input(typed);
            assert_eq!(e.key("Enter"), LabelEffect::Commit, "typed={typed}");
            assert_eq!(e.value(), expected, "typed={typed}");
        }

        e.input("om");
        assert!(e.showing());
        assert_eq!(e.key("Escape"), LabelEffect::Handled);
        assert!(!e.showing());
        assert_eq!(e.key("Enter"), LabelEffect::Commit);
        assert_eq!(e.value(), "om");
    }

    #[test]
    fn cancel_tab_hover_and_empty_submission() {
        let mut e = editor();
        e.input("O");
        e.hover(5);
        assert_eq!(e.focused(), 0);
        assert_eq!(e.key("ArrowDown"), LabelEffect::Handled);
        assert_eq!(e.key("Tab"), LabelEffect::Handled);
        assert_eq!(e.value(), "OEt");
        assert!(!e.showing());
        assert_eq!(e.key("Tab"), LabelEffect::Ignore);
        e.input("O");
        assert_eq!(e.key("Escape"), LabelEffect::Handled);
        assert_eq!(e.key("Escape"), LabelEffect::Close);
        e.input("");
        assert_eq!(e.key("Enter"), LabelEffect::Close);
    }

    #[test]
    fn custom_policy_caps_suggestions_and_reorders_matches() {
        let custom = LabelRankingPolicy {
            prefix_exact_case: 10,
            short_element_bonus: 0,
            exact_length_match_bonus: 0,
            composite_bonus: 500,
            max_suggestions: 2,
            ..LabelRankingPolicy::default()
        };
        let mut e = LabelEditor::with_policy(custom);
        for (label, element, composite) in [
            ("O", true, false),
            ("OMe", false, false),
            ("OEt", false, false),
            ("OtBu", false, true),
        ] {
            e.register(label, element, composite);
        }
        e.input("O");
        let ids = e.suggestions();
        assert_eq!(ids.len(), 2);
        assert_eq!(e.candidates[ids[0] as usize].label, "OtBu");
        assert_eq!(e.key("Enter"), LabelEffect::Commit);
        assert_eq!(e.value(), "OtBu");
    }
}
