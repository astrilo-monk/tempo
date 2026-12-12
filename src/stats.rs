use crate::app::Env;
use crate::db::Session;
use crate::ui;
use crate::util::fmt_total;
use chrono::{Duration as CDuration, Local, NaiveDate, TimeZone};
use eframe::egui::{self, Align2, Color32, FontId, Sense, Ui, vec2};
use std::collections::{BTreeMap, BTreeSet};

pub fn day_of(ts: i64) -> NaiveDate {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|d| d.date_naive())
        .unwrap_or_else(|| Local::now().date_naive())
}

/// Seconds per day for the `days` days ending at `today` (oldest first).
pub fn daily_totals<'a>(
    sessions: impl IntoIterator<Item = &'a Session>,
    today: NaiveDate,
    days: i64,
) -> Vec<(NaiveDate, i64)> {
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

pub struct LabelStat {
    pub name: String,
    pub secs: i64,
    pub sessions: usize,
}

/// Time per label, biggest first. Labels that differ only in capitalisation or
/// surrounding spaces are one task; the spelling shown is the first one seen, so
/// pass sessions newest first to get the latest spelling.
pub fn by_label<'a>(sessions: impl IntoIterator<Item = &'a Session>) -> Vec<LabelStat> {
    let mut order: Vec<String> = Vec::new();
    let mut map: BTreeMap<String, LabelStat> = BTreeMap::new();
    for s in sessions {
        let shown = s.label.trim();
        let (key, shown) = if shown.is_empty() {
            (String::new(), "No label".to_string())
        } else {
            (shown.to_lowercase(), shown.to_string())
        };
        let entry = map.entry(key.clone()).or_insert_with(|| {
            order.push(key.clone());
            LabelStat { name: shown, secs: 0, sessions: 0 }
        });
        entry.secs += s.duration_secs;
        entry.sessions += 1;
    }
    let mut v: Vec<LabelStat> = map.into_values().collect();
    v.sort_by(|a, b| b.secs.cmp(&a.secs).then(a.name.cmp(&b.name)));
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

/// Everything the screen shows, worked out once and reused every frame until
/// the filter, the data or the date changes.
struct View {
    key: (&'static str, Range, NaiveDate),
    today_total: i64,
    total: i64,
    sessions: usize,
    average: i64,
    streak: u32,
    chart: Vec<(NaiveDate, i64)>,
    labels: Vec<LabelStat>,
    history: Vec<Session>,
}

fn compute(cache: &[Session], kind: &'static str, range: Range, today: NaiveDate) -> View {
    let of_kind = || cache.iter().filter(|s| kind == "all" || s.kind == kind);
    let (days, chart_days) = match range {
        Range::Week => (Some(7), 7),
        Range::Month => (Some(30), 30),
        Range::All => (None, 30),
    };
    let cutoff = days.map(|d| today - CDuration::days(d - 1));
    let in_range = || of_kind().filter(|s| cutoff.map(|c| day_of(s.started_at) >= c).unwrap_or(true));

    let active: BTreeSet<NaiveDate> = of_kind().map(|s| day_of(s.started_at)).collect();
    let total: i64 = in_range().map(|s| s.duration_secs).sum();
    let today_total: i64 = of_kind()
        .filter(|s| day_of(s.started_at) == today)
        .map(|s| s.duration_secs)
        .sum();
    let active_in_range = in_range().map(|s| day_of(s.started_at)).collect::<BTreeSet<_>>().len() as i64;

    View {
        key: (kind, range, today),
        today_total,
        total,
        sessions: in_range().count(),
        average: if active_in_range > 0 { total / active_in_range } else { 0 },
        streak: streak(&active, today),
        chart: daily_totals(of_kind(), today, chart_days),
        labels: by_label(in_range()),
        history: in_range().take(60).cloned().collect(),
    }
}

pub struct StatsView {
    kind: &'static str,
    range: Range,
    /// All sessions, newest first. Only held while the Stats tab is open.
    cache: Option<Vec<Session>>,
    view: Option<View>,
    message: Option<String>,
}

impl Default for StatsView {
    fn default() -> Self {
        Self { kind: "all", range: Range::Week, cache: None, view: None, message: None }
    }
}

impl StatsView {
    /// The data changed: reload from the database next time the screen is drawn.
    pub fn invalidate(&mut self) {
        self.cache = None;
        self.view = None;
    }

    /// Frees the history from memory when you leave the Stats tab.
    pub fn release(&mut self) {
        self.invalidate();
    }

    pub fn ui(&mut self, ui: &mut Ui, env: &mut Env) {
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

        if self.cache.is_none() {
            self.cache = Some(env.db.sessions_since(0));
            self.view = None;
        }
        let key = (self.kind, self.range, today);
        if self.view.as_ref().map(|v| v.key != key).unwrap_or(true) {
            let cache = self.cache.as_deref().unwrap_or(&[]);
            self.view = Some(compute(cache, self.kind, self.range, today));
        }
        let Some(view) = self.view.as_ref() else { return };

        ui.horizontal(|ui| {
            let w = (ui.available_width() - 4.0 * 8.0) / 5.0;
            for (label, value) in [
                ("Today", fmt_total(view.today_total)),
                ("In range", fmt_total(view.total)),
                ("Sessions", view.sessions.to_string()),
                ("Daily average", fmt_total(view.average)),
                ("Streak", format!("{} days", view.streak)),
            ] {
                egui::Frame::new()
                    .fill(ui.visuals().faint_bg_color)
                    .corner_radius(8.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.set_width(w - 20.0);
                        ui.vertical(|ui| {
                            ui::dim(ui, label);
                            ui.label(egui::RichText::new(value).size(20.0).strong());
                        });
                    });
            }
        });

        ui.add_space(12.0);
        draw_bars(ui, &view.chart);

        ui.add_space(12.0);
        if !view.labels.is_empty() {
            ui.label(egui::RichText::new("Time by task").size(15.0));
            let max = view.labels.first().map(|l| l.secs).unwrap_or(1).max(1) as f32;
            egui::Grid::new("labels").num_columns(4).spacing([16.0, 6.0]).show(ui, |ui| {
                for l in view.labels.iter().take(10) {
                    ui.label(&l.name);
                    ui.label(egui::RichText::new(fmt_total(l.secs)).monospace());
                    ui::dim(ui, &format!("{} session{}", l.sessions, if l.sessions == 1 { "" } else { "s" }));
                    let (rect, _) = ui.allocate_exact_size(vec2(240.0, 10.0), Sense::hover());
                    ui.painter().rect_filled(rect, 3.0, ui.visuals().widgets.inactive.bg_fill);
                    let mut fill = rect;
                    fill.set_width(rect.width() * (l.secs as f32 / max));
                    ui.painter().rect_filled(fill, 3.0, ui::ACCENT);
                    ui.end_row();
                }
            });
            ui.add_space(12.0);
        }

        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("History").size(15.0));
            if ui.button("Export CSV").clicked() {
                let kind = self.kind;
                let all: Vec<Session> = self
                    .cache
                    .iter()
                    .flatten()
                    .filter(|s| kind == "all" || s.kind == kind)
                    .cloned()
                    .collect();
                self.message = Some(export(&all));
            }
            if let Some(m) = &self.message {
                ui::dim(ui, m);
            }
        });
        ui.add_space(4.0);
        if view.history.is_empty() {
            ui::dim(ui, "Nothing logged yet. Finish a Pomodoro, timer, or saved stopwatch run and it shows up here.");
        }
        let mut delete: Option<i64> = None;
        egui::Grid::new("history").num_columns(6).spacing([18.0, 6.0]).striped(true).show(ui, |ui| {
            for s in &view.history {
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
    fn labels_group_ignoring_case_and_sort_by_time() {
        let mk = |label: &str, secs| Session {
            id: 0,
            kind: "pomodoro".into(),
            label: label.into(),
            started_at: 0,
            duration_secs: secs,
            completed: true,
        };
        // newest first, as the database returns them
        let v = by_label(&[
            mk("compiler design", 1500),
            mk("Maths", 300),
            mk("Compiler Design", 1500),
            mk(" ", 10),
        ]);
        assert_eq!(v.len(), 3);
        assert_eq!(v[0].name, "compiler design");
        assert_eq!((v[0].secs, v[0].sessions), (3000, 2));
        assert_eq!(v[1].name, "Maths");
        assert_eq!(v[2].name, "No label");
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
