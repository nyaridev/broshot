//! Search: Mirage's switch, and the user's own rules for tags: a screenshot whose words have the one gets the other.

// ── Imports ───────────────────────────────
use broshot_core::tags::{self, Rule};
use iro_ui::rune::{El, TextEdit, el, row};
use iro_ui::style::Look;
use iro_ui::{Button, IconButton, Size, TextField, icons};

use crate::app::App;
use crate::motion;
use crate::parts::fields;
use crate::parts::rows::{card, setting, switch, under};
use crate::theme::{px, words};

// ── Types ─────────────────────────────────
#[derive(Default)]
pub struct Typed {
    find: TextEdit,
    tag: TextEdit,
}

// ── Private helpers ───────────────────────
fn add(s: &mut App) {
    let typed = &mut s.settings_page.rule;
    let find = typed.find.text.trim().to_string();
    let Some(tag) = tags::clean(&typed.tag.text).filter(|_| !find.is_empty()) else { return };
    typed.find.replace_text("");
    typed.tag.replace_text("");
    let rule = Rule { find, tag };
    let rules = &mut s.settings.mirage.rules;
    if !rules.contains(&rule) {
        rules.push(rule);
    }
}

fn rule(look: &Look, at: usize, rule: &Rule) -> El {
    let remove = move |s: &mut App| {
        let rules = &mut s.settings.mirage.rules;
        if at < rules.len() {
            rules.remove(at);
        }
    };
    let button = IconButton::new(&icons::CLOSE, format!("Remove the rule for {}", rule.find));
    let button = button.key(format!("remove-rule-{at}")).on_press(remove);
    let line = setting(at == 0, &format!("\"{}\"", rule.find), move |c| button.build(c));
    let line = line.description(format!("Adds the tag {}", rule.tag)).build(look);
    motion::line(look, format!("rule-{}-{}", rule.find, rule.tag), line)
}

/// The two fields for a new rule.
fn new_rule(s: &App, look: &Look) -> El {
    let typed = &s.settings_page.rule;
    let gap = px(look, "--iro-space-2");
    let field = |key: &str, label: &str, hint: &str, edit, lens: fn(&mut App) -> &mut TextEdit| {
        let field = TextField::new(key, edit).label(label).placeholder(hint).size(Size::Sm).on_edit(lens);
        el().grow(1.0).flex_basis(0.0).min_w(0.0).child(fields::on_enter(field.build(look), add).w_full())
    };
    let find = field("rule-find", "Words to find", "invoice", &typed.find, |s| &mut s.settings_page.rule.find);
    let tag = field("rule-tag", "Tag to add", "bills", &typed.tag, |s| &mut s.settings_page.rule.tag);
    let ready = !typed.find.text.trim().is_empty() && !typed.tag.text.trim().is_empty();
    let button = Button::new("Add").key("add-rule").size(Size::Sm).disabled(!ready).on_press(add);
    let to = words(look, "adds", "--iro-text-sm", "--iro-fg-2");
    let line =
        row().w_full().gap(gap).items_center().px(px(look, "--iro-space-3")).pt(gap).pb(px(look, "--iro-space-3"));
    line.child(find).child(to).child(tag).child(button.build(look)).key("new-rule")
}

/// The user's rules, and the fields for a new one.
fn tags_card(s: &App, look: &Look) -> El {
    let mut lines: Vec<El> = s.settings.mirage.rules.iter().enumerate().map(|(at, one)| rule(look, at, one)).collect();
    // Said here, as this is where someone looks who moves to another PC.
    let kept = "Tags you add by hand are kept only on this PC.";
    let kept = words(look, kept, "--iro-text-sm", "--iro-fg-3").wrap();
    lines.extend([new_rule(s, look), under(look, kept).key("kept")]);
    let about = "A screenshot with these words in its text, title or app gets the tag.";
    card(look, "Automatic tags", Some(about), None, lines)
}

// ── Public API ────────────────────────────
pub fn cards(s: &App, look: &Look) -> Vec<El> {
    let about = "Finds the words and things in a screenshot, so you can search for them. It all stays on this PC.";
    let on = switch(look, true, ("Read new screenshots", about), s.settings.mirage.on, |s| {
        s.settings.mirage.on = !s.settings.mirage.on;
    });
    vec![card(look, "Reading with Mirage", None, None, vec![on]), tags_card(s, look)]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake;

    #[test]
    fn a_rule_is_added_once_and_only_whole() {
        let mut s = fake::app();
        s.settings.mirage.rules.clear();
        add(&mut s);
        for _ in 0..2 {
            s.settings_page.rule = Typed { find: TextEdit::new(" Invoice "), tag: TextEdit::new("Bills") };
            add(&mut s);
        }
        assert_eq!(s.settings.mirage.rules, [Rule { find: "Invoice".into(), tag: "bills".into() }]);
        assert!(s.settings_page.rule.find.text.is_empty());
    }
}
