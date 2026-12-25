//! PathwaySketch as a desktop application: the script on the left, the live
//! figure on the right, in a native window (egui). The figure is drawn straight
//! from the layout's shapes, so no browser or SVG renderer is involved.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use egui::{Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use pathwaysketch::geom::{Cubic, P};
use pathwaysketch::scene::{Scene, Shape};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const MANUAL_URL: &str = "https://hsauro.github.io/pathwaysketch/manual.html";
const PDF_MANUAL_URL: &str = "https://hsauro.github.io/pathwaysketch/manual.pdf";
const REDRAW_AFTER: Duration = Duration::from_millis(250);

fn main() -> eframe::Result {
    let file = std::env::args_os().nth(1).map(PathBuf::from);
    // The window's position and size are remembered between runs (eframe saves
    // them in the user's settings folder under "PathwaySketch"); the size below is
    // only for the first run.
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]).with_title("PathwaySketch"),
        persist_window: true,
        ..Default::default()
    };
    eframe::run_native("PathwaySketch", options, Box::new(move |cc| Ok(Box::new(App::new(cc, file)))))
}

#[derive(Clone)]
enum Note {
    Error { line: usize, col: usize, text: String },
    Warning(String),
    Info(String),
}

struct App {
    text: String,
    /// The text as last loaded or saved; anything else is an unsaved edit.
    baseline: String,
    file: Option<PathBuf>,
    scene: Option<Scene>,
    stale: bool,
    drawn_text: String,
    last_edit: Instant,
    notes: Vec<Note>,
    error_lines: Vec<usize>,
    zoom: Option<f32>,
    pan: Vec2,
    show_help: bool,
    jump_to: Option<(usize, usize)>,
    close_confirmed: bool,
    editor_id: egui::Id,
}

/// Use Arial (or a close match) when the system has it: the layout sizes its
/// boxes for Helvetica/Arial text.
fn install_fonts(ctx: &egui::Context) {
    let candidates = [
        "C:\\Windows\\Fonts\\arial.ttf",
        "/Library/Fonts/Arial.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
    ];
    let Some(bytes) = candidates.iter().find_map(|p| std::fs::read(p).ok()) else { return };
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("figure".to_owned(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
    fonts.families.insert(egui::FontFamily::Name("figure".into()), vec!["figure".to_owned()]);
    ctx.set_fonts(fonts);
}

fn figure_family(ctx: &egui::Context) -> egui::FontFamily {
    let named = egui::FontFamily::Name("figure".into());
    if ctx.fonts(|f| f.families().contains(&named)) { named } else { egui::FontFamily::Proportional }
}

fn color(name: &str) -> Option<Color32> {
    pathwaysketch::tikz::rgb(name).map(|[r, g, b]| Color32::from_rgb(r, g, b))
}

impl App {
    fn new(cc: &eframe::CreationContext, file: Option<PathBuf>) -> App {
        install_fonts(&cc.egui_ctx);
        let mut app = App {
            text: String::new(),
            baseline: String::new(),
            file: None,
            scene: None,
            stale: false,
            drawn_text: String::from("\u{0}"),
            last_edit: Instant::now() - REDRAW_AFTER,
            notes: Vec::new(),
            error_lines: Vec::new(),
            zoom: None,
            pan: Vec2::ZERO,
            show_help: false,
            jump_to: None,
            close_confirmed: false,
            editor_id: egui::Id::unique("script"),
        };
        match file {
            Some(path) => app.open_path(path),
            None => {
                app.text = pathwaysketch::api::EXAMPLES[0].1.to_string();
                app.baseline = app.text.clone();
                app.notes = vec![Note::Info("Showing an example. Open Sketch loads your own script.".into())];
            }
        }
        app
    }

    fn dirty(&self) -> bool {
        self.text != self.baseline
    }

    fn file_name(&self) -> String {
        self.file
            .as_ref()
            .and_then(|f| f.file_name())
            .map_or("untitled.pds".into(), |n| n.to_string_lossy().into_owned())
    }

    /// Ask before throwing away edits. True to go ahead.
    fn may_discard(&self) -> bool {
        !self.dirty()
            || rfd::MessageDialog::new()
                .set_title("PathwaySketch")
                .set_description("The script has unsaved changes. Discard them?")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
    }

    fn replace_text(&mut self, text: String, file: Option<PathBuf>, note: String) {
        self.text = text;
        self.baseline = self.text.clone();
        self.file = file;
        self.zoom = None;
        self.pan = Vec2::ZERO;
        self.last_edit = Instant::now() - REDRAW_AFTER;
        self.notes = vec![Note::Info(note)];
    }

    fn open_path(&mut self, path: PathBuf) {
        match std::fs::read(&path) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes).into_owned();
                let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                let note = format!("Opened {name}");
                self.replace_text(text, Some(path), note);
            }
            Err(e) => self.notes = vec![Note::Error { line: 0, col: 0, text: format!("{}: {e}", path.display()) }],
        }
    }

    fn save(&mut self, choose: bool) {
        let path = match (&self.file, choose) {
            (Some(p), false) => p.clone(),
            _ => match rfd::FileDialog::new()
                .add_filter("PathwaySketch script", &["pds"])
                .set_file_name(self.file_name())
                .save_file()
            {
                Some(p) => p,
                None => return,
            },
        };
        match std::fs::write(&path, &self.text) {
            Ok(()) => {
                self.baseline = self.text.clone();
                self.notes.retain(|n| !matches!(n, Note::Info(_)));
                let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
                self.notes.push(Note::Info(format!("Saved {name}")));
                self.file = Some(path);
            }
            Err(e) => self.notes.push(Note::Error { line: 0, col: 0, text: format!("Not saved: {e}") }),
        }
    }

    fn export(&mut self, fmt: &str) {
        let (label, ext) = match fmt {
            "svg" => ("SVG figure", "svg"),
            "pdf" => ("PDF", "pdf"),
            "tikz" => ("TikZ picture", "tikz"),
            "tex" => ("LaTeX document", "tex"),
            _ => ("Antimony model", "ant"),
        };
        let stem = self.file_name().trim_end_matches(".pds").to_string();
        let Some(path) =
            rfd::FileDialog::new().add_filter(label, &[ext]).set_file_name(format!("{stem}.{ext}")).save_file()
        else {
            return;
        };
        let result = pathwaysketch::api::export(&self.text, fmt)
            .and_then(|(bytes, _)| std::fs::write(&path, bytes).map_err(|e| e.to_string()));
        self.notes.retain(|n| !matches!(n, Note::Info(_)));
        match result {
            Ok(()) => self.notes.push(Note::Info(format!("Exported {}", path.display()))),
            Err(e) => self.notes.push(Note::Error { line: 0, col: 0, text: e }),
        }
    }

    fn import_antimony(&mut self) {
        let Some(path) = rfd::FileDialog::new().add_filter("Antimony model", &["ant", "antimony", "txt"]).pick_file()
        else {
            return;
        };
        if !self.may_discard() {
            return;
        }
        let name = path.file_name().map_or("model.ant".into(), |n| n.to_string_lossy().into_owned());
        let src = std::fs::read(&path).map(|b| String::from_utf8_lossy(&b).into_owned());
        match src.map_err(|e| e.to_string()).and_then(|s| pathwaysketch::api::import(&s, &name)) {
            Ok(script) => {
                let note = format!("Imported {name}. Save chooses where to keep the script.");
                self.replace_text(script, None, note);
                self.baseline.clear();
            }
            Err(e) => self.notes = vec![Note::Error { line: 0, col: 0, text: format!("Import failed: {e}") }],
        }
    }

    /// Lay out the script again once typing has paused.
    fn redraw_if_needed(&mut self, ctx: &egui::Context) {
        if self.text == self.drawn_text {
            return;
        }
        let waited = self.last_edit.elapsed();
        if waited < REDRAW_AFTER {
            ctx.request_repaint_after(REDRAW_AFTER - waited);
            return;
        }
        self.drawn_text = self.text.clone();
        let keep: Vec<Note> = self.notes.iter().filter(|n| matches!(n, Note::Info(_))).cloned().collect();
        match pathwaysketch::draw(&self.text) {
            Ok(out) => {
                if self.scene.is_none() {
                    self.zoom = None;
                }
                self.scene = Some(out.scene);
                self.stale = false;
                self.error_lines.clear();
                self.notes = keep;
                self.notes.extend(out.warnings.into_iter().map(Note::Warning));
            }
            Err(errs) => {
                self.stale = true;
                self.error_lines = errs.iter().map(|e| e.line).collect();
                self.notes = keep;
                self.notes.extend(errs.into_iter().map(|e| Note::Error { line: e.line, col: e.col, text: e.msg }));
            }
        }
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.horizontal_wrapped(|ui| {
            ui.strong("PathwaySketch");
            let name = format!("{}{}", self.file_name(), if self.dirty() { "  \u{25cf}" } else { "" });
            ui.label(name).on_hover_text(self.file.as_ref().map_or("not saved yet".into(), |f| f.display().to_string()));
            ui.separator();
            if ui.button("New").clicked() && self.may_discard() {
                self.replace_text(pathwaysketch::api::STARTER.to_string(), None, "New script.".into());
                self.baseline.clear();
            }
            if ui.button("Open Sketch").on_hover_text("Open a PathwaySketch script (.pds)").clicked() && self.may_discard() {
                if let Some(path) = rfd::FileDialog::new().add_filter("PathwaySketch script", &["pds", "txt"]).pick_file() {
                    self.open_path(path);
                }
            }
            if ui.button("Save").on_hover_text("Ctrl+S").clicked() {
                self.save(false);
            }
            if ui.button("Save As").clicked() {
                self.save(true);
            }
            ui.separator();
            ui.menu_button("Export", |ui| {
                for (fmt, label) in [
                    ("svg", "SVG figure"),
                    ("pdf", "PDF (needs LaTeX)"),
                    ("tikz", "TikZ picture"),
                    ("tex", "TikZ document"),
                    ("ant", "Save Antimony"),
                ] {
                    if ui.button(label).clicked() {
                        ui.close();
                        self.export(fmt);
                    }
                }
            });
            if ui.button("Copy TikZ").on_hover_text("Copy the TikZ picture, to paste into a LaTeX document").clicked() {
                match pathwaysketch::to_tikz(&self.text, false) {
                    Ok((tikz, _)) => {
                        ctx.copy_text(tikz);
                        self.notes.push(Note::Info("Copied the TikZ picture.".into()));
                    }
                    Err(_) => self.notes.push(Note::Info("Fix the errors first.".into())),
                }
            }
            if ui.button("Import Antimony").clicked() {
                self.import_antimony();
            }
            ui.menu_button("Examples", |ui| {
                for (name, text) in pathwaysketch::api::EXAMPLES {
                    if ui.button(*name).clicked() {
                        ui.close();
                        if self.may_discard() {
                            self.replace_text(text.to_string(), None, format!("Loaded the example {name}."));
                        }
                    }
                }
            });
            ui.separator();
            if ui.selectable_label(self.show_help, "Help").clicked() {
                self.show_help = !self.show_help;
            }
            ui.menu_button("Manual", |ui| {
                if ui.button("Web page").clicked() {
                    ui.close();
                    ctx.open_url(egui::OpenUrl::new_tab(MANUAL_URL));
                }
                if ui.button("PDF").clicked() {
                    ui.close();
                    ctx.open_url(egui::OpenUrl::new_tab(PDF_MANUAL_URL));
                }
            });
        });
    }

    fn editor(&mut self, ui: &mut egui::Ui) {
        let font = FontId::monospace(13.0);
        let lines = self.text.split('\n').count().max(1);
        // Room for the messages under the script; long ones wrap, so allow two lines each.
        let notes_height = if self.notes.is_empty() { 0.0 } else { (self.notes.len() as f32 * 36.0 + 16.0).min(200.0) };
        let editor_height = (ui.available_height() - notes_height).max(100.0);
        // Lines are not wrapped, so that the line numbers stay beside their lines.
        egui::ScrollArea::both().id_salt("script_scroll").max_height(editor_height).auto_shrink(false).show(ui, |ui| {
            ui.horizontal_top(|ui| {
                // Line numbers, with lines that have errors marked.
                let mut job = egui::text::LayoutJob::default();
                for n in 1..=lines {
                    let bad = self.error_lines.contains(&n);
                    let format = egui::TextFormat {
                        font_id: font.clone(),
                        color: if bad { Color32::WHITE } else { Color32::from_gray(150) },
                        background: if bad { Color32::from_rgb(192, 57, 43) } else { Color32::TRANSPARENT },
                        ..Default::default()
                    };
                    job.append(&format!("{n:>4}\n"), 0.0, format);
                }
                ui.label(job);
                let layout_font = font.clone();
                let mut no_wrap = move |ui: &egui::Ui, text: &dyn egui::TextBuffer, _wrap: f32| {
                    let color = ui.visuals().text_color();
                    let job = egui::text::LayoutJob::simple(text.as_str().to_owned(), layout_font.clone(), color, f32::INFINITY);
                    ui.fonts_mut(|f| f.layout_job(job))
                };
                let edit = egui::TextEdit::multiline(&mut self.text)
                    .id(self.editor_id)
                    .font(font.clone())
                    .code_editor()
                    .layouter(&mut no_wrap)
                    .desired_width(f32::INFINITY)
                    .desired_rows(lines.max(30))
                    .lock_focus(true);
                let out = edit.show(ui);
                if out.response.changed() {
                    self.last_edit = Instant::now();
                }
                if let Some((line, col)) = self.jump_to.take() {
                    let index: usize = self.text.split('\n').take(line.saturating_sub(1)).map(|l| l.chars().count() + 1).sum::<usize>()
                        + col.saturating_sub(1);
                    let mut state = out.state;
                    let cursor = egui::text::CCursor::new(index);
                    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(cursor)));
                    state.store(ui.ctx(), self.editor_id);
                    ui.memory_mut(|m| m.request_focus(self.editor_id));
                }
            });
        });
        if !self.notes.is_empty() {
            ui.separator();
            egui::ScrollArea::vertical().id_salt("notes").max_height(notes_height).show(ui, |ui| {
                for note in self.notes.clone() {
                    match note {
                        Note::Error { line, col, text } if line > 0 => {
                            let label = egui::RichText::new(format!("line {line}: {text}")).color(Color32::from_rgb(192, 57, 43));
                            if ui.add(egui::Label::new(label).sense(Sense::click())).on_hover_text("Go to this line").clicked() {
                                self.jump_to = Some((line, col));
                            }
                        }
                        Note::Error { text, .. } => {
                            ui.colored_label(Color32::from_rgb(192, 57, 43), text);
                        }
                        Note::Warning(text) => {
                            ui.colored_label(Color32::from_rgb(183, 121, 31), text);
                        }
                        Note::Info(text) => {
                            ui.weak(text);
                        }
                    }
                }
            });
        }
    }

    fn figure(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("\u{2212}").on_hover_text("Zoom out").clicked() {
                self.zoom = Some(self.zoom.unwrap_or(1.0) / 1.25);
            }
            if ui.button("Fit").clicked() {
                self.zoom = None;
                self.pan = Vec2::ZERO;
            }
            if ui.button("+").on_hover_text("Zoom in").clicked() {
                self.zoom = Some(self.zoom.unwrap_or(1.0) * 1.25);
            }
            if ui.button("100%").clicked() {
                self.zoom = Some(1.0);
            }
            if let Some(z) = self.zoom {
                ui.weak(format!("{:.0}%", z * 100.0));
            }
            ui.weak("  drag to move, Ctrl+wheel to zoom");
        });
        let size = ui.available_size();
        let (response, painter) = ui.allocate_painter(size, Sense::click_and_drag());
        let area = response.rect;
        painter.rect_filled(area, 0.0, Color32::from_gray(246));
        let Some(scene) = &self.scene else {
            painter.text(area.center(), egui::Align2::CENTER_CENTER, "The figure appears when the errors are fixed.", FontId::proportional(14.0), Color32::GRAY);
            return;
        };
        let (lo, hi) = scene.bounds();
        let margin = 20.0;
        let (w, h) = ((hi.x - lo.x) as f32 + 2.0 * margin, (hi.y - lo.y) as f32 + 2.0 * margin);
        let zoom = *self.zoom.get_or_insert_with(|| (area.width() / w).min(area.height() / h).min(1.5));
        if response.dragged() {
            self.pan += response.drag_delta();
        }
        if response.hovered() {
            let (scroll, ctrl) = ui.input(|i| (i.smooth_scroll_delta.y, i.modifiers.command));
            if ctrl && scroll != 0.0 {
                self.zoom = Some(zoom * (1.0 + scroll * 0.002).clamp(0.5, 2.0));
            } else if scroll != 0.0 {
                self.pan.y += scroll;
            }
        }
        let zoom = self.zoom.unwrap_or(zoom);
        let page = Rect::from_min_size(area.min + Vec2::new(12.0, 12.0) + self.pan, Vec2::new(w * zoom, h * zoom));
        let painter = painter.with_clip_rect(area);
        painter.rect_filled(page, 0.0, Color32::WHITE);
        let to_screen = |q: P| Pos2::new(page.min.x + ((q.x - lo.x) as f32 + margin) * zoom, page.min.y + ((q.y - lo.y) as f32 + margin) * zoom);
        let alpha = if self.stale { 90 } else { 255 };
        let tint = |c: Color32| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha);
        draw_scene(&painter, scene, &to_screen, zoom, &tint, figure_family(ui.ctx()));
    }
}

/// Paints the layout's shapes.
fn draw_scene(
    painter: &egui::Painter,
    scene: &Scene,
    to_screen: &dyn Fn(P) -> Pos2,
    zoom: f32,
    tint: &dyn Fn(Color32) -> Color32,
    family: egui::FontFamily,
) {
    let paint = |name: &str| color(name).map(tint);
    let bezier = |c: &Cubic| [to_screen(c.0), to_screen(c.1), to_screen(c.2), to_screen(c.3)];
    for s in &scene.shapes {
        match s {
            Shape::Curve { curve, stroke, width } => {
                let Some(col) = paint(stroke) else { continue };
                let stroke = Stroke::new(*width as f32 * zoom, col);
                for c in curve {
                    let shape = egui::epaint::CubicBezierShape::from_points_stroke(bezier(c), false, Color32::TRANSPARENT, stroke);
                    painter.add(shape);
                }
            }
            Shape::Polygon { points, fill } => {
                if let Some(col) = paint(fill) {
                    let pts: Vec<Pos2> = points.iter().map(|q| to_screen(*q)).collect();
                    painter.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
                }
            }
            Shape::Circle { c, r, fill, stroke, width } => {
                let fill = paint(fill).unwrap_or(Color32::TRANSPARENT);
                let line = paint(stroke).map_or(Stroke::NONE, |col| Stroke::new(*width as f32 * zoom, col));
                painter.circle(to_screen(*c), *r as f32 * zoom, fill, line);
            }
            Shape::Box { rect, radius, fill, stroke, width, dashed } => {
                let r = Rect::from_min_max(
                    to_screen(P { x: rect.c.x - rect.hw, y: rect.c.y - rect.hh }),
                    to_screen(P { x: rect.c.x + rect.hw, y: rect.c.y + rect.hh }),
                );
                let rounding = *radius as f32 * zoom;
                if let Some(col) = paint(fill) {
                    painter.rect_filled(r, rounding, col);
                }
                if let Some(col) = paint(stroke) {
                    let line = Stroke::new(*width as f32 * zoom, col);
                    if *dashed {
                        let pts = rounded_outline(r, rounding);
                        painter.extend(egui::Shape::dashed_line(&pts, line, 6.0 * zoom, 4.0 * zoom));
                    } else {
                        painter.add(egui::Shape::closed_line(rounded_outline(r, rounding), line));
                    }
                }
            }
            Shape::Ellipse { rect, fill, stroke, width } => {
                let c = to_screen(rect.c);
                let (rx, ry) = (rect.hw as f32 * zoom, rect.hh as f32 * zoom);
                let pts: Vec<Pos2> = (0..64)
                    .map(|i| {
                        let a = i as f32 / 64.0 * std::f32::consts::TAU;
                        Pos2::new(c.x + rx * a.cos(), c.y + ry * a.sin())
                    })
                    .collect();
                if let Some(col) = paint(fill) {
                    painter.add(egui::Shape::convex_polygon(pts.clone(), col, Stroke::NONE));
                }
                if let Some(col) = paint(stroke) {
                    painter.add(egui::Shape::closed_line(pts, Stroke::new(*width as f32 * zoom, col)));
                }
            }
            Shape::Text { c, text, size, fill, italic } => {
                let col = paint(fill).unwrap_or(Color32::BLACK);
                let mut job = egui::text::LayoutJob::default();
                job.append(
                    text,
                    0.0,
                    egui::TextFormat {
                        font_id: FontId::new((*size as f32 * zoom).max(1.0), family.clone()),
                        color: col,
                        italics: *italic,
                        ..Default::default()
                    },
                );
                let galley = painter.layout_job(job);
                let pos = to_screen(*c) - galley.size() / 2.0;
                painter.galley(pos, galley, col);
            }
        }
    }
}

/// The outline of a rectangle with rounded corners, as points.
fn rounded_outline(r: Rect, radius: f32) -> Vec<Pos2> {
    let radius = radius.min(r.width() / 2.0).min(r.height() / 2.0);
    if radius <= 0.5 {
        return vec![r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()];
    }
    let corners = [
        (Pos2::new(r.right() - radius, r.top() + radius), -90.0f32),
        (Pos2::new(r.right() - radius, r.bottom() - radius), 0.0),
        (Pos2::new(r.left() + radius, r.bottom() - radius), 90.0),
        (Pos2::new(r.left() + radius, r.top() + radius), 180.0),
    ];
    let mut pts = Vec::new();
    for (c, start) in corners {
        for k in 0..=6 {
            let a = (start + 15.0 * k as f32).to_radians();
            pts.push(Pos2::new(c.x + radius * a.cos(), c.y + radius * a.sin()));
        }
    }
    pts
}

const HELP: &str = "pathway Name
  HK:  Glucose => G6P [ATP => ADP]   // => irreversible, -> reversible
  PGI: G6P -> F6P ; kf*G6P - kr*F6P  // rate law after ;
  IN:  => A                          // source;  OUT: A =>  is a sink
  G6P -| HK                          // inhibition;  F26BP -o PFK  activation
  fb: D -| R1                        // a named regulation
  kf = 2*k                           // values and expressions
  F16BP is \"Fructose 1,6-bisphosphate\"
  compartment cytosol { Glucose, G6P }

  direction down                     // up, left, right
  place F26BP left of PFK            // right of, above, below [by 80]; at (x, y)
  align row: DHAP, GAP               // or column
  cycle TCA clockwise: Citrate, Isocitrate, aKG
  style species { fill: #DCEBFA; shape: rounded }
  style R5 { route: straight; stroke: firebrick; width: 2; spread: 60 }
  style fb { route: straight; via: right }
end";

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = &ui.ctx().clone();
        // Keyboard: Ctrl+S saves.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) {
            self.save(false);
        }
        // Ask before closing with unsaved edits.
        if ctx.input(|i| i.viewport().close_requested()) && !self.close_confirmed {
            if self.may_discard() {
                self.close_confirmed = true;
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
        self.redraw_if_needed(ctx);
        let title = format!("PathwaySketch - {}{}", self.file_name(), if self.dirty() { " *" } else { "" });
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));

        egui::Panel::top("toolbar").show(ui, |ui| {
            ui.add_space(3.0);
            self.toolbar(ui, ctx);
            ui.add_space(3.0);
        });
        egui::Panel::left("editor").resizable(true).default_size(560.0).min_size(280.0).show(ui, |ui| {
            self.editor(ui);
        });
        egui::CentralPanel::default().show(ui, |ui| {
            self.figure(ui);
        });
        if self.show_help {
            egui::Window::new("Quick reference").open(&mut self.show_help).default_width(560.0).show(ctx, |ui| {
                ui.label(egui::RichText::new(HELP).monospace().size(12.0));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("The full manual explains everything with examples:");
                    ui.hyperlink_to("web page", MANUAL_URL);
                    ui.hyperlink_to("PDF", PDF_MANUAL_URL);
                });
            });
        }
    }
}
