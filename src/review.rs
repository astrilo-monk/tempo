//! The daily focus target and the review of one day.
//!
//! Focus time means Pomodoro focus sessions, routines included. Timers and the
//! stopwatch are listed in the day but don't count towards the target.

use crate::db::Session;
use crate::session::Outcome;
use crate::settings::Settings;
use crate::stats::{LabelStat, by_label, day_of, session_row};
use crate::ui;
use crate::util::fmt_total;
use chrono::{Days, NaiveDate};
use eframe::egui::{self, Ui};

pub fn is_focus(s: &Session) -> bool {
    s.kind == "pomodoro"
}

pub struct Day {
    /// All focus time, however the session ended.
    pub focus_secs: i64,
    /// Number of focus sessions per outcome, in `Outcome::ALL` order.
    pub counts: [usize; 4],
    /// Focus time per task, biggest first.
    pub tasks: Vec<LabelStat>,
    /// Everything that day, earliest first.
    pub timeline: Vec<Session>,
}

pub fn summarize<'a>(sessions: impl IntoIterator<Item = &'a Session>, day: NaiveDate) -> Day {
    let mut timeline: Vec<Session> =
        sessions.into_iter().filter(|s| day_of(s.started_at) == day).cloned().collect();
    timeline.sort_by_key(|s| s.started_at);
    let focus = || timeline.iter().filter(|s| is_focus(s));
    let counts = Outcome::ALL.map(|o| focus().filter(|s| s.outcome == o).count());
    Day {
        focus_secs: focus().map(|s| s.duration_secs).sum(),
        counts,
        tasks: by_label(focus().rev()), // newest spelling wins
        timeline,
    }
}

/// "1h 20m of 3h 00m" with a bar. Nothing when no target is set.
pub fn target_line(done_secs: i64, target_min: u32) -> Option<(String, f32)> {
    if target_min == 0 {
        return None;
    }
    let target = target_min as i64 * 60;
    let text = if done_secs >= target {
        format!("{} focused, target of {} reached", fmt_total(done_secs), fmt_total(target))
    } else {
        format!("{} of {} focused", fmt_total(done_secs), fmt_total(target))
    };
    Some((text, (done_secs as f32 / target as f32).clamp(0.0, 1.0)))
}

/// The control that sets the target. Zero means no target.
pub fn target_setting(ui: &mut Ui, target_min: &mut u32) {
    ui.horizontal(|ui| {
        let mut wanted = *target_min > 0;
        if ui.checkbox(&mut wanted, "Daily focus target").changed() {
            // A starting point to adjust, only once you ask for a target.
            *target_min = if wanted { 120 } else { 0 };
        }
        if *target_min > 0 {
            ui.add(
                egui::DragValue::new(target_min)
                    .range(5..=960)
                    .speed(5.0)
                    .custom_formatter(|n, _| fmt_total(n as i64 * 60))
                    .custom_parser(|t| t.trim().parse::<f64>().ok()),
            )
            .on_hover_text("Drag, or click and type the minutes");
        }
    });
}

/// How many days back the review is looking (0 is today).
#[derive(Default)]
pub struct DayReview {
    back: u64,
}

impl DayReview {
    pub fn ui(
        &mut self,
        ui: &mut Ui,
        s: &mut Settings,
        sessions: &[Session],
        today: NaiveDate,
        edit: &mut Option<Session>,
        delete: &mut Option<i64>,
    ) {
        let day = today.checked_sub_days(Days::new(self.back)).unwrap_or(today);
        ui.horizontal(|ui| {
            if ui.button("<").on_hover_text("Day before").clicked() {
                self.back += 1;
            }
            if ui.add_enabled(self.back > 0, egui::Button::new(">")).on_hover_text("Day after").clicked() {
                self.back -= 1;
            }
            let name = match self.back {
                0 => "Today".to_string(),
                1 => "Yesterday".to_string(),
                _ => day.format("%A %-d %B %Y").to_string(),
            };
            ui.label(egui::RichText::new(name).size(18.0).strong());
        });

        let summary = summarize(sessions, day);
        ui::card(ui, "", |ui| {
            ui.label(egui::RichText::new(fmt_total(summary.focus_secs)).size(30.0).strong());
            ui::dim(ui, "total focus time");
            if let Some((text, part)) = target_line(summary.focus_secs, s.focus_target_min) {
                ui.add(egui::ProgressBar::new(part).desired_height(8.0).fill(ui::ACCENT));
                ui.label(text);
            }
            target_setting(ui, &mut s.focus_target_min);
            ui.horizontal(|ui| {
                for (outcome, n) in Outcome::ALL.iter().zip(summary.counts) {
                    ui.label(format!("{n} {}", outcome.name().to_lowercase()));
                    ui.add_space(10.0);
                }
            });
        });

        if !summary.tasks.is_empty() {
            ui::card(ui, "Time by task", |ui| {
                let total = summary.focus_secs.max(1) as f32;
                egui::Grid::new("day_tasks").num_columns(3).spacing([18.0, 6.0]).show(ui, |ui| {
                    for t in &summary.tasks {
                        ui.label(&t.name);
                        ui.label(egui::RichText::new(fmt_total(t.secs)).monospace());
                        ui::dim(ui, &format!("{:.0}%", t.secs as f32 / total * 100.0));
                        ui.end_row();
                    }
                });
            });
        }

        ui.label(egui::RichText::new("How the day went").size(15.0));
        if summary.timeline.is_empty() {
            ui::dim(ui, "No sessions on this day.");
        }
        for session in &summary.timeline {
            session_row(ui, session, false, edit, delete);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Local, TimeZone};

    fn at(day: NaiveDate, hour: u32, kind: &str, label: &str, secs: i64, outcome: Outcome) -> Session {
        let start = Local
            .from_local_datetime(&day.and_hms_opt(hour, 0, 0).unwrap())
            .single()
            .unwrap()
            .timestamp();
        Session {
            id: hour as i64,
            kind: kind.into(),
            label: label.into(),
            started_at: start,
            ended_at: start + secs,
            duration_secs: secs,
            outcome,
            reason: String::new(),
            note: String::new(),
        }
    }

    #[test]
    fn a_day_is_summed_up() {
        let day = NaiveDate::from_ymd_opt(2026, 6, 10).unwrap();
        let other = NaiveDate::from_ymd_opt(2026, 6, 9).unwrap();
        let sessions = [
            at(day, 14, "pomodoro", "Maths", 600, Outcome::Interrupted),
            at(day, 9, "pomodoro", "Compilers", 1500, Outcome::Completed),
            at(day, 11, "pomodoro", "Maths", 1500, Outcome::Completed),
            at(day, 12, "timer", "Tea", 300, Outcome::Completed),
            at(other, 9, "pomodoro", "Maths", 999, Outcome::Completed),
        ];
        let d = summarize(&sessions, day);
        assert_eq!(d.focus_secs, 3600);
        assert_eq!(d.counts, [2, 1, 0, 0]);
        assert_eq!((d.tasks[0].name.as_str(), d.tasks[0].secs), ("Maths", 2100));
        let hours: Vec<i64> = d.timeline.iter().map(|s| s.id).collect();
        assert_eq!(hours, vec![9, 11, 12, 14]);
    }

    #[test]
    fn target_is_optional() {
        assert!(target_line(100, 0).is_none());
        let (text, part) = target_line(5400, 180).unwrap();
        assert_eq!(text, "1h 30m of 3h 00m focused");
        assert!((part - 0.5).abs() < 1e-6);
        assert_eq!(target_line(99999, 60).unwrap().1, 1.0);
    }
}
