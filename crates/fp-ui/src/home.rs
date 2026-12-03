//! Home screen frame: the sidebar (brand, navigation, updates), the page
//! header and the page body.

use crate::art;
use crate::model::{self, Glyph, Pane, Tab};
use crate::shell::{Shell, UPDATE_RESULT_SHOWN, UiAction, UpdateLine};
use crate::theme;
use crate::widgets;
use eframe::egui::{self, Color32, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use fp_core::settings::Weathers;

/// Width of the sidebar, which runs the full height of the window.
pub const SIDEBAR_W: f32 = 232.0;
/// Height of the bar over a page: its title and its action.
pub const HEADER_H: f32 = 68.0;
/// Room at the top of the sidebar for the system's window buttons.
const BUTTONS_ROOM: f32 = 46.0;
/// Height of a sidebar row and the gap between two.
const ROW_H: f32 = 32.0;
const ROW_GAP: f32 = 2.0;

/// Colour of a tab's sidebar icon.
fn tab_icon(tab: Tab) -> (Glyph, u32) {
    match tab {
        Tab::Effects => (Glyph::SnowOnly, 0x0A84FF),
        Tab::Wallpapers => (Glyph::Photo, 0x30B0C7),
        Tab::HowTo => (Glyph::Info, 0xFF9F0A),
        Tab::Changelog => (Glyph::Sparkle, 0xBF5AF2),
        Tab::Settings => (Glyph::Gear, theme::GRAY_GLYPH),
    }
}

/// Colour of a settings pane's sidebar icon.
fn pane_tint(pane: Pane) -> u32 {
    match pane {
        Pane::General => theme::GRAY_GLYPH,
        Pane::Screens => 0x5E5CE6,
        Pane::About => 0x30D158,
        Pane::Help => 0xFF6482,
    }
}

/// One sidebar destination.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Dest {
    Tab(Tab),
    Pane(Pane),
}

impl Shell {
    pub(crate) fn home_ui(&mut self, ui: &mut Ui, w: &Weathers) {
        let tk = self.tk;
        let full = ui.max_rect();
        let ctx = ui.ctx().clone();
        self.pane = model::pane_to_open(self.pane, self.host.displays.len());

        let side = Rect::from_min_size(full.min, vec2(SIDEBAR_W, full.height()));
        let page = Rect::from_min_max(pos2(side.right(), full.top()), full.max);

        // The page: a graphite gradient with two faint pools of light, so
        // the glass on it has something to catch.
        let (top, bottom) = tk.backdrop();
        art::gradient(ui.painter(), page, top, bottom);
        let p = ui.painter().with_clip_rect(page);
        glow(&p, pos2(page.right() - 120.0, page.top() - 60.0), 420.0, theme::rgb_a(theme::ACCENT, 0.13));
        glow(&p, pos2(page.left() + 80.0, page.bottom() + 120.0), 460.0, theme::rgb_a(0x7D5CFF, 0.10));

        // The sidebar: the system's glass where the host draws it behind the
        // window (the UI only tints it), a plain pane elsewhere.
        if self.host.backdrop {
            ui.painter().rect_filled(side, 0.0, tk.sidebar_tint());
            self.glass = Some(side);
        } else {
            ui.painter().rect_filled(side, 0.0, tk.sidebar());
        }
        let edge = Rect::from_min_size(pos2(side.right() - 1.0, side.top()), vec2(1.0, side.height()));
        ui.painter().rect_filled(edge, 0.0, tk.hairline());

        self.sidebar(ui, side);

        // Header: the page title and, on the effects page, the off button.
        let title = match self.tab {
            Tab::Settings => self.t(self.pane.title()),
            tab => self.t(tab.title()),
        };
        ui.painter().text(
            pos2(page.left() + 28.0, page.top() + 42.0),
            egui::Align2::LEFT_CENTER,
            title,
            theme::semibold(22.0),
            tk.ink_a(0.95),
        );
        if self.tab == Tab::Effects && w.weather_on() {
            // Below the title bar zone (caption buttons, the system's drag
            // area), which takes the clicks.
            let right = page.right() - 28.0;
            let r = Rect::from_min_max(pos2(right - 260.0, page.top() + 30.0), pos2(right, page.top() + 60.0));
            let mut inner =
                ui.new_child(UiBuilder::new().max_rect(r).layout(egui::Layout::right_to_left(egui::Align::Center)));
            if widgets::quiet_button(&mut inner, &tk, self.t(fp_text::Key::TurnOffEffects), 30.0, true).clicked() {
                self.emit(UiAction::Tray(crate::TrayAction::Off));
            }
        }

        // Body.
        let body = Rect::from_min_max(pos2(page.left(), page.top() + HEADER_H), page.max);
        let mut body_ui = ui.new_child(UiBuilder::new().max_rect(body));
        match self.tab {
            Tab::Effects => self.scroll_body(&mut body_ui, "effects", |s, ui| s.effects_tab(ui, w)),
            Tab::Wallpapers => self.scroll_body(&mut body_ui, "wallpapers", |s, ui| s.wallpapers_tab(ui, w)),
            Tab::HowTo => self.scroll_body(&mut body_ui, "howto", |s, ui| s.howto_tab(ui)),
            Tab::Changelog => self.scroll_body(&mut body_ui, "changelog", |s, ui| s.changelog_tab(ui)),
            Tab::Settings => {
                let id = format!("pane{}", self.pane as u8);
                self.scroll_body(&mut body_ui, &id, |s, ui| s.settings_tab(ui, w));
                self.language_popup(&ctx);
            }
        }
        self.time_card_ui(&ctx, w);
    }

    /// Scrollable page body with the page margin (28, 4, 28, 32).
    fn scroll_body(&mut self, ui: &mut Ui, id: &str, add: impl FnOnce(&mut Shell, &mut Ui)) {
        let out = egui::ScrollArea::vertical().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
            egui::Frame::new().inner_margin(egui::Margin { left: 28, right: 28, top: 4, bottom: 32 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                add(self, ui);
            });
        });
        // Fades as scroll cues: content runs on above or below.
        let r = out.inner_rect;
        let (top, bottom) = self.tk.backdrop();
        if out.state.clamped_offset().y > 1.0 {
            let strip = Rect::from_min_max(r.min, pos2(r.right(), r.top() + 18.0));
            art::gradient(ui.painter(), strip, top, top.gamma_multiply(0.0));
        }
        if out.content_size.y - out.state.clamped_offset().y - r.height() > 4.0 {
            let strip = Rect::from_min_max(pos2(r.left(), r.bottom() - 36.0), r.max);
            art::gradient(ui.painter(), strip, bottom.gamma_multiply(0.0), bottom);
        }
    }

    /// The sidebar: brand, destinations with the sliding highlight, updates.
    fn sidebar(&mut self, ui: &mut Ui, side: Rect) {
        let tk = self.tk;
        let ctx = ui.ctx().clone();
        // Our own caption buttons sit at the top right, so the brand starts
        // at the top; the system's sit over the sidebar.
        let mut y = side.top() + if self.host.custom_chrome { 22.0 } else { BUTTONS_ROOM };

        // Brand: icon, name, version.
        if let Some(t) = self.tex.app_icon(&ctx, 32.0) {
            let r = Rect::from_min_size(pos2(side.left() + 18.0, y), vec2(32.0, 32.0));
            ui.painter().image(t.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        ui.painter().text(
            pos2(side.left() + 60.0, y + 9.0),
            egui::Align2::LEFT_CENTER,
            self.t(fp_text::Key::AppName),
            theme::semibold(15.0),
            tk.ink_a(0.95),
        );
        ui.painter().text(
            pos2(side.left() + 60.0, y + 25.0),
            egui::Align2::LEFT_CENTER,
            fp_text::version(self.lang, &self.host.version),
            widgets::font(11.0),
            tk.secondary(),
        );
        y += 32.0 + 20.0;

        // Destinations: the tabs, then the settings panes under their title.
        let mut rows: Vec<(Dest, Rect)> = Vec::new();
        for tab in Tab::ALL.into_iter().filter(|t| *t != Tab::Settings) {
            rows.push((
                Dest::Tab(tab),
                Rect::from_min_size(pos2(side.left() + 10.0, y), vec2(SIDEBAR_W - 20.0, ROW_H)),
            ));
            y += ROW_H + ROW_GAP;
        }
        y += 14.0;
        ui.painter().text(
            pos2(side.left() + 20.0, y + 8.0),
            egui::Align2::LEFT_CENTER,
            self.t(Tab::Settings.title()),
            theme::semibold(11.5),
            tk.secondary(),
        );
        y += 24.0;
        for pane in model::panes(self.host.displays.len()) {
            rows.push((
                Dest::Pane(pane),
                Rect::from_min_size(pos2(side.left() + 10.0, y), vec2(SIDEBAR_W - 20.0, ROW_H)),
            ));
            y += ROW_H + ROW_GAP;
        }

        // The highlight slides to the current destination.
        let current = if self.tab == Tab::Settings { Dest::Pane(self.pane) } else { Dest::Tab(self.tab) };
        if let Some((_, target)) = rows.iter().find(|(d, _)| *d == current) {
            let id = egui::Id::unique("fp_nav_y");
            let jump = self.tab_pill.is_none() || self.reduce_motion;
            let top = ctx.animate_value_with_time(id, target.top(), if jump { 0.0 } else { 0.22 });
            self.tab_pill = Some((target.top(), target.height()));
            let r = Rect::from_min_size(pos2(target.left(), top), target.size());
            ui.painter().rect_filled(r, theme::R_ROW, tk.ink_a(0.11));
            widgets::bead(ui.painter(), r, theme::R_ROW, 3.0, 0.55);
        }

        let mut hit = None;
        for (dest, rect) in rows {
            let (id, title, glyph, tint, badge) = match dest {
                Dest::Tab(t) => {
                    let (g, c) = tab_icon(t);
                    (egui::Id::unique(("fp_tab", t as u8)), t.title(), g, c, t == Tab::Changelog && self.badge)
                }
                Dest::Pane(p) => (egui::Id::unique(("fp_nav", p as u8)), p.title(), p.glyph(), pane_tint(p), false),
            };
            let resp = ui.interact(rect, id, Sense::click());
            let selected = dest == current;
            if !selected && resp.hovered() {
                ui.painter().rect_filled(rect, theme::R_ROW, tk.ink06());
            }
            let chip = Rect::from_center_size(pos2(rect.left() + 8.0 + 11.0, rect.center().y), vec2(22.0, 22.0));
            widgets::icon_chip(ui.painter(), chip, tint, glyph);
            let ink = tk.ink_a(if selected { 0.96 } else { 0.78 });
            let font = if selected { theme::semibold(13.5) } else { widgets::font(13.5) };
            let room = rect.width() - 40.0 - if badge { 30.0 } else { 10.0 };
            let full_title = self.t(title).to_string();
            let mut job = egui::text::LayoutJob::simple_singleline(full_title.clone(), font.clone(), ink);
            job.wrap = egui::text::TextWrapping {
                max_width: room,
                max_rows: 1,
                break_anywhere: true,
                overflow_character: Some('…'),
            };
            let g = ui.painter().layout_job(job);
            ui.painter().galley(pos2(rect.left() + 40.0, rect.center().y - g.size().y / 2.0), g, ink);
            if badge {
                let c = pos2(rect.right() - 16.0, rect.center().y);
                ui.painter().circle_filled(c, 8.0, tk.accent());
                ui.painter().text(c, egui::Align2::CENTER_CENTER, "1", widgets::font(10.0), Color32::WHITE);
            }
            let natural = ui.painter().layout_no_wrap(full_title.clone(), font, ink).size().x;
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            let resp = if natural > room { resp.on_hover_text(full_title) } else { resp };
            if resp.clicked() {
                hit = Some(dest);
            }
        }
        match hit {
            Some(Dest::Tab(t)) => self.pick_tab(t),
            Some(Dest::Pane(p)) => {
                self.pick_tab(Tab::Settings);
                self.pane = p;
            }
            None => {}
        }

        // Updates, at the foot of the sidebar.
        let foot =
            Rect::from_min_max(pos2(side.left() + 14.0, side.bottom() - 16.0 - 34.0), side.max - vec2(14.0, 16.0));
        let mut foot_ui =
            ui.new_child(UiBuilder::new().max_rect(foot).layout(egui::Layout::left_to_right(egui::Align::Center)));
        foot_ui.set_clip_rect(side);
        self.update_button(&mut foot_ui);
    }

    /// "Check for updates" with its 4 s status line (ui 2.3).
    fn update_button(&mut self, ui: &mut Ui) {
        let tk = self.tk;
        if let UpdateLine::UpToDate { at } | UpdateLine::Offline { at } = self.update
            && self.now - at >= UPDATE_RESULT_SHOWN
        {
            self.update = UpdateLine::Idle;
        }
        if matches!(self.update, UpdateLine::UpToDate { .. } | UpdateLine::Offline { .. }) {
            // Nothing else repaints an idle window: come back to clear the line.
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        }
        match self.update.clone() {
            UpdateLine::Idle => {
                if widgets::ghost_button(ui, &tk, self.t(fp_text::Key::SetCheckUpdates)).clicked() {
                    self.update = UpdateLine::Checking;
                    self.emit(UiAction::CheckUpdates);
                }
            }
            UpdateLine::Checking => {
                ui.add_space(6.0);
                widgets::label(ui, self.t(fp_text::Key::UpdChecking), 12.0, tk.secondary());
            }
            UpdateLine::UpToDate { .. } => {
                ui.add_space(6.0);
                widgets::label(ui, &format!("\u{2713} {}", self.t(fp_text::Key::SetUpToDate)), 12.0, tk.secondary());
            }
            UpdateLine::Offline { .. } => {
                // The warning replaces the button for its 4 seconds: both do
                // not fit the sidebar in every language.
                ui.add_space(6.0);
                widgets::label(ui, self.t(fp_text::Key::UpdOffline), 12.0, theme::rgb(theme::WARNING));
            }
            UpdateLine::Available { version, url: _ } => {
                let text = fp_text::update_available(self.lang, &version);
                let st = widgets::PillStyle {
                    height: 30.0,
                    pad: 14.0,
                    size: 13.0,
                    fill: tk.accent(),
                    pressed_fill: tk.accent().gamma_multiply(0.75),
                    hover_fill: tk.accent().gamma_multiply(0.88),
                    border: None,
                    text: Color32::WHITE,
                };
                if widgets::pill(ui, &text, st, true).clicked() {
                    self.emit(UiAction::ShowUpdate);
                }
            }
        }
    }
}

/// A soft pool of light: `color` at `c`, fading to nothing at `radius`.
pub(crate) fn glow(p: &egui::Painter, c: egui::Pos2, radius: f32, color: Color32) {
    const SEGMENTS: usize = 40;
    const RINGS: usize = 6;
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let mut m = egui::Mesh::default();
    m.colored_vertex(c, color);
    // Rings with a smooth falloff: a two-stop fan shows as a cone.
    for ring in 1..=RINGS {
        let k = ring as f32 / RINGS as f32;
        let alpha = (f32::from(a) * (1.0 - k).powi(2)).round() as u8;
        for i in 0..SEGMENTS {
            let t = i as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
            m.colored_vertex(c + vec2(t.cos(), t.sin()) * radius * k, Color32::from_rgba_unmultiplied(r, g, b, alpha));
        }
    }
    let n = SEGMENTS as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    for ring in 1..RINGS as u32 {
        let (a0, b0) = (1 + (ring - 1) * n, 1 + ring * n);
        for i in 0..n {
            let j = (i + 1) % n;
            m.add_triangle(a0 + i, b0 + i, b0 + j);
            m.add_triangle(a0 + i, b0 + j, a0 + j);
        }
    }
    p.add(egui::Shape::mesh(m));
}

/// Own mascot art at `side` points high, for the onboarding pages.
pub(crate) fn mascot_pixmap(side: f64, scale: f32, waving: bool) -> Option<fp_paint::tiny_skia::Pixmap> {
    let w = (0.8 * side * f64::from(scale)).ceil().max(1.0) as u32;
    let h = (side * f64::from(scale)).ceil().max(1.0) as u32;
    let mut pm = fp_paint::tiny_skia::Pixmap::new(w, h)?;
    fp_snowman::paint_mascot(&mut pm, scale, side, waving);
    Some(pm)
}

/// Halo ring segments.
const HALO_SEGMENTS: usize = 16;
/// Curve samples per bank bezier.
const BANK_STEPS: usize = 24;
/// Halo colour rgb(0.1, 0.3, 0.7) (snow-sim 3.17).
const HALO_RGB: [u8; 3] = [26, 77, 179];

/// Halo radius of a flake of radius `r` (snow-sim 3.17).
pub(crate) fn halo_radius(r: f64) -> f32 {
    (r + 2.0) as f32
}

fn scaled_alpha(base: f32, opacity: f32) -> u8 {
    (base * opacity.clamp(0.0, 1.0)).round() as u8
}

/// Triangle-fan stand-in for the radial halo gradient: alpha 64/255 at the
/// centre falling to 0 at `radius`.
fn halo_mesh(c: egui::Pos2, radius: f32, opacity: f32) -> egui::Mesh {
    let [r, g, b] = HALO_RGB;
    let mut m = egui::Mesh::default();
    m.colored_vertex(c, Color32::from_rgba_unmultiplied(r, g, b, scaled_alpha(64.0, opacity)));
    for i in 0..HALO_SEGMENTS {
        let a = i as f32 / HALO_SEGMENTS as f32 * std::f32::consts::TAU;
        m.colored_vertex(c + vec2(a.cos(), a.sin()) * radius, Color32::from_rgba_unmultiplied(r, g, b, 0));
    }
    for i in 0..HALO_SEGMENTS as u32 {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % HALO_SEGMENTS as u32);
    }
    m
}

/// Falling flakes over `rect` (not hit-testable): `fp_snow::decor::dots`,
/// each with its halo first, then the white disc (snow-sim 3.17).
pub(crate) fn paint_snow(ui: &Ui, rect: Rect, count: usize, t: f64, opacity: f32) {
    for d in fp_snow::decor::dots(count, f64::from(rect.width()), f64::from(rect.height()), t) {
        let c = pos2(rect.left() + d.x as f32, rect.top() + d.y as f32);
        ui.painter().add(egui::Shape::mesh(halo_mesh(c, halo_radius(d.radius), opacity)));
        let fill = Color32::from_white_alpha((255.0 * d.alpha * f64::from(opacity)) as u8);
        ui.painter().circle_filled(c, d.radius as f32, fill);
    }
}

fn cubic(p: [(f32, f32); 4], t: f32) -> (f32, f32) {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    (
        w[0] * p[0].0 + w[1] * p[1].0 + w[2] * p[2].0 + w[3] * p[3].0,
        w[0] * p[0].1 + w[1] * p[1].1 + w[2] * p[2].1 + w[3] * p[3].1,
    )
}

/// Top edge of the snow bank in local points (origin top-left, y down) for a
/// `w` x `h` bank: three cubic beziers (snow-sim 3.17), `BANK_STEPS` samples
/// each, joints included once.
pub(crate) fn bank_path(w: f32, h: f32) -> Vec<egui::Pos2> {
    const CURVES: [[(f32, f32); 4]; 3] = [
        [(0.0, 0.42), (0.12, 0.05), (0.26, 0.05), (0.38, 0.30)],
        [(0.38, 0.30), (0.5, 0.55), (0.6, 0.1), (0.72, 0.34)],
        [(0.72, 0.34), (0.84, 0.58), (0.94, 0.18), (1.0, 0.22)],
    ];
    let mut out = vec![pos2(0.0, 0.42 * h)];
    for c in CURVES {
        for i in 1..=BANK_STEPS {
            let (x, y) = cubic(c, i as f32 / BANK_STEPS as f32);
            out.push(pos2(x * w, y * h));
        }
    }
    out
}

/// Fill of the bank: vertical strips from each top sample down to `h`
/// (the shape is concave, so a convex fill would be wrong).
fn bank_mesh(path: &[egui::Pos2], h: f32, color: Color32) -> egui::Mesh {
    let mut m = egui::Mesh::default();
    for p in path {
        m.colored_vertex(*p, color);
        m.colored_vertex(pos2(p.x, h), color);
    }
    for i in 0..path.len().saturating_sub(1) as u32 {
        let k = i * 2;
        m.add_triangle(k, k + 1, k + 2);
        m.add_triangle(k + 1, k + 3, k + 2);
    }
    m
}

/// A snow bank of `height` at the bottom of `rect`: white fill with a 1.5 px
/// Frost (#CCDBF2, 0.7) stroke on the top edge; `opacity` scales both.
pub(crate) fn paint_bank(ui: &Ui, rect: Rect, height: f32, opacity: f32) {
    let painter = ui.painter().with_clip_rect(rect);
    let origin = pos2(rect.left(), rect.bottom() - height);
    let local = bank_path(rect.width(), height);
    let mut mesh = bank_mesh(&local, height, Color32::from_white_alpha(scaled_alpha(255.0, opacity)));
    mesh.translate(origin.to_vec2());
    painter.add(egui::Shape::mesh(mesh));
    let top: Vec<_> = local.iter().map(|p| origin + p.to_vec2()).collect();
    let stroke = egui::Stroke::new(1.5, Color32::from_rgba_unmultiplied(204, 219, 242, scaled_alpha(179.0, opacity)));
    painter.add(egui::Shape::line(top, stroke));
}

#[cfg(test)]
mod decor_tests {
    use super::*;

    #[test]
    fn halo_is_two_points_wider_than_flake() {
        assert_eq!(halo_radius(3.0), 5.0);
        let m = halo_mesh(pos2(10.0, 10.0), halo_radius(3.0), 1.0);
        assert_eq!(m.vertices.len(), 1 + HALO_SEGMENTS);
        assert_eq!(m.vertices[0].color, Color32::from_rgba_unmultiplied(26, 77, 179, 64));
        let r = (m.vertices[1].pos - pos2(10.0, 10.0)).length();
        assert!((r - 5.0).abs() < 1e-4);
        assert_eq!(m.vertices[1].color, Color32::TRANSPARENT);
        assert_eq!(halo_mesh(pos2(0.0, 0.0), 1.0, 0.5).vertices[0].color.a(), 32);
    }

    #[test]
    fn bank_path_hits_spec_joints() {
        let (w, h) = (200.0, 34.0);
        let p = bank_path(w, h);
        assert_eq!(p.len(), 1 + 3 * BANK_STEPS);
        let near = |a: egui::Pos2, x: f32, y: f32| (a.x - x * w).abs() < 1e-3 && (a.y - y * h).abs() < 1e-3;
        assert!(near(p[0], 0.0, 0.42));
        assert!(near(p[BANK_STEPS], 0.38, 0.30));
        assert!(near(p[2 * BANK_STEPS], 0.72, 0.34));
        assert!(near(p[3 * BANK_STEPS], 1.0, 0.22));
    }

    #[test]
    fn bank_mesh_strips_reach_bottom() {
        let p = bank_path(100.0, 20.0);
        let m = bank_mesh(&p, 20.0, Color32::WHITE);
        assert_eq!(m.vertices.len(), p.len() * 2);
        assert_eq!(m.indices.len(), (p.len() - 1) * 6);
        assert!(m.vertices.iter().skip(1).step_by(2).all(|v| v.pos.y == 20.0));
        assert!(bank_mesh(&[], 1.0, Color32::WHITE).is_empty());
    }
}
