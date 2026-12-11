use crate::app::Env;
use crate::db::Session;
use crate::ui;
use crate::util::fmt_total;
use chrono::{Duration as CDuration, Local, NaiveDate, TimeZone};
use eframe::egui::{self, Align2, Color32, FontId, Sense, Ui, vec2};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Instant;

pub fn day_of(ts: i64) -> NaiveDate {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|d| d.date_naive())
        .unwrap_or_else(|| Local::now().date_naive())
}

/// Seconds per day for the `days` days ending at `today` (oldest first).
pub fn daily_totals(sessions: &[Session], today: NaiveDate, days: i64) -> Vec<(NaiveDate, i64)> {
    let mut map: BTreeMap<NaiveDate, i64> = BTreeMap::new();
    for s in sessions {
        *map.entry(day_of(s.started_at)).or_default() += s.duration_secs;
    }
    (0..days)
        .rev()
        .map(|i| {
            let d = today - CDuration::days(i);
            (d, map.get(&d).copied().unwrap_or(0))
        })
        .collect()
}

/// Consecutive active days ending today (or yesterday, if today is still empty).
pub fn streak(active: &BTreeSet<NaiveDate>, today: NaiveDate) -> u32 {
    let mut day = if active.contains(&today) { today } else { today - CDuration::days(1) };
    let mut n = 0;
    while active.contains(&day) {
        n += 1;
        day -= CDuration::days(1);
    }
    n
}

pub fn by_label(sessions: &[Session]) -> Vec<(String, i64)> {
    let mut map: BTreeMap<String, i64> = BTreeMap::new();
    for s in sessions {
        let key = if s.label.is_empty() { "No label".to_string() } else { s.label.clone() };
        *map.entry(key).or_default() += s.duration_secs;
    }
    let mut v: Vec<_> = map.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn to_csv(sessions: &[Session]) -> String {
    let mut out = String::from("started_at,type,label,duration_seconds,completed\n");
    for s in sessions {
        let when = Local
            .timestamp_opt(s.started_at, 0)
            .single()
            .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
            .unwrap_or_default();
        out.push_str(&format!(
            "{},{},{},{},{}\n",
            when,
            s.kind,
            csv_field(&s.label),
            s.duration_secs,
            s.completed
        ));
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Range {
    Week,
    Month,
    All,
}

pub struct StatsView {
    kind: &'static str,
    range: Range,
    cache: Vec<Session>,
    loaded: Option<Instant>,
    message: Option<String>,
}

impl Default for StatsView {
    fn default() -> Self {
        Self { kind: "all", range: Range::Week, cache: Vec::new(), loaded: None, message: None }
    }
}

impl StatsView {
    pub fn invalidate(&mut self) {
        self.loaded = None;
    }

    fn refresh(&mut self, env: &Env) {
        let stale = self.loaded.map(|t| t.elapsed().as_secs() >= 5).unwrap_or(true);
        if stale {
            self.cache = env.db.sessions_since(0);
            self.loaded = Some(Instant::now());
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, env: &mut Env) {
        self.refresh(env);
        let today = Local::now().date_naive();

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label("Show");
            for (key, name) in [("all", "All"), ("pomodoro", "Pomodoro"), ("timer", "Timer"), ("stopwatch", "Stopwatch")] {
                ui.selectable_value(&mut self.kind, key, name);
            }
            ui.add_space(20.0);
            ui.selectable_value(&mut self.range, Range::Week, "7 days");
            ui.selectable_value(&mut self.range, Range::Month, "30 days");
            ui.selectable_value(&mut self.range, Range::All, "All time");
        });
        ui.add_space(8.0);

        let by_kind: Vec<Session> = self
            .cache
            .iter()
            .filter(|s| self.kind == "all" || s.kind == self.kind)
            .cloned()
            .collect();
        let range_days = match self.range {
            Range::Week => Some(7),
            Range::Month => Some(30),
            Range::All => None,
        };
        let cutoff = range_days.map(|d| today - CDuration::days(d - 1));
        let in_range: Vec<Session> = by_kind
            .iter()
            .filter(|s| cutoff.map(|c| day_of(s.started_at) >= c).unwrap_or(true))
            .cloned()
            .collect();

        let active: BTreeSet<NaiveDate> = by_kind.iter().map(|s| day_of(s.started_at)).collect();
        let total: i64 = in_range.iter().map(|s| s.duration_secs).sum();
        let today_total: i64 = by_kind
            .iter()
            .filter(|s| day_of(s.started_at) == today)
            .map(|s| s.duration_secs)
            .sum();
        let active_in_range = in_range.iter().map(|s| day_of(s.started_at)).collect::<BTreeSet<_>>().len() as i64;
        let avg = if active_in_range > 0 { total / active_in_range } else { 0 };

        ui.horizontal(|ui| {
            let w = (ui.available_width() - 4.0 * 8.0) / 5.0;
            for (label, value) in [
                ("Today", fmt_total(today_total)),
                ("In range", fmt_total(total)),
                ("Sessions", in_range.len().to_string()),
                ("Daily average", fmt_total(avg)),
                ("Streak", format!("{} days", streak(&active, today))),
            ] {
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .corner_radius(8.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(w - 20.0);
                        ui::dim(ui, label);
                        ui.label(egui::RichText::new(value).size(20.0));
                    });
            }
        });

        ui.add_space(12.0);
        let chart_days = match self.range {
            Range::Week => 7,
            _ => 30,
        };
        let totals = daily_totals(&by_kind, today, chart_days);
        draw_bars(ui, &totals);

        ui.add_space(12.0);
        let labels = by_label(&in_range);
        if !labels.is_empty() {
            ui.label(egui::RichText::new("Time by label").size(15.0));
            let max = labels.first().map(|l| l.1).unwrap_or(1).max(1) as f32;
            egui::Grid::new("labels").num_columns(3).spacing([14.0, 5.0]).show(ui, |ui| {
                for (name, secs) in labels.iter().take(8) {
                    ui.label(name);
                    ui.label(fmt_total(*secs));
                    let (rect, _) = ui.allocate_exact_size(vec2(260.0, 10.0), Sense::hover());
                    ui.painter().rect_filled(rect, 3.0, ui.visuals().widgets.inactive.bg_fill);
                    let mut fill = rect;
                    fill.set_width(rect.width() * (*secs as f32 / max));
                    ui.painter().rect_filled(fill, 3.0, ui::ACCENT);
                    ui.end_row();
                }
            });
            ui.add_space(12.0);
        }

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("History").size(15.0));
            if ui.button("Export CSV").clicked() {
                self.message = Some(export(&by_kind));
            }
            if let Some(m) = &self.message {
                ui::dim(ui, m);
            }
        });
        ui.add_space(4.0);
        if in_range.is_empty() {
            ui::dim(ui, "Nothing logged yet. Finish a Pomodoro, timer, or saved stopwatch run and it shows up here.");
        }
        let mut delete: Option<i64> = None;
        egui::Grid::new("history").num_columns(6).spacing([18.0, 6.0]).striped(true).show(ui, |ui| {
            for s in in_range.iter().take(60) {
                let when = Local
                    .timestamp_opt(s.started_at, 0)
                    .single()
                    .map(|d| d.format("%a %-d %b, %H:%M").to_string())
                    .unwrap_or_default();
                ui.label(when);
                ui.label(&s.kind);
                ui.label(if s.label.is_empty() { "-" } else { &s.label });
                ui.label(egui::RichText::new(fmt_total(s.duration_secs)).monospace());
                if s.completed {
                    ui.label("Completed");
                } else {
                    ui.label(egui::RichText::new("Stopped early").weak());
                }
                if ui.small_button("Delete").clicked() {
                    delete = Some(s.id);
                }
                ui.end_row();
            }
        });
        if let Some(id) = delete {
            env.db.delete_session(id);
            self.invalidate();
        }
    }
}

fn export(sessions: &[Session]) -> String {
    let dir = dirs::document_dir().unwrap_or_else(crate::db::data_dir);
    let name = format!("tempo-export-{}.csv", Local::now().format("%Y%m%d-%H%M%S"));
    let path = dir.join(name);
    match std::fs::write(&path, to_csv(sessions)) {
        Ok(_) => format!("Saved to {}", path.display()),
        Err(e) => format!("Couldn't save the file: {e}"),
    }
}

fn draw_bars(ui: &mut Ui, totals: &[(NaiveDate, i64)]) {
    let width = ui.available_width();
    let (resp, painter) = ui.allocate_painter(vec2(width, 150.0), Sense::hover());
    let rect = resp.rect;
    let plot = egui::Rect::from_min_max(rect.min + vec2(0.0, 6.0), rect.max - vec2(0.0, 20.0));
    let max = totals.iter().map(|t| t.1).max().unwrap_or(0).max(60) as f32;
    let n = totals.len().max(1) as f32;
    let slot = plot.width() / n;
    let bar_w = (slot * 0.6).min(48.0);
    painter.line_segment(
        [plot.left_bottom(), plot.right_bottom()],
        egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
    );
    let hover = resp.hover_pos();
    let mut tip: Option<String> = None;
    for (i, (day, secs)) in totals.iter().enumerate() {
        let cx = plot.left() + slot * (i as f32 + 0.5);
        let h = plot.height() * (*secs as f32 / max);
        let bar = egui::Rect::from_min_max(
            egui::pos2(cx - bar_w / 2.0, plot.bottom() - h),
            egui::pos2(cx + bar_w / 2.0, plot.bottom()),
        );
        let slot_rect = egui::Rect::from_min_max(
            egui::pos2(cx - slot / 2.0, plot.top()),
            egui::pos2(cx + slot / 2.0, rect.bottom()),
        );
        let hot = hover.map(|p| slot_rect.contains(p)).unwrap_or(false);
        if *secs > 0 {
            let color = if hot { Color32::from_rgb(85, 160, 235) } else { ui::ACCENT };
            painter.rect_filled(bar, 3.0, color);
        }
        if hot {
            tip = Some(format!("{}: {}", day.format("%a %-d %b"), fmt_total(*secs)));
        }
        let show_label = totals.len() <= 7 || i % 5 == 0 || i == totals.len() - 1;
        if show_label {
            let text = if totals.len() <= 7 { day.format("%a").to_string() } else { day.format("%-d %b").to_string() };
            painter.text(
                egui::pos2(cx, rect.bottom() - 8.0),
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(11.0),
                ui.visuals().weak_text_color(),
            );
        }
    }
    if let Some(t) = tip {
        resp.on_hover_text(t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn streak_counts_back_from_today() {
        let today = d(2026, 12, 11);
        let mut a = BTreeSet::new();
        a.insert(d(2026, 12, 11));
        a.insert(d(2026, 12, 10));
        a.insert(d(2026, 12, 9));
        a.insert(d(2026, 12, 7));
        assert_eq!(streak(&a, today), 3);
    }

    #[test]
    fn streak_survives_an_empty_today() {
        let today = d(2026, 12, 11);
        let mut a = BTreeSet::new();
        a.insert(d(2026, 12, 10));
        a.insert(d(2026, 12, 9));
        assert_eq!(streak(&a, today), 2);
        assert_eq!(streak(&BTreeSet::new(), today), 0);
    }

    #[test]
    fn labels_sorted_by_time() {
        let mk = |label: &str, secs| Session {
            id: 0,
            kind: "pomodoro".into(),
            label: label.into(),
            started_at: 0,
            duration_secs: secs,
            completed: true,
        };
        let v = by_label(&[mk("a", 60), mk("b", 300), mk("a", 120), mk("", 10)]);
        assert_eq!(v[0], ("b".to_string(), 300));
        assert_eq!(v[1], ("a".to_string(), 180));
        assert_eq!(v[2].0, "No label");
    }

    #[test]
    fn csv_escapes_fields() {
        let s = Session {
            id: 1,
            kind: "timer".into(),
            label: "say \"hi\", ok".into(),
            started_at: 0,
            duration_secs: 5,
            completed: true,
        };
        let csv = to_csv(&[s]);
        assert!(csv.contains("\"say \"\"hi\"\", ok\""));
    }

    #[test]
    fn daily_totals_fill_gaps() {
        let today = Local::now().date_naive();
        let ts = Local
            .from_local_datetime(&today.and_hms_opt(12, 0, 0).unwrap())
            .single()
            .unwrap()
            .timestamp();
        let s = Session { id: 1, kind: "timer".into(), label: String::new(), started_at: ts, duration_secs: 90, completed: true };
        let t = daily_totals(&[s], today, 3);
        assert_eq!(t.len(), 3);
        assert_eq!(t[2], (today, 90));
        assert_eq!(t[0].1, 0);
    }
}
