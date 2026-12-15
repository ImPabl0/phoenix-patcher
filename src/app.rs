use eframe::egui::{self, Color32, RichText, Rounding, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::mpsc;
use std::thread;

use crate::discord;
use crate::patcher;

// Discord palette
const BG_PRIMARY: Color32 = Color32::from_rgb(0x31, 0x33, 0x38);
const BG_SECONDARY: Color32 = Color32::from_rgb(0x2B, 0x2D, 0x31);
const BG_TERTIARY: Color32 = Color32::from_rgb(0x1E, 0x1F, 0x22);
const BLURPLE: Color32 = Color32::from_rgb(0x58, 0x65, 0xF2);
const BLURPLE_DARK: Color32 = Color32::from_rgb(0x47, 0x52, 0xC4);
const GREEN: Color32 = Color32::from_rgb(0x23, 0xA5, 0x59);
const RED: Color32 = Color32::from_rgb(0xF2, 0x3F, 0x43);
const YELLOW: Color32 = Color32::from_rgb(0xFE, 0xE7, 0x5C);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF2, 0xF3, 0xF5);
const TEXT_SECONDARY: Color32 = Color32::from_rgb(0xB5, 0xBA, 0xC1);
const TEXT_MUTED: Color32 = Color32::from_rgb(0x80, 0x84, 0x8E);

#[derive(Debug, Clone, PartialEq)]
enum AppPhase {
    Ready,
    Patching,
    Done,
    AlreadyPatched,
    Error(String),
    NotFound,
}

#[derive(Clone)]
struct LogEntry {
    icon: &'static str,
    color: Color32,
    text: String,
}

enum Msg {
    Log(LogEntry),
    Done(usize),
    Error(String),
}

pub struct PhoenixPatcherApp {
    phase: AppPhase,
    log: Vec<LogEntry>,
    rx: Option<mpsc::Receiver<Msg>>,
    exe_path: Option<PathBuf>,
    version: Option<String>,
    logo_tex: Option<egui::TextureHandle>,
    logo_size: Vec2,
    is_dragging: bool,
    drag_start: Option<egui::Pos2>,
}

impl PhoenixPatcherApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_theme(&cc.egui_ctx);

        let (phase, exe_path, version) = match discord::find_discord_phoenix() {
            Some(inst) => (AppPhase::Ready, Some(inst.exe_path), Some(inst.version)),
            None => (AppPhase::NotFound, None, None),
        };

        Self {
            phase,
            log: Vec::new(),
            rx: None,
            exe_path,
            version,
            logo_tex: None,
            logo_size: Vec2::ZERO,
            is_dragging: false,
            drag_start: None,
        }
    }

    fn start_patch(&mut self) {
        let Some(exe_path) = self.exe_path.clone() else { return };
        self.phase = AppPhase::Patching;
        self.log.clear();
        let (tx, rx) = mpsc::channel::<Msg>();
        self.rx = Some(rx);
        thread::spawn(move || run_patcher(exe_path, tx));
    }

    fn start_restore(&mut self) {
        let Some(exe_path) = &self.exe_path else { return };
        let bak = exe_path.with_extension("exe.bak");
        if !bak.exists() {
            self.log.push(LogEntry { icon: "!", color: YELLOW, text: "No backup file found.".into() });
            return;
        }
        match std::fs::copy(&bak, exe_path) {
            Ok(_) => {
                self.log.push(LogEntry { icon: "+", color: GREEN, text: "Backup restored successfully.".into() });
                self.phase = AppPhase::Ready;
            }
            Err(e) => {
                self.log.push(LogEntry { icon: "!", color: RED, text: format!("Restore failed: {e}. Is Discord running?") });
            }
        }
    }

    fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        while let Ok(msg) = rx.try_recv() {
            match msg {
                Msg::Log(entry) => self.log.push(entry),
                Msg::Done(n) => {
                    self.phase = if n == 0 { AppPhase::AlreadyPatched } else { AppPhase::Done };
                    self.rx = None;
                    return;
                }
                Msg::Error(e) => {
                    self.phase = AppPhase::Error(e);
                    self.rx = None;
                    return;
                }
            }
        }
    }

    fn ensure_logo(&mut self, ctx: &egui::Context) {
        if self.logo_tex.is_some() { return; }
        if let Some((img, w, h)) = render_logo() {
            let tex = ctx.load_texture("logo", img, egui::TextureOptions::LINEAR);
            let max_h: f32 = 72.0;
            let scale = max_h / h as f32;
            self.logo_size = Vec2::new(w as f32 * scale, max_h);
            self.logo_tex = Some(tex);
        }
    }
}

impl eframe::App for PhoenixPatcherApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0, 0.0, 0.0, 0.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll();
        self.ensure_logo(ctx);

        if self.phase == AppPhase::Patching {
            ctx.request_repaint();
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(BG_PRIMARY)
                    .rounding(Rounding::same(12.0))
                    .inner_margin(0.0),
            )
            .show(ctx, |ui| {
                // Custom title bar
                self.draw_title_bar(ui, ctx);

                // Content area with padding
                egui::Frame::none()
                    .inner_margin(egui::Margin::symmetric(20.0, 12.0))
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);

                        // Header: logo + title
                        ui.vertical_centered(|ui| {
                            if let Some(tex) = &self.logo_tex {
                                let rect = ui.allocate_space(self.logo_size).1;
                                ui.painter().image(
                                    tex.id(),
                                    rect,
                                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            }
                            ui.add_space(4.0);
                            ui.label(RichText::new("Phoenix Patcher").size(22.0).strong().color(TEXT_PRIMARY));
                            ui.label(RichText::new("Discord Phoenix Access Unlocker").size(12.0).color(TEXT_SECONDARY));
                        });

                        ui.add_space(8.0);

                        // Installation card
                        egui::Frame::none()
                            .fill(BG_SECONDARY)
                            .rounding(Rounding::same(8.0))
                            .inner_margin(12.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new("INSTALLATION").size(10.0).strong().color(TEXT_MUTED));
                                ui.add_space(2.0);
                                match &self.phase {
                                    AppPhase::NotFound => {
                                        ui.label(RichText::new("Discord Phoenix not found").color(RED));
                                        ui.label(RichText::new("Install Discord and enable Phoenix.").size(11.0).color(TEXT_SECONDARY));
                                    }
                                    _ => {
                                        let ver = self.version.as_deref().unwrap_or("unknown");
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new("+").color(GREEN).strong());
                                            ui.label(RichText::new(format!("Phoenix build {ver}")).color(TEXT_PRIMARY));
                                        });
                                        if let Some(p) = &self.exe_path {
                                            ui.label(RichText::new(p.display().to_string()).size(10.0).color(TEXT_MUTED));
                                        }
                                    }
                                }
                            });

                        ui.add_space(4.0);

                        // Progress log
                        egui::Frame::none()
                            .fill(BG_TERTIARY)
                            .rounding(Rounding::same(8.0))
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new("PROGRESS").size(10.0).strong().color(TEXT_MUTED));
                                ui.add_space(2.0);

                                let log_height = 140.0;
                                egui::ScrollArea::vertical()
                                    .max_height(log_height)
                                    .stick_to_bottom(true)
                                    .show(ui, |ui| {
                                        if self.log.is_empty() {
                                            ui.label(RichText::new("Ready to patch.").size(12.0).color(TEXT_MUTED));
                                        }
                                        for entry in &self.log {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(format!("[{}]", entry.icon)).color(entry.color).strong().size(12.0));
                                                ui.label(RichText::new(&entry.text).size(12.0).color(TEXT_PRIMARY));
                                            });
                                        }
                                    });
                            });

                        ui.add_space(8.0);

                        // Action button
                        ui.vertical_centered(|ui| {
                            let (label, enabled) = match &self.phase {
                                AppPhase::Ready => ("Patch Discord", true),
                                AppPhase::Patching => ("Patching...", false),
                                AppPhase::Done => ("Patched!", false),
                                AppPhase::AlreadyPatched => ("Already Patched", false),
                                AppPhase::Error(_) => ("Retry", true),
                                AppPhase::NotFound => ("Patch Discord", false),
                            };
                            let btn = egui::Button::new(
                                RichText::new(label).size(14.0).strong().color(Color32::WHITE),
                            )
                            .fill(if enabled { BLURPLE } else { BLURPLE_DARK })
                            .rounding(Rounding::same(4.0))
                            .min_size(Vec2::new(ui.available_width(), 40.0))
                            .stroke(Stroke::NONE);

                            if ui.add_enabled(enabled, btn).clicked() {
                                self.start_patch();
                            }
                        });

                        ui.add_space(4.0);

                        // Footer
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("v1.0.0").size(10.0).color(TEXT_MUTED));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let restore_btn = egui::Button::new(
                                    RichText::new("Restore Backup").size(10.0).color(TEXT_SECONDARY),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE);
                                if ui.add(restore_btn).clicked() {
                                    self.start_restore();
                                }
                            });
                        });
                    });
            });
    }
}

impl PhoenixPatcherApp {
    fn draw_title_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let title_bar_height = 36.0;
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), title_bar_height),
            egui::Sense::click_and_drag(),
        );

        // Draw title bar background
        ui.painter().rect_filled(
            rect,
            Rounding {
                nw: 12.0,
                ne: 12.0,
                sw: 0.0,
                se: 0.0,
            },
            BG_TERTIARY,
        );

        // Title text
        ui.painter().text(
            egui::pos2(rect.left() + 14.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            "Phoenix Patcher",
            egui::FontId::proportional(12.0),
            TEXT_MUTED,
        );

        // Window dragging
        if response.drag_started() {
            self.is_dragging = true;
            self.drag_start = ctx.input(|i| i.pointer.press_origin());
        }
        if response.dragged() && self.is_dragging {
            if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                if let Some(start) = self.drag_start {
                    let delta = pos - start;
                    if delta.length() > 0.0 {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                        self.is_dragging = false;
                        self.drag_start = None;
                    }
                }
            }
        }
        if response.drag_stopped() {
            self.is_dragging = false;
            self.drag_start = None;
        }

        // Buttons area
        let btn_size = Vec2::new(28.0, 28.0);
        let btn_y = rect.center().y - btn_size.y / 2.0;
        let margin_right = 8.0;
        let gap = 2.0;

        // Close button
        let close_rect = egui::Rect::from_min_size(
            egui::pos2(rect.right() - margin_right - btn_size.x, btn_y),
            btn_size,
        );
        let close_response = ui.allocate_rect(close_rect, egui::Sense::click());
        let close_color = if close_response.hovered() { RED } else { TEXT_MUTED };
        if close_response.hovered() {
            ui.painter().rect_filled(close_rect, Rounding::same(4.0), Color32::from_rgba_premultiplied(0xF2, 0x3F, 0x43, 40));
        }
        // X icon
        let cx = close_rect.center();
        let s = 5.0;
        ui.painter().line_segment([egui::pos2(cx.x - s, cx.y - s), egui::pos2(cx.x + s, cx.y + s)], Stroke::new(1.5, close_color));
        ui.painter().line_segment([egui::pos2(cx.x + s, cx.y - s), egui::pos2(cx.x - s, cx.y + s)], Stroke::new(1.5, close_color));
        if close_response.clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }

        // Minimize button
        let min_rect = egui::Rect::from_min_size(
            egui::pos2(close_rect.left() - gap - btn_size.x, btn_y),
            btn_size,
        );
        let min_response = ui.allocate_rect(min_rect, egui::Sense::click());
        let min_color = if min_response.hovered() { TEXT_PRIMARY } else { TEXT_MUTED };
        if min_response.hovered() {
            ui.painter().rect_filled(min_rect, Rounding::same(4.0), Color32::from_rgba_premultiplied(0x80, 0x84, 0x8E, 40));
        }
        // - icon
        let mc = min_rect.center();
        ui.painter().line_segment([egui::pos2(mc.x - s, mc.y), egui::pos2(mc.x + s, mc.y)], Stroke::new(1.5, min_color));
        if min_response.clicked() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
        }
    }
}

// Theming

fn apply_theme(ctx: &egui::Context) {
    let mut vis = egui::Visuals::dark();
    vis.panel_fill = Color32::TRANSPARENT;
    vis.window_fill = BG_PRIMARY;
    vis.extreme_bg_color = BG_TERTIARY;
    vis.faint_bg_color = BG_SECONDARY;
    vis.override_text_color = Some(TEXT_PRIMARY);
    vis.window_rounding = Rounding::same(12.0);
    vis.widgets.noninteractive.bg_fill = BG_SECONDARY;
    vis.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_SECONDARY);
    vis.widgets.inactive.bg_fill = BLURPLE;
    vis.widgets.inactive.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    vis.widgets.hovered.bg_fill = BLURPLE_DARK;
    vis.widgets.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    vis.widgets.active.bg_fill = BLURPLE_DARK;
    vis.widgets.active.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    ctx.set_visuals(vis);

    let mut style = (*ctx.style()).clone();
    style.spacing.item_spacing = Vec2::new(8.0, 6.0);
    ctx.set_style(style);
}

// Logo rendering

fn render_logo() -> Option<(egui::ColorImage, u32, u32)> {
    let raw_svg = include_str!("../logo.svg");
    let svg = recolor_svg(raw_svg);

    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default()).ok()?;
    let size = tree.size();
    let target_h = 144u32;
    let scale = target_h as f32 / size.height();
    let w = (size.width() * scale) as u32;

    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, target_h)?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, target_h as usize], pixmap.data());
    Some((img, w, target_h))
}

fn recolor_svg(svg: &str) -> String {
    svg.replace("#141E3F", "#1E1F22")
        .replace("#141e3f", "#1E1F22")
        .replace("#121E40", "#1E1F22")
        .replace("#121e40", "#1E1F22")
        .replace("#151E3F", "#1E1F22")
        .replace("#151e3f", "#1E1F22")
        .replace("#161E3F", "#1E1F22")
        .replace("#161e3f", "#1E1F22")
        .replace("#00D5CB", "#5865F2")
        .replace("#00d5cb", "#5865F2")
        .replace("#FEE564", "#F2F3F5")
        .replace("#fee564", "#F2F3F5")
        .replace("#FFF0BC", "#F2F3F5")
        .replace("#fff0bc", "#F2F3F5")
        .replace("#FEA761", "#5865F2")
        .replace("#fea761", "#5865F2")
        .replace("#FEA861", "#5865F2")
        .replace("#fea861", "#5865F2")
        .replace("#005BE0", "#4752C4")
        .replace("#005be0", "#4752C4")
        .replace("#D35935", "#F23F43")
        .replace("#d35935", "#F23F43")
        .replace("#D45935", "#F23F43")
        .replace("#d45935", "#F23F43")
        .replace("#D35835", "#F23F43")
        .replace("#d35835", "#F23F43")
}

// Patcher thread

fn run_patcher(exe_path: PathBuf, tx: mpsc::Sender<Msg>) {
    let send = |icon: &'static str, color: Color32, text: String| {
        let _ = tx.send(Msg::Log(LogEntry { icon, color, text }));
    };
    let ok = |t: String| send("+", GREEN, t);
    let info = |t: String| send("*", BLURPLE, t);
    let warn = |t: String| send("!", YELLOW, t);

    let backup = exe_path.with_extension("exe.bak");
    if !backup.exists() {
        info("Creating backup...".into());
        if let Err(e) = std::fs::copy(&exe_path, &backup) {
            let _ = tx.send(Msg::Error(format!("Backup failed: {e}")));
            return;
        }
        ok("Backup saved (Discord.exe.bak)".into());
    } else {
        ok("Backup already exists".into());
    }

    info("Reading Discord.exe...".into());
    let mut data = match std::fs::read(&exe_path) {
        Ok(d) => d,
        Err(e) => {
            let _ = tx.send(Msg::Error(format!("Cannot read Discord.exe: {e}\nIs Discord running?")));
            return;
        }
    };
    ok(format!("Loaded ({:.1} MB)", data.len() as f64 / 1_048_576.0));

    info("Parsing PE headers...".into());
    let engine = match patcher::PatchEngine::new(&data) {
        Ok(e) => e,
        Err(e) => {
            let _ = tx.send(Msg::Error(format!("PE parse error: {e}")));
            return;
        }
    };
    ok("PE headers parsed".into());

    info("Scanning for experiment gates...".into());
    let experiments = engine.find_experiments(&data);
    if experiments.is_empty() {
        warn("No experiment gate strings found.".into());
        let _ = tx.send(Msg::Done(0));
        return;
    }
    for exp in &experiments {
        ok(format!("Found: {}", exp.name));
    }

    info("Tracing references...".into());
    let targets = engine.find_patch_targets(&data, &experiments);
    if targets.is_empty() {
        warn("No patchable functions resolved.".into());
        let _ = tx.send(Msg::Done(0));
        return;
    }

    info("Applying patches...".into());
    let applied = engine.apply(&mut data, &targets);
    for t in &targets {
        if t.already_patched {
            warn(format!("Already patched at 0x{:X}", t.function_va));
        } else {
            ok(format!("Patched gate at 0x{:X}", t.function_va));
        }
    }

    if applied == 0 {
        ok("All gates already patched.".into());
        let _ = tx.send(Msg::Done(0));
        return;
    }

    if !engine.verify(&data, &targets) {
        let _ = tx.send(Msg::Error("Post-patch verification failed!".into()));
        return;
    }

    info("Writing patched binary...".into());
    if let Err(e) = std::fs::write(&exe_path, &data) {
        let _ = tx.send(Msg::Error(format!("Cannot write: {e}\nIs Discord running?")));
        return;
    }
    ok("Phoenix is now unlocked! Restart Discord.".into());
    let _ = tx.send(Msg::Done(applied));
}
