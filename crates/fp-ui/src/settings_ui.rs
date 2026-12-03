//! Settings panes (ui 3.5): General / Screens / About / Help as grouped
//! forms, the language picker and the city search. The panes are picked in
//! the sidebar (`home`).

use crate::art;
use crate::cardmodel::{CityState, city_label};
use crate::model::{self, Glyph, Pane};
use crate::shell::{LoginNote, Shell, UiAction};
use crate::theme;
use crate::widgets;
use eframe::egui::{self, Color32, Rect, Sense, Ui, UiBuilder, pos2, vec2};
use fp_core::effect::{Lang, Visitor};
use fp_core::settings::Weathers;
use fp_text::Key;

/// Open-Meteo attribution link (weather data licence page).
pub const OPEN_METEO_URL: &str = "https://open-meteo.com/";

/// Inset of a row's content from the sides of its group.
const ROW_PAD: f32 = 16.0;
/// Space between two groups.
const GROUP_GAP: f32 = 14.0;

impl Shell {
    /// The current pane's page (the title is in the header).
    pub(crate) fn settings_tab(&mut self, ui: &mut Ui, w: &Weathers) {
        let tk = self.tk;
        let pane = self.pane;
        ui.spacing_mut().item_spacing.y = 0.0;
        if let Some(d) = pane.detail() {
            widgets::wrapped(ui, self.t(d), 13.0, tk.secondary());
            ui.add_space(GROUP_GAP);
        }
        match pane {
            Pane::General => self.general_pane(ui, w),
            Pane::Screens => self.screens_pane(ui, w),
            Pane::About => self.about_pane(ui),
            Pane::Help => self.help_pane(ui),
        }
    }

    /// A group of rows, then the gap to the next one.
    fn group(&mut self, ui: &mut Ui, add: impl FnOnce(&mut Shell, &mut Ui)) {
        let tk = self.tk;
        widgets::group(ui, &tk, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            add(self, ui);
        });
        ui.add_space(GROUP_GAP);
    }

    /// One settings row (ui 3.5 Row): title, optional detail, optional
    /// element under the text, a control at the right. `last` hides the
    /// line under it.
    // A settings row is title, detail, width of the control, last flag, indent,
    // and two closures; a parameter struct would only rename them.
    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut Ui,
        title: &str,
        detail: Option<&str>,
        control_w: f32,
        last: bool,
        indent: f32,
        under: impl FnOnce(&mut Shell, &mut Ui),
        control: impl FnOnce(&mut Shell, &mut Ui),
    ) {
        self.row_styled(ui, title, detail, control_w, last, indent, false, under, control);
    }

    /// `row` with an optional semibold title (About section headings).
    #[allow(clippy::too_many_arguments)]
    fn row_styled(
        &mut self,
        ui: &mut Ui,
        title: &str,
        detail: Option<&str>,
        control_w: f32,
        last: bool,
        indent: f32,
        bold: bool,
        under: impl FnOnce(&mut Shell, &mut Ui),
        control: impl FnOnce(&mut Shell, &mut Ui),
    ) {
        let tk = self.tk;
        ui.add_space(12.0);
        // Centre a bare title against a taller control.
        let pad = if detail.is_none() && control_w > 0.0 { 4.0 } else { 0.0 };
        let right = ui.max_rect().right() - ROW_PAD;
        let gap = if control_w > 0.0 { 20.0 } else { 0.0 };
        let left_w = (right - ui.cursor().left() - ROW_PAD - indent - control_w - gap).max(120.0);
        let top = ui.cursor().top();
        let left = ui.allocate_ui_with_layout(
            vec2(left_w + ROW_PAD + indent, 0.0),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.add_space(pad);
                ui.horizontal(|ui| {
                    ui.add_space(ROW_PAD + indent);
                    ui.vertical(|ui| {
                        ui.set_width(left_w);
                        if bold {
                            widgets::wrapped_bold(ui, title, 13.5, tk.ink());
                        } else {
                            widgets::wrapped(ui, title, 13.5, tk.ink());
                        }
                        if let Some(d) = detail {
                            ui.add_space(3.0);
                            widgets::wrapped(ui, d, 12.0, tk.secondary());
                        }
                        under(self, ui);
                    });
                });
            },
        );
        let r = left.response.rect;
        let height = r.height().max(24.0);
        let cr = Rect::from_min_size(pos2(right - control_w, top), vec2(control_w, height));
        let mut cui =
            ui.new_child(UiBuilder::new().max_rect(cr).layout(egui::Layout::right_to_left(egui::Align::Center)));
        control(self, &mut cui);
        if height > r.height() {
            ui.add_space(height - r.height());
        }
        ui.add_space(12.0);
        if !last {
            ui.horizontal(|ui| {
                ui.add_space(ROW_PAD + indent);
                widgets::divider(ui, tk.hairline());
            });
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn switch_row(
        &mut self,
        ui: &mut Ui,
        title: &str,
        detail: Option<&str>,
        on: bool,
        indent: f32,
        last: bool,
        make: impl FnOnce(bool) -> UiAction,
    ) {
        let mut flip = None;
        self.row(
            ui,
            title,
            detail,
            50.0,
            last,
            indent,
            |_, _| {},
            |s, ui| {
                flip = widgets::switch(ui, &s.tk, on, true, true);
            },
        );
        if let Some(v) = flip {
            self.emit(make(v));
        }
    }

    fn general_pane(&mut self, ui: &mut Ui, w: &Weathers) {
        let s = w.settings.clone();
        let lang = self.lang;

        // Language picker.
        self.group(ui, |sh, ui| {
            let mut open_at = None;
            sh.row(
                ui,
                fp_text::language_label(),
                None,
                190.0,
                true,
                0.0,
                |_, _| {},
                |sh, ui| {
                    let tk = sh.tk;
                    let g = ui.painter().layout_no_wrap(lang.native_name().to_string(), widgets::font(13.0), tk.ink());
                    let size = vec2(12.0 + 20.0 + 8.0 + g.size().x + 8.0 + 10.0 + 12.0, 30.0);
                    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
                    ui.painter().rect_filled(rect, 15.0, tk.ink_a(if resp.hovered() { 0.14 } else { 0.09 }));
                    widgets::bead(ui.painter(), rect, 15.0, 3.0, 0.75);
                    let badge = pos2(rect.left() + 12.0 + 10.0, rect.center().y);
                    ui.painter().circle_filled(badge, 10.0, theme::rgb(art::lang_color(lang)));
                    ui.painter().text(
                        badge,
                        egui::Align2::CENTER_CENTER,
                        lang.code(),
                        widgets::font(9.0),
                        Color32::WHITE,
                    );
                    ui.painter().galley(
                        pos2(rect.left() + 12.0 + 20.0 + 8.0, rect.center().y - g.size().y / 2.0),
                        g.clone(),
                        tk.ink(),
                    );
                    widgets::glyph(
                        ui.painter(),
                        Glyph::Chevron,
                        pos2(rect.right() - 12.0 - 5.0, rect.center().y),
                        9.0,
                        tk.secondary(),
                    );
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        open_at = Some(rect.right_bottom() + vec2(0.0, 6.0));
                    }
                },
            );
            if open_at.is_some() {
                sh.lang_popup = open_at;
            }
        });

        // Weather location (Open-Meteo city search).
        self.group(ui, |sh, ui| sh.city_row(ui, w));

        self.group(ui, |sh, ui| {
            sh.switch_row(
                ui,
                sh.t(Key::SetSnowballs),
                Some(sh.t(Key::SetSnowballsDetail)),
                s.snowballs,
                0.0,
                false,
                UiAction::SetSnowballs,
            );
            // Open at login: state from the OS; failures flip it back with a note.
            let note = sh.login_note;
            let mut flip = None;
            let on = sh.login_on;
            sh.row(
                ui,
                sh.t(Key::SetLogin),
                Some(sh.t(Key::SetLoginDetail)),
                50.0,
                true,
                0.0,
                |sh, ui| {
                    if let Some(n) = note {
                        ui.add_space(6.0);
                        let key = if n == LoginNote::Blocked { Key::SetLoginBlocked } else { Key::SetLoginFailed };
                        widgets::wrapped(ui, sh.t(key), 12.0, lighten(theme::rgb(theme::ERROR_RED)));
                    }
                },
                |sh, ui| flip = widgets::switch(ui, &sh.tk, on, true, true),
            );
            if let Some(v) = flip {
                sh.login_note = None;
                sh.login_on = v;
                sh.emit(UiAction::SetLaunchAtLogin(v));
            }
        });

        self.group(ui, |sh, ui| {
            sh.switch_row(
                ui,
                sh.t(Key::SetBehind),
                Some(sh.t(Key::SetBehindDetail)),
                s.behind_windows,
                0.0,
                false,
                UiAction::SetBehindWindows,
            );
            sh.switch_row(
                ui,
                sh.t(Key::SetObjectsBehind),
                Some(sh.t(Key::SetObjectsBehindDetail)),
                s.objects_behind,
                0.0,
                false,
                UiAction::SetObjectsBehind,
            );
            sh.switch_row(
                ui,
                sh.t(Key::SetKeepClear),
                Some(sh.t(Key::SetKeepClearDetail)),
                s.keep_clear,
                0.0,
                true,
                UiAction::SetKeepClear,
            );
        });

        // Visitors: master + four children, then how often they come.
        self.group(ui, |sh, ui| {
            let master = model::visitors_master_on(&s);
            let mut flip = None;
            sh.row(
                ui,
                sh.t(Key::SetVisitors),
                Some(sh.t(Key::SetVisitorsDetail)),
                50.0,
                false,
                0.0,
                |_, _| {},
                |sh, ui| {
                    flip = widgets::switch(ui, &sh.tk, master, true, true);
                },
            );
            if let Some(v) = flip {
                for vis in Visitor::ALL {
                    sh.emit(UiAction::SetVisitor(vis, v));
                }
            }
            for vis in Visitor::ALL {
                sh.switch_row(ui, sh.t(model::visitor_key(vis)), None, s.comes(vis), 22.0, false, move |v| {
                    UiAction::SetVisitor(vis, v)
                });
            }
            sh.switch_row(
                ui,
                sh.t(Key::SetOften),
                Some(sh.t(Key::SetOftenDetail)),
                s.often_visits,
                0.0,
                true,
                UiAction::SetOftenVisits,
            );
        });

        // Battery and automatic updates, each only where it applies (updates
        // only where this copy can replace itself).
        let auto = self.host.update_manual.is_none();
        let battery = self.host.has_battery;
        if battery || auto {
            self.group(ui, |sh, ui| {
                if battery {
                    sh.switch_row(
                        ui,
                        sh.t(Key::SetBattery),
                        Some(sh.t(Key::SetBatteryDetail)),
                        s.pause_on_battery,
                        0.0,
                        !auto,
                        UiAction::SetPauseOnBattery,
                    );
                }
                if auto {
                    sh.switch_row(
                        ui,
                        sh.t(Key::SetAutoUpdate),
                        Some(sh.t(Key::SetAutoUpdateDetail)),
                        s.auto_update,
                        0.0,
                        true,
                        UiAction::SetAutoUpdate,
                    );
                }
            });
        }
    }

    /// "Weather location": the search box and its results, as one group.
    fn city_row(&mut self, ui: &mut Ui, w: &Weathers) {
        let tk = self.tk;
        let lang = self.lang;
        let margin = egui::Margin { left: 16, right: 16, top: 12, bottom: 14 };
        egui::Frame::new().inner_margin(margin).show(ui, |ui| {
            ui.set_width(ui.available_width());
            self.city_body(ui, w, tk, lang);
        });
    }

    fn city_body(&mut self, ui: &mut Ui, w: &Weathers, tk: theme::Tokens, lang: Lang) {
        widgets::wrapped(ui, fp_text::t(lang, fp_text::Key::CityTitle), 13.5, tk.ink());
        ui.add_space(3.0);
        widgets::wrapped(ui, fp_text::t(lang, fp_text::Key::CityDetail), 12.0, tk.secondary());
        ui.add_space(8.0);
        let needed = w.settings.match_weather && w.settings.city.is_none();
        if needed {
            // One warning line carries the whole message.
            widgets::wrapped(ui, fp_text::t(lang, fp_text::Key::CityNeeded), 12.5, lighten(theme::rgb(theme::WARNING)));
        } else {
            let current = match &w.settings.city {
                Some(c) => fp_text::fmt(lang, fp_text::Key::CityCurrent, &[&city_text(c)]),
                None => self.city_line(w),
            };
            widgets::label(ui, &current, 12.5, tk.ink75());
        }
        ui.add_space(10.0);
        let mut search = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            // The field is a pane of its own: faint fill, hairline, round ends.
            let v = ui.visuals_mut();
            v.extreme_bg_color = tk.ink_a(0.07);
            v.selection.stroke = egui::Stroke::new(1.5, tk.accent());
            for st in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
                st.corner_radius = egui::CornerRadius::same(15);
                st.bg_stroke = egui::Stroke::new(1.0, tk.hairline());
            }
            let edit = egui::TextEdit::singleline(&mut self.city.query)
                .hint_text(egui::RichText::new(fp_text::t(lang, fp_text::Key::CityPlaceholder)).color(tk.ink_a(0.45)))
                .text_color(tk.ink())
                .desired_width(260.0)
                .margin(egui::Margin::symmetric(14, 7));
            let r = ui.add(edit);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                search = true;
            }
            let can = !matches!(self.city.state, CityState::Searching(_));
            let label = if matches!(self.city.state, CityState::Searching(_)) {
                fp_text::t(lang, fp_text::Key::CitySearching)
            } else {
                fp_text::t(lang, fp_text::Key::CitySearch)
            };
            if widgets::small_primary(ui, &tk, label, can).clicked() {
                search = true;
            }
            if w.settings.city.is_some()
                && widgets::quiet_button(ui, &tk, fp_text::t(lang, fp_text::Key::CityClear), 30.0, true).clicked()
            {
                self.emit(UiAction::SetCity(None));
            }
        });
        if search && let Some(q) = self.city.begin() {
            self.emit(UiAction::SearchCity(q));
        }
        match self.city.state.clone() {
            CityState::Results(list) => {
                ui.add_space(10.0);
                let mut picked = None;
                for (i, c) in list.iter().enumerate() {
                    let g = ui.painter().layout_no_wrap(city_text(c), widgets::font(13.0), tk.link());
                    let width = ui.available_width().min(360.0);
                    let (rect, resp) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(rect, theme::R_ROW, tk.ink06());
                    } else if i > 0 {
                        ui.painter().hline(rect.x_range(), rect.top(), egui::Stroke::new(1.0, tk.hairline()));
                    }
                    ui.painter().galley(pos2(rect.left() + 10.0, rect.center().y - g.size().y / 2.0), g, tk.link());
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        picked = Some(i);
                    }
                }
                if let Some(i) = picked
                    && let Some(c) = self.city.pick(i)
                {
                    self.emit(UiAction::SetCity(Some(c)));
                }
            }
            CityState::NoMatch => {
                ui.add_space(8.0);
                widgets::label(ui, fp_text::t(lang, fp_text::Key::CityNone), 12.5, lighten(theme::rgb(theme::WARNING)));
            }
            CityState::Offline => {
                ui.add_space(8.0);
                widgets::wrapped(
                    ui,
                    fp_text::t(lang, fp_text::Key::CityOffline),
                    12.5,
                    lighten(theme::rgb(theme::ERROR_RED)),
                );
            }
            CityState::Searching(_) => ui.add_space(38.0),
            CityState::Idle => {}
        }
    }

    fn screens_pane(&mut self, ui: &mut Ui, w: &Weathers) {
        let rows = model::screen_rows(&w.settings, &self.host.displays);
        let n = rows.len();
        self.group(ui, |sh, ui| {
            for (i, r) in rows.into_iter().enumerate() {
                let mut main = false;
                let mut flip = None;
                let title = if r.name.is_empty() { fp_text::screen_number(sh.lang, i + 1) } else { r.name.clone() };
                sh.row(
                    ui,
                    &title,
                    None,
                    230.0,
                    i + 1 == n,
                    0.0,
                    |_, _| {},
                    |sh, ui| {
                        flip = widgets::switch(ui, &sh.tk, r.enabled, true, r.switch_enabled);
                        ui.add_space(12.0);
                        if r.is_main {
                            let g = ui.painter().layout_no_wrap(
                                sh.t(Key::ScreenMain).to_string(),
                                widgets::font(11.5),
                                Color32::WHITE,
                            );
                            let (rect, _) = ui.allocate_exact_size(vec2(g.size().x + 18.0, 22.0), Sense::hover());
                            ui.painter().rect_filled(rect, 11.0, sh.tk.accent());
                            widgets::bead(ui.painter(), rect, 11.0, 2.0, 0.7);
                            ui.painter().galley(rect.center() - g.size() / 2.0, g, Color32::WHITE);
                        } else if r.can_make_main
                            && widgets::quiet_button(ui, &sh.tk, sh.t(Key::ScreenMakeMain), 24.0, true).clicked()
                        {
                            main = true;
                        }
                    },
                );
                if let Some(on) = flip {
                    sh.emit(UiAction::SetScreen { id: r.id.clone(), on });
                }
                if main {
                    sh.emit(UiAction::SetMainScreen(r.id.clone()));
                }
            }
        });
    }

    fn about_pane(&mut self, ui: &mut Ui) {
        let tk = self.tk;
        let items = [
            (Key::AboutLocalTitle, Key::AboutLocalDetail),
            (Key::AboutNetTitle, Key::AboutNetDetail),
            (Key::AboutMatchTitle, Key::AboutMatchDetail),
        ];
        self.group(ui, |sh, ui| {
            for (n, (t, d)) in items.into_iter().enumerate() {
                let match_row = n == 2;
                sh.row_styled(
                    ui,
                    sh.t(t),
                    Some(sh.t(d)),
                    0.0,
                    match_row,
                    0.0,
                    true,
                    |sh, ui| {
                        if match_row {
                            ui.add_space(5.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                widgets::label(ui, sh.t(Key::AboutAttribution), 12.0, sh.tk.ink75());
                                if widgets::link_button(ui, sh.tk.link(), sh.t(Key::AboutSources), 12.0).clicked() {
                                    sh.emit(UiAction::OpenUrl(OPEN_METEO_URL.to_string()));
                                }
                            });
                        }
                    },
                    |_, _| {},
                );
            }
        });
        ui.add_space(2.0);
        let repo = self.host.issues_url.trim_end_matches("/issues").to_string();
        ui.horizontal(|ui| {
            ui.add_space(ROW_PAD);
            if widgets::link_button(ui, tk.link(), self.t(Key::AboutLicense), 13.0).clicked() {
                self.emit(UiAction::OpenUrl(repo));
            }
        });
    }

    fn help_pane(&mut self, ui: &mut Ui) {
        let url = self.host.issues_url.clone();
        let mut open = false;
        let mut quit = false;
        self.group(ui, |sh, ui| {
            // The link sits right under the title.
            sh.row(
                ui,
                sh.t(Key::HelpOpenIssues),
                None,
                0.0,
                true,
                0.0,
                |sh, ui| {
                    ui.add_space(4.0);
                    if widgets::link_button(ui, sh.tk.link(), &url, 12.5).clicked() {
                        open = true;
                    }
                },
                |_, _| {},
            );
        });
        if open {
            self.emit(UiAction::OpenUrl(url));
        }
        self.group(ui, |sh, ui| {
            sh.row(
                ui,
                sh.t(Key::SetQuit),
                Some(sh.t(Key::SetQuitDetail)),
                150.0,
                true,
                0.0,
                |_, _| {},
                |sh, ui| {
                    if widgets::quiet_button(ui, &sh.tk, sh.t(Key::SetQuitButton), 30.0, true).clicked() {
                        quit = true;
                    }
                },
            );
        });
        if quit {
            self.emit(UiAction::Quit);
        }
    }

    /// The language list under the picker pill.
    pub(crate) fn language_popup(&mut self, ctx: &egui::Context) {
        let Some(at) = self.lang_popup else { return };
        let tk = self.tk;
        let mut pick: Option<Lang> = None;
        let mut close = false;
        let area = egui::Area::new(egui::Id::unique("fp_langpopup"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::RIGHT_TOP)
            .fixed_pos(at)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(tk.menu())
                    .corner_radius(theme::R_PANEL)
                    .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(90) })
                    .inner_margin(6.0)
                    .show(ui, |ui| {
                        ui.set_width(200.0);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        for l in Lang::ALL {
                            let (rect, resp) = ui.allocate_exact_size(vec2(200.0, 28.0), Sense::click());
                            if resp.hovered() {
                                ui.painter().rect_filled(rect, theme::R_ROW, tk.accent());
                            }
                            let fg = if resp.hovered() { Color32::WHITE } else { tk.ink() };
                            let badge = pos2(rect.left() + 10.0 + 10.0, rect.center().y);
                            ui.painter().circle_filled(badge, 10.0, theme::rgb(art::lang_color(l)));
                            ui.painter().text(
                                badge,
                                egui::Align2::CENTER_CENTER,
                                l.code(),
                                widgets::font(9.0),
                                Color32::WHITE,
                            );
                            ui.painter().text(
                                pos2(rect.left() + 10.0 + 20.0 + 8.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                l.native_name(),
                                widgets::font(13.0),
                                fg,
                            );
                            if l == self.lang {
                                widgets::glyph(
                                    ui.painter(),
                                    Glyph::Check,
                                    pos2(rect.right() - 14.0, rect.center().y),
                                    11.0,
                                    fg,
                                );
                            }
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                pick = Some(l);
                            }
                        }
                    });
            });
        widgets::bead(&ctx.layer_painter(area.response.layer_id), area.response.rect, theme::R_PANEL, 4.0, 0.6);
        let outside = ctx.input(|i| i.pointer.any_pressed())
            && !ctx.input(|i| i.pointer.interact_pos()).is_some_and(|p| area.response.rect.contains(p));
        if pick.is_some() || outside || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            close = true;
        }
        if let Some(l) = pick
            && l != self.lang
        {
            // Choosing the current language does nothing.
            self.emit(UiAction::SetLanguage(l));
        }
        if close {
            self.lang_popup = None;
        }
    }
}

/// City label without a repeated admin region ("Tokyo, Tokyo, Japan").
fn city_text(c: &fp_core::settings::City) -> String {
    let mut c = c.clone();
    if c.admin == c.name {
        c.admin.clear();
    }
    city_label(&c)
}

/// Brighter amber for warning text on the dark gradient.
fn lighten(c: Color32) -> Color32 {
    let m = |v: u8| v.saturating_add((255 - v) / 3);
    Color32::from_rgb(m(c.r()), m(c.g()), m(c.b()))
}
