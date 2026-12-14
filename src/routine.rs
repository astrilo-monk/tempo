//! Your own timer sequences, such as 50 minutes of focus and 10 of break,
//! three times over. A routine runs on the Pomodoro screen.

use crate::ui;
use crate::util::fmt_total;
use eframe::egui::{self, Ui};

/// The longest routine that can be run, after repeats.
const MAX_STEPS: usize = 100;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Step {
    pub focus: bool,
    pub minutes: u32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Routine {
    /// Zero until it has been saved.
    pub id: i64,
    pub name: String,
    pub steps: Vec<Step>,
    pub repeat: u32,
}

impl Routine {
    fn blank() -> Routine {
        Routine {
            id: 0,
            name: String::new(),
            steps: vec![Step { focus: true, minutes: 50 }, Step { focus: false, minutes: 10 }],
            repeat: 3,
        }
    }

    /// Every step in running order.
    pub fn expanded(&self) -> Vec<Step> {
        std::iter::repeat_n(&self.steps, self.repeat.max(1) as usize)
            .flatten()
            .copied()
            .take(MAX_STEPS)
            .collect()
    }

    pub fn total_secs(&self) -> i64 {
        self.expanded().iter().map(|s| s.minutes as i64 * 60).sum()
    }

    /// Steps as saved: `f50,b10` is 50 minutes of focus then a 10 minute break.
    pub fn encode_steps(steps: &[Step]) -> String {
        let parts: Vec<String> = steps
            .iter()
            .map(|s| format!("{}{}", if s.focus { 'f' } else { 'b' }, s.minutes))
            .collect();
        parts.join(",")
    }

    pub fn decode_steps(text: &str) -> Vec<Step> {
        text.split(',')
            .filter_map(|part| {
                let focus = match part.chars().next()? {
                    'f' => true,
                    'b' => false,
                    _ => return None,
                };
                let minutes = part.get(1..)?.parse().ok().filter(|m| (1..=600).contains(m))?;
                Some(Step { focus, minutes })
            })
            .collect()
    }

    /// Why it can't be saved yet, if it can't.
    pub fn problem(&self, others: &[Routine]) -> Option<&'static str> {
        let name = self.name.trim().to_lowercase();
        if name.is_empty() {
            Some("Give it a name.")
        } else if others.iter().any(|r| r.id != self.id && r.name.to_lowercase() == name) {
            Some("Another routine has that name.")
        } else if self.steps.is_empty() {
            Some("Add at least one step.")
        } else {
            None
        }
    }
}

/// What the Routines window asks its owner to do.
pub enum Action {
    Start(Routine),
    Save(Routine),
    Delete(i64),
    Close,
}

/// The Routines window: the saved list, or the editor for one of them.
#[derive(Default)]
pub struct Editor {
    draft: Option<Routine>,
    /// Routine waiting for a second click on Delete.
    deleting: Option<i64>,
}

impl Editor {
    pub fn show(&mut self, ctx: &egui::Context, saved: &[Routine], can_start: bool) -> Option<Action> {
        let mut action = None;
        let modal = egui::Modal::new(egui::Id::unique("routines")).show(ctx, |ui| {
            ui.set_width(400.0);
            match self.draft.take() {
                Some(mut draft) => {
                    let keep = edit(ui, &mut draft, saved, &mut action);
                    if keep {
                        self.draft = Some(draft);
                    }
                }
                None => self.list(ui, saved, can_start, &mut action),
            }
        });
        if modal.should_close() {
            if self.draft.take().is_none() {
                action = Some(Action::Close);
            }
        }
        action
    }

    fn list(&mut self, ui: &mut Ui, saved: &[Routine], can_start: bool, action: &mut Option<Action>) {
        ui.label(egui::RichText::new("Routines").size(18.0));
        if saved.is_empty() {
            ui::dim(ui, "No routines yet. Make one, for example 50 minutes of focus and a 10 minute break, three times.");
        }
        if !can_start {
            ui::dim(ui, "Finish or cancel the current session to start a routine.");
        }
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for r in saved {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(200.0);
                        ui.add(egui::Label::new(egui::RichText::new(&r.name).strong()).truncate());
                        ui::dim(ui, &format!("{} steps, {}", r.expanded().len(), fmt_total(r.total_secs())));
                    });
                    if ui.add_enabled(can_start, egui::Button::new("Start")).clicked() {
                        *action = Some(Action::Start(r.clone()));
                    }
                    if ui.button("Edit").clicked() {
                        self.draft = Some(r.clone());
                        self.deleting = None;
                    }
                    let sure = self.deleting == Some(r.id);
                    if ui.button(if sure { "Sure?" } else { "Delete" }).clicked() {
                        if sure {
                            *action = Some(Action::Delete(r.id));
                            self.deleting = None;
                        } else {
                            self.deleting = Some(r.id);
                        }
                    }
                });
            }
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui::primary_button(ui, true, "New routine", ui::ACCENT, egui::vec2(110.0, 30.0)).clicked() {
                self.draft = Some(Routine::blank());
            }
            if ui.button("Close").clicked() {
                *action = Some(Action::Close);
            }
        });
    }
}

/// The editor for one routine. Returns false when it should close.
fn edit(ui: &mut Ui, r: &mut Routine, saved: &[Routine], action: &mut Option<Action>) -> bool {
    let mut keep = true;
    ui.label(egui::RichText::new(if r.id == 0 { "New routine" } else { "Edit routine" }).size(18.0));
    ui.add(
        egui::TextEdit::singleline(&mut r.name)
            .hint_text("Name, e.g. Deep work")
            .char_limit(40)
            .desired_width(f32::INFINITY),
    );
    let mut remove = None;
    egui::ScrollArea::vertical().max_height(230.0).show(ui, |ui| {
        for (i, step) in r.steps.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("{}.", i + 1));
                ui.selectable_value(&mut step.focus, true, "Focus");
                ui.selectable_value(&mut step.focus, false, "Break");
                ui.add(egui::DragValue::new(&mut step.minutes).range(1..=600).suffix(" min"));
                if ui.button("Remove").clicked() {
                    remove = Some(i);
                }
            });
        }
    });
    if let Some(i) = remove {
        r.steps.remove(i);
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(r.steps.len() < 20, egui::Button::new("Add step")).clicked() {
            let focus = r.steps.last().is_none_or(|s| !s.focus);
            r.steps.push(Step { focus, minutes: if focus { 25 } else { 5 } });
        }
        ui.label("Repeat");
        ui.add(egui::DragValue::new(&mut r.repeat).range(1..=20).suffix(" times"));
    });
    ui::dim(ui, &format!("{} in total", fmt_total(r.total_secs())));
    let problem = r.problem(saved);
    if let Some(p) = problem {
        ui.label(egui::RichText::new(p).color(ui::WARNING));
    }
    ui.horizontal(|ui| {
        if ui::primary_button(ui, problem.is_none(), "Save", ui::ACCENT, egui::vec2(90.0, 30.0)).clicked() {
            *action = Some(Action::Save(r.clone()));
            keep = false;
        }
        if ui.button("Back").clicked() {
            keep = false;
        }
    });
    keep
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_survive_saving() {
        let steps = vec![Step { focus: true, minutes: 50 }, Step { focus: false, minutes: 10 }];
        assert_eq!(Routine::encode_steps(&steps), "f50,b10");
        assert_eq!(Routine::decode_steps("f50,b10"), steps);
        assert!(Routine::decode_steps("x5,f0,b,f99999").is_empty());
    }

    #[test]
    fn repeats_expand_in_order() {
        let r = Routine::blank();
        assert_eq!(r.expanded().len(), 6);
        assert_eq!(r.total_secs(), 3 * 3600);
        assert!(r.expanded()[2].focus);
    }

    #[test]
    fn names_must_be_present_and_unique() {
        let mut a = Routine::blank();
        assert!(a.problem(&[]).is_some());
        a.name = "Deep".into();
        assert!(a.problem(&[]).is_none());
        let other = Routine { id: 7, name: "deep".into(), ..Routine::blank() };
        assert!(a.problem(&[other]).is_some());
    }
}
