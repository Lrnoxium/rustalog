//! Ekrana çizilen her şey: tabela, raflar, liste ve çekmeceler.

use crate::app::{describe, system_name, Act, App, FeedKey, JobState, Tab};
use crate::github::Repo;
use crate::i18n::{ago, bytes, lang, long_number, short_number, t, Lang};
use crate::install::{main_program, End, Step};
use crate::shelves::SHELVES;
use crate::store::{Settings, Source};
use crate::tf;
use crate::theme::{body, palette, sign, strong, Palette};
use eframe::egui::{
    self, pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Frame, Id, Key, Layout, Margin, Painter,
    Popup, PopupCloseBehavior, Pos2, Rect, Response, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    UiBuilder, WidgetInfo,
};
use std::sync::Arc;

const ROW: f32 = 70.0;
pub const EDGE: f32 = 24.0;
/// Soldaki raf listesinin genişliği.
pub const SIDE: f32 = 208.0;
pub const AVATAR: f32 = 40.0;
const BUTTON: f32 = 114.0;
const TEXT_X: f32 = EDGE + AVATAR + 16.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Look {
    /// Kur
    Primary,
    /// Aç ve ikincil işler
    Outline,
    /// Güncelle: sarı fiyat etiketi
    Label,
    /// Basılabilir ama öne çıkmayan durum yazısı
    Quiet,
    /// Soldan sağa dolan düğme
    Progress(Option<f32>),
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        self.tick(&ctx);
        let p = palette(&ctx);
        let mut acts = Vec::new();

        egui::Panel::top("tabela")
            .exact_size(64.0)
            .frame(Frame::new().fill(p.sign))
            .show_separator_line(false)
            .show(ui, |ui| self.sign(ui, p, &mut acts));
        egui::Panel::left("raflar")
            .exact_size(SIDE)
            .resizable(false)
            .frame(Frame::new().fill(p.steel))
            .show_separator_line(false)
            .show(ui, |ui| self.side(ui, p, &mut acts));
        if self.tab != Tab::Home {
            egui::Panel::top("baslik")
                .exact_size(56.0)
                .frame(Frame::new().fill(p.ground))
                .show_separator_line(false)
                .show(ui, |ui| match self.tab {
                    Tab::Installed => self.installed_bar(ui, p, &mut acts),
                    _ => self.list_bar(ui, p),
                });
        }
        egui::CentralPanel::default().frame(Frame::new().fill(p.ground)).show(ui, |ui| match self.tab {
            Tab::Home => self.home_page(ui, p, &mut acts),
            Tab::List => self.shelf_list(ui, p, &mut acts),
            Tab::Installed => self.installed_list(ui, p, &mut acts),
        });
        self.toast(&ctx, p);

        for act in acts {
            self.perform(&ctx, act);
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        visuals.panel_fill.to_normalized_gamma_f32()
    }
}

impl App {
    // ------------------------------------------------------------ tabela

    fn sign(&mut self, ui: &mut Ui, p: Palette, acts: &mut Vec<Act>) {
        let r = ui.max_rect();
        let painter = ui.painter().clone();
        let y = r.center().y;

        nut(&painter, pos2(r.left() + EDGE + 14.0, y), 15.0, p.on_sign, p.sign);
        painter.text(
            pos2(r.left() + EDGE + 38.0, y - 1.0),
            Align2::LEFT_CENTER,
            "Rustalog",
            sign(29.0),
            p.on_sign,
        );

        let gear = Rect::from_center_size(pos2(r.right() - EDGE - 8.0, y), vec2(36.0, 36.0));
        let gear = ui.interact(gear, Id::unique("ayarlar"), Sense::click());
        gear.widget_info(|| WidgetInfo::labeled(Role::Button, true, t("Ayarlar", "Settings")));
        let color = if gear.hovered() || gear.has_focus() { p.on_sign } else { p.on_sign_dim };
        sliders(&painter, gear.rect.center(), color);
        self.settings_popup(&gear, p, acts);

        // Arama kutusu listeyle aynı hizada başlar.
        let left = r.left() + SIDE + EDGE;
        let width = (gear.rect.left() - 20.0 - left).clamp(120.0, 620.0);
        let field = Rect::from_min_size(pos2(left, y - 19.0), vec2(width, 38.0));
        painter.rect_filled(field, 5.0, p.ground);
        magnifier(&painter, pos2(field.left() + 20.0, y), p.dim);
        let id = Id::unique("arama");
        let edit = egui::TextEdit::singleline(&mut self.search)
            .id(id)
            .font(body(16.0))
            .text_color(p.ink)
            .frame(Frame::NONE)
            .margin(Margin::ZERO)
            .align(Align2::LEFT_CENTER)
            .hint_text(
                egui::RichText::new(t(
                    "Program ara ya da GitHub adresi yapıştır",
                    "Search programs or paste a GitHub link",
                ))
                .color(p.dim),
            );
        let inner = Rect::from_min_max(field.min + vec2(38.0, 4.0), field.max - vec2(36.0, 4.0));
        let resp = ui.put(inner, edit);
        if resp.has_focus() {
            painter.rect_stroke(field, 5.0, Stroke::new(2.0, p.label), StrokeKind::Outside);
        }
        let now = ui.input(|i| i.time);
        if resp.changed() {
            self.typed_at = Some(now);
        }
        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.search.trim().is_empty() {
            self.typed_at = Some(now - 10.0);
        }
        self.search_menu(&resp, id, p);
        // Arama kutusu seçili değilken yapıştırılan da aramaya gider.
        let pasted = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Paste(text) => {
                    text.lines().map(str::trim).find(|l| !l.is_empty()).map(str::to_owned)
                }
                _ => None,
            })
        });
        if let Some(text) = pasted.filter(|_| !resp.has_focus()) {
            self.search = text;
            self.typed_at = Some(now - 10.0);
        }
        if !self.search.is_empty() {
            let x = Rect::from_center_size(pos2(field.right() - 19.0, y), vec2(28.0, 28.0));
            let x = ui.interact(x, Id::unique("aramayi-temizle"), Sense::click());
            x.widget_info(|| WidgetInfo::labeled(Role::Button, true, t("Aramayı temizle", "Clear search")));
            cross(&painter, x.rect.center(), if x.hovered() { p.ink } else { p.dim });
            if x.clicked() {
                self.search.clear();
                self.typed_at = Some(now);
            }
        }
        let (find, escape) =
            ui.input(|i| (i.modifiers.command && i.key_pressed(Key::F), i.key_pressed(Key::Escape)));
        if find {
            ui.memory_mut(|m| m.request_focus(id));
        }
        if escape && !self.search.is_empty() && !Popup::is_any_open(ui.ctx()) {
            self.search.clear();
            self.typed_at = Some(now);
        }
    }

    /// Arama kutusunun sağ tık menüsü.
    fn search_menu(&mut self, field: &Response, id: Id, p: Palette) {
        let frame = Frame::new()
            .fill(p.ground)
            .stroke(Stroke::new(1.0, p.line))
            .corner_radius(6.0)
            .inner_margin(Margin::same(6));
        Popup::context_menu(field).frame(frame).width(150.0).show(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if menu_item(ui, p, t("Yapıştır", "Paste"), true) {
                self.search.clear();
                ui.memory_mut(|m| m.request_focus(id));
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                ui.close();
            }
            let filled = !self.search.is_empty();
            if menu_item(ui, p, t("Kopyala", "Copy"), filled) {
                ui.ctx().copy_text(self.search.clone());
                ui.close();
            }
            if menu_item(ui, p, t("Temizle", "Clear"), filled) {
                self.search.clear();
                self.typed_at = Some(ui.input(|i| i.time));
                ui.close();
            }
        });
    }

    fn settings_popup(&self, gear: &Response, p: Palette, acts: &mut Vec<Act>) {
        Popup::from_toggle_button_response(gear)
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .frame(
                Frame::new()
                    .fill(p.ground)
                    .stroke(Stroke::new(1.0, p.line))
                    .corner_radius(6.0)
                    .inner_margin(Margin::same(18)),
            )
            .width(440.0)
            .show(|ui| {
                ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                let mut s: Settings = self.settings.clone();
                let choose = |ui: &mut Ui, title: &str, value: &mut String, options: &[(&str, &str)]| {
                    ui.label(egui::RichText::new(title).font(strong(15.0)));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for (v, label) in options {
                            let look = if value == v { Look::Primary } else { Look::Outline };
                            if small_button(ui, p, label, look).clicked() {
                                *value = (*v).to_owned();
                            }
                        }
                    });
                    ui.add_space(8.0);
                };
                // Hiç seçilmediyse o an geçerli olan (İngilizce) seçili görünür.
                let mut code = lang().code().to_owned();
                choose(ui, t("Dil", "Language"), &mut code, &Lang::ALL.map(|(_, code, name)| (code, name)));
                if code != lang().code() {
                    s.lang = code;
                }
                choose(
                    ui,
                    t("Görünüm", "Appearance"),
                    &mut s.theme,
                    &[("", t("Sistem", "System")), ("light", t("Açık", "Light")), ("dark", t("Koyu", "Dark"))],
                );
                if crate::platform::PATH_IS_AUTOMATIC {
                    ui.checkbox(
                        &mut s.add_to_path,
                        t("Kurulan komutlar her terminalde çalışsın", "Installed commands work in every terminal"),
                    );
                    ui.add_space(8.0);
                }
                if small_button(ui, p, t("Kurulum klasörünü aç", "Open the install folder"), Look::Outline).clicked() {
                    acts.push(Act::Folder(self.home.0.clone()));
                }
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(tf!(
                        "Rustalog {}. Paketler doğrudan geliştiricilerin GitHub sayfalarından gelir; Rustalog içeriklerini denetlemez.",
                        "Rustalog {}. Packages come straight from the developers' GitHub pages; Rustalog doesn't review them.",
                        env!("CARGO_PKG_VERSION")
                    ))
                    .font(body(14.0))
                    .color(p.dim),
                );
                if s.lang != self.settings.lang
                    || s.theme != self.settings.theme
                    || s.add_to_path != self.settings.add_to_path
                {
                    acts.push(Act::Settings(s));
                }
            });
    }

    // ------------------------------------------------------------ başlık şeridi

    fn list_bar(&self, ui: &Ui, p: Palette) {
        let r = ui.max_rect();
        let total = self.feeds.get(&self.key).and_then(|f| f.total);
        let (title, count) = match &self.key {
            FeedKey::Search(q) => (
                tf!("“{}” için sonuçlar", "Results for “{}”", q),
                total.map(|n| match n {
                    1 => t("1 sonuç", "1 result").to_owned(),
                    n => tf!("{} sonuç", "{} results", long_number(n)),
                }),
            ),
            FeedKey::Shelf(i) => (
                SHELVES[*i].title().to_owned(),
                total.map(|n| match n {
                    1 => t("1 proje", "1 project").to_owned(),
                    n => tf!("{} proje", "{} projects", long_number(n)),
                }),
            ),
        };
        let painter = ui.painter();
        let mut right = r.right() - EDGE;
        if let Some(count) = count {
            let at = pos2(right, r.center().y);
            right = painter.text(at, Align2::RIGHT_CENTER, count, body(14.0), p.dim).left() - 16.0;
        }
        let mut job = egui::text::LayoutJob::simple_singleline(title, strong(21.0), p.ink);
        job.wrap = egui::text::TextWrapping::truncate_at_width(right - r.left() - EDGE);
        let galley = painter.layout_job(job);
        painter.galley(pos2(r.left() + EDGE, r.center().y - galley.size().y / 2.0), galley, p.ink);
        painter.hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, p.line));
    }

    /// Ekranın altında kısa süre duran bilgi.
    fn toast(&self, ctx: &egui::Context, p: Palette) {
        let Some((text, _)) = &self.toast else { return };
        egui::Area::new(Id::unique("bilgi"))
            .anchor(Align2::CENTER_BOTTOM, vec2(SIDE / 2.0, -24.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                Frame::new().fill(p.ink).corner_radius(5.0).inner_margin(Margin::symmetric(16, 10)).show(
                    ui,
                    |ui| {
                        ui.set_max_width(520.0);
                        ui.label(egui::RichText::new(text).font(body(15.0)).color(p.ground));
                    },
                );
            });
    }

    fn installed_bar(&mut self, ui: &mut Ui, p: Palette, acts: &mut Vec<Act>) {
        let r = ui.max_rect();
        let size: u64 = self.installed.values().map(|a| a.bytes).sum();
        let text = match self.installed.len() {
            0 => t("Kurulu program yok", "Nothing installed").to_owned(),
            1 => tf!("1 program, {}", "1 program, {}", bytes(size)),
            n => tf!("{} program, {}", "{} programs, {}", n, bytes(size)),
        };
        ui.painter().text(
            pos2(r.left() + EDGE, r.center().y),
            Align2::LEFT_CENTER,
            text,
            strong(21.0),
            p.ink,
        );
        ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0, p.line));
        if self.installed.is_empty() {
            return;
        }
        let running = |n: &String| matches!(self.jobs.get(n).map(|j| &j.state), Some(JobState::Running(_)));
        let waiting = self.updates.keys().filter(|n| !running(n)).count();
        let (label, look, act) = if waiting > 0 {
            (tf!("Tümünü güncelle ({})", "Update all ({})", waiting), Look::Label, Some(Act::UpdateAll))
        } else if self.checking {
            (t("Denetleniyor", "Checking").to_owned(), Look::Quiet, None)
        } else {
            (
                t("Güncellemeleri denetle", "Check for updates").to_owned(),
                Look::Outline,
                Some(Act::CheckUpdates),
            )
        };
        let width = ui.painter().layout_no_wrap(label.clone(), strong(15.0), p.ink).size().x + 28.0;
        let rect =
            Rect::from_min_size(pos2(r.right() - EDGE - width, r.center().y - 16.0), vec2(width, 32.0));
        if button(ui, rect, Id::unique("guncelle"), &label, look, p, act.is_some()).clicked() {
            acts.extend(act);
        }
    }

    // ------------------------------------------------------------ listeler

    fn shelf_list(&mut self, ui: &mut Ui, p: Palette, acts: &mut Vec<Act>) {
        let Some(feed) = self.feeds.get(&self.key) else { return };
        let repos = feed.repos.clone();
        let (loading, error, done) = (feed.loading, feed.error.clone(), feed.done);
        if repos.is_empty() {
            if let Some(e) = error {
                let again = feed.retry_at.map(|at| (at - ui.input(|i| i.time)).max(0.0).ceil() as u64);
                match again {
                    Some(s) => {
                        let hint = tf!(
                            "{} saniye sonra kendiliğinden yeniden denenecek.",
                            "Trying again by itself in {} seconds.",
                            s
                        );
                        message(ui, p, &first_sentence(&e.to_string()), &hint, None);
                    }
                    None => {
                        if message(ui, p, &e.to_string(), "", Some(t("Yeniden dene", "Try again"))) {
                            acts.push(Act::Retry);
                        }
                    }
                }
            } else if done {
                let title = match &self.key {
                    FeedKey::Search(q) => tf!(
                        "“{}” için Rust ile yazılmış bir proje bulunamadı.",
                        "No Rust project found for “{}”.",
                        q
                    ),
                    FeedKey::Shelf(_) => t("Bu raf şu an boş.", "This shelf is empty right now.").to_owned(),
                };
                let hint = t("Daha kısa ya da İngilizce bir kelime dene.", "Try a shorter word.");
                message(ui, p, &title, hint, None);
            } else {
                placeholders(ui, p);
            }
            return;
        }
        let salt = match &self.key {
            FeedKey::Shelf(i) => Id::unique(("raf", i)),
            FeedKey::Search(q) => Id::unique(("arama-sonucu", q)),
        };
        let waiting = feed.retry_at.is_some();
        let mut retry = false;
        let near_end = self.list(ui, p, salt, &repos, acts, |ui, rect| {
            // Listenin sonu: yükleniyor, hata ya da hiçbir şey.
            if let Some(e) = &error {
                let text = e.to_string();
                let text = ui.painter().text(
                    pos2(rect.left() + EDGE, rect.center().y),
                    Align2::LEFT_CENTER,
                    text,
                    body(15.0),
                    p.dim,
                );
                if !waiting {
                    let b = Rect::from_min_size(
                        pos2(text.right() + 16.0, rect.center().y - 17.0),
                        vec2(BUTTON, 34.0),
                    );
                    let label = t("Yeniden dene", "Try again");
                    retry =
                        button(ui, b, Id::unique("devamini-dene"), label, Look::Outline, p, true).clicked();
                }
            } else if loading {
                let text = t("Devamı yükleniyor", "Loading more");
                ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, body(14.0), p.dim);
            }
        });
        if retry {
            acts.push(Act::Retry);
        }
        if near_end {
            let (ctx, key) = (ui.ctx().clone(), self.key.clone());
            self.load_more(&ctx, &key);
        }
    }

    fn installed_list(&mut self, ui: &mut Ui, p: Palette, acts: &mut Vec<Act>) {
        if self.installed.is_empty() {
            let title = t("Henüz bir şey kurmadın.", "You haven't installed anything yet.");
            let hint = t("Kurduğun programlar burada durur.", "Programs you install show up here.");
            if message(ui, p, title, hint, Some(t("Programlara göz at", "Browse programs"))) {
                acts.push(Act::Show(Tab::Home));
            }
            return;
        }
        let mut repos: Vec<Arc<Repo>> = self.installed.values().map(|a| Arc::new(a.repo.clone())).collect();
        repos.sort_by_key(|r| (!self.updates.contains_key(&r.full_name), r.name.to_lowercase()));
        self.list(ui, p, Id::unique("kurulu-liste"), &repos, acts, |_, _| {});
    }

    /// Yalnızca görünen satırları çizer. Sona yaklaşıldıysa `true` döner.
    fn list(
        &mut self,
        ui: &mut Ui,
        p: Palette,
        salt: Id,
        repos: &[Arc<Repo>],
        acts: &mut Vec<Act>,
        footer: impl FnOnce(&mut Ui, Rect),
    ) -> bool {
        let ctx = ui.ctx().clone();
        // Çekmecelerin o anki yükseklikleri.
        let mut heights: Vec<(String, f32, f32)> = Vec::new();
        let open = self.open.clone();
        self.drawers.retain(|name, full| {
            let opening = open.as_deref() == Some(name);
            let k = ctx.animate_bool_with_time_and_easing(
                Id::unique(("cekmece", name)),
                opening && *full > 0.0,
                0.16,
                egui::emath::easing::cubic_out,
            );
            heights.push((name.clone(), *full * k, k));
            opening || k > 0.0
        });

        let mut near_end = false;
        ScrollArea::vertical().id_salt(salt).auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let extra: f32 =
                repos.iter().filter_map(|r| heights.iter().find(|h| h.0 == r.full_name)).map(|h| h.1).sum();
            let total = repos.len() as f32 * ROW + extra + 56.0;
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), total), Sense::hover());
            let clip = ui.clip_rect();
            // Ana sayfadan gelindiyse istenen satırı ortaya al.
            if let Some(i) = self.reveal.take().and_then(|n| repos.iter().position(|r| r.full_name == n)) {
                let top = area.top() + i as f32 * ROW;
                let row = Rect::from_min_size(pos2(area.left(), top), vec2(area.width(), ROW + 160.0));
                ui.scroll_to_rect_animation(row, Some(Align::Center), egui::style::ScrollAnimation::none());
            }
            let mut y = area.top();
            for repo in repos {
                let drawer = heights.iter().find(|h| h.0 == repo.full_name);
                let height = ROW + drawer.map_or(0.0, |d| d.1);
                if y > clip.bottom() {
                    break;
                }
                if y + height >= clip.top() || (drawer.is_some() && height == ROW) {
                    let row = Rect::from_min_size(pos2(area.left(), y), vec2(area.width(), ROW));
                    self.row(ui, p, row, repo, acts);
                    if let Some((_, h, k)) = drawer {
                        let rect = Rect::from_min_size(row.left_bottom(), vec2(area.width(), *h));
                        self.drawer(ui, p, rect, repo, acts);
                        // Açılan çekmece ekranın altında kalıyorsa görünür yere kaydır.
                        if *k > 0.0 && *k < 1.0 && open.as_deref() == Some(repo.full_name.as_str()) {
                            ui.scroll_to_rect(row.union(rect), None);
                        }
                    }
                    ui.painter().hline(area.x_range(), y + height - 0.5, Stroke::new(1.0, p.line));
                }
                y += height;
            }
            footer(
                ui,
                Rect::from_min_size(pos2(area.left(), area.bottom() - 56.0), vec2(area.width(), 56.0)),
            );
            near_end = area.bottom() - clip.bottom() < 1400.0;
        });
        near_end
    }

    // ------------------------------------------------------------ satır

    fn row(&mut self, ui: &mut Ui, p: Palette, rect: Rect, repo: &Arc<Repo>, acts: &mut Vec<Act>) {
        let name = &repo.full_name;
        let resp = ui.interact(rect, Id::unique(("satir", name)), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        let open = self.open.as_deref() == Some(name);
        if resp.hovered() || open {
            ui.painter().rect_filled(rect, 0.0, p.hover);
        }
        if resp.clicked() {
            acts.push(Act::Toggle(name.clone()));
        }
        let painter = ui.painter().clone();
        let y = rect.center().y;

        // Çekmecenin önüne yapıştırılmış örnek parça: sahibin resmi.
        let pic = Rect::from_min_size(pos2(rect.left() + EDGE, y - AVATAR / 2.0), vec2(AVATAR, AVATAR));
        self.avatar(ui, p, pic, repo, 21.0);

        // Düğme sağda hep aynı yerde.
        let b = Rect::from_min_size(pos2(rect.right() - EDGE - BUTTON, y - 17.0), vec2(BUTTON, 34.0));
        let (mut label, look, act, enabled) = self.button_for(repo);
        let id = Id::unique(("dugme", name));
        if matches!(look, Look::Progress(_)) && enabled && ui.rect_contains_pointer(b) {
            label = t("Vazgeç", "Cancel").to_owned();
        }
        if button(ui, b, id, &label, look, p, enabled).clicked() {
            acts.push(act);
        }

        // Yıldız sayısı.
        let stars_right = b.left() - 22.0;
        let galley = painter.layout_no_wrap(short_number(repo.stars), body(15.0), p.dim);
        let sx = stars_right - galley.size().x;
        painter.galley(pos2(sx, y - galley.size().y / 2.0), galley, p.dim);
        star(&painter, pos2(sx - 11.0, y), 6.0, p.dim);

        // Ad, sahip ve ikinci satır.
        let left = rect.left() + TEXT_X;
        let width = text_width(rect);
        let mut job = egui::text::LayoutJob {
            wrap: egui::text::TextWrapping::truncate_at_width(width),
            ..Default::default()
        };
        job.append(&repo.name, 0.0, egui::TextFormat::simple(strong(18.0), p.ink));
        job.append(&repo.owner, 8.0, egui::TextFormat::simple(body(14.0), p.dim));
        let galley = painter.layout_job(job);
        painter.galley(pos2(left, y - 25.0), galley, p.ink);

        let (text, color) = self.second_line(repo, p);
        let mut job = egui::text::LayoutJob::simple_singleline(text, body(15.0), color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(width);
        let galley = painter.layout_job(job);
        painter.galley(pos2(left, y + 2.0), galley, color);

        focus_ring(&painter, &resp, rect.shrink(3.0), p.blue);
    }

    /// (yazı, görünüm, basınca ne olacağı, basılabilir mi)
    pub fn button_for(&self, repo: &Arc<Repo>) -> (String, Look, Act, bool) {
        let name = repo.full_name.clone();
        let say = |tr, en| t(tr, en).to_owned();
        match self.jobs.get(&name).map(|j| &j.state) {
            Some(JobState::Running(step)) => {
                let (short, _, part) = describe(step);
                (short, Look::Progress(part), Act::Cancel(name), *step != Step::Setup)
            }
            Some(JobState::Ended(end)) => match end {
                End::Library => (say("Kütüphane", "Library"), Look::Quiet, Act::Toggle(name), true),
                End::NoPackage => (say("Paket yok", "No package"), Look::Quiet, Act::Toggle(name), true),
                End::NeedToolchain { .. } | End::Choose(_) => {
                    (say("Seç", "Choose"), Look::Outline, Act::Toggle(name), true)
                }
                _ => (say("Yeniden dene", "Try again"), Look::Outline, Act::Install(repo.clone()), true),
            },
            None => match self.installed.get(&name) {
                Some(_) if self.updates.contains_key(&name) => {
                    (say("Güncelle", "Update"), Look::Label, Act::Install(repo.clone()), true)
                }
                Some(app) if main_program(app).is_none() => {
                    (say("Kurulu", "Installed"), Look::Quiet, Act::Toggle(name), true)
                }
                Some(_) => (say("Aç", "Open"), Look::Outline, Act::Open(name), true),
                None => (say("Kur", "Install"), Look::Primary, Act::Install(repo.clone()), true),
            },
        }
    }

    pub fn second_line(&self, repo: &Repo, p: Palette) -> (String, Color32) {
        let name = &repo.full_name;
        match self.jobs.get(name).map(|j| &j.state) {
            Some(JobState::Running(step)) => return (describe(step).1, p.blue),
            Some(JobState::Ended(end)) => {
                let text = match end {
                    End::Failed { message, .. } => return (message.clone(), p.error),
                    End::Library => {
                        t("Kütüphane, kurulacak bir programı yok", "A library, no program to install")
                    }
                    End::NoPackage => {
                        t("Kurulabilecek bir program bulunamadı", "No installable program found")
                    }
                    End::NeedToolchain { .. } => {
                        t("Hazır paket yok, kaynaktan derlenebilir", "No package, can be built from source")
                    }
                    End::Choose(_) => t("Birden çok program var, birini seç", "Several programs, pick one"),
                    End::Done(_) | End::Cancelled => "",
                };
                if !text.is_empty() {
                    return (text.to_owned(), p.blue);
                }
            }
            None => {}
        }
        if let Some(app) = self.installed.get(name) {
            if let Some(new) = self.updates.get(name) {
                return (
                    tf!(
                        "Yeni sürüm {} çıktı, kurulu olan {}",
                        "Version {} is out, you have {}",
                        new,
                        app.tag
                    ),
                    p.blue,
                );
            }
            if self.tab == Tab::Installed {
                let version = match app.source {
                    Source::Cargo => t("Kaynaktan derlendi", "Built from source"),
                    _ => &app.tag,
                };
                let text = if app.bytes > 0 {
                    format!("{version}, {}", bytes(app.bytes))
                } else {
                    version.to_owned()
                };
                return (text, p.dim);
            }
            if self.fresh.contains(name) {
                let text = match app.commands.first() {
                    Some(c) => tf!(
                        "Kuruldu. Terminalde “{}” yazarak çalıştırabilirsin.",
                        "Installed. Type “{}” in a terminal to run it.",
                        c
                    ),
                    None => t("Kuruldu.", "Installed.").to_owned(),
                };
                return (text, p.blue);
            }
        }
        if repo.description.is_empty() {
            (t("Açıklama yazılmamış", "No description").to_owned(), p.dim)
        } else {
            (repo.description.clone(), p.dim)
        }
    }

    // ------------------------------------------------------------ çekmece

    fn drawer(&mut self, ui: &mut Ui, p: Palette, rect: Rect, repo: &Arc<Repo>, acts: &mut Vec<Act>) {
        let visible = rect.intersect(ui.clip_rect());
        ui.painter().rect_filled(rect, 0.0, p.steel);
        let inside = Rect::from_min_max(
            pos2(rect.left() + TEXT_X, rect.top() + 16.0),
            pos2((rect.right() - EDGE).min(rect.left() + TEXT_X + 720.0), rect.top() + 4000.0),
        );
        let mut child = ui.new_child(
            UiBuilder::new()
                .id_salt(("cekmece-ici", &repo.full_name))
                .max_rect(inside)
                .layout(Layout::top_down(Align::Min)),
        );
        child.set_clip_rect(visible);
        child.spacing_mut().item_spacing = vec2(8.0, 10.0);
        let in_row = self.second_line(repo, p).0 == repo.description
            && ui.painter().layout_no_wrap(repo.description.clone(), body(15.0), p.ink).size().x
                <= text_width(rect);
        self.drawer_content(&mut child, p, repo, in_row, acts);
        let height = child.min_rect().height() + 34.0;
        if let Some(h) = self.drawers.get_mut(&repo.full_name) {
            if (*h - height).abs() > 0.5 {
                *h = height;
                ui.ctx().request_repaint();
            }
        }
    }

    fn drawer_content(&self, ui: &mut Ui, p: Palette, repo: &Arc<Repo>, in_row: bool, acts: &mut Vec<Act>) {
        let name = &repo.full_name;
        let app = self.installed.get(name);
        let say = |ui: &mut Ui, text: &str| ui.label(egui::RichText::new(text).font(body(16.0)).color(p.ink));

        if let Some((_, text)) = self.note.as_ref().filter(|(n, _)| n == name) {
            ui.label(egui::RichText::new(text).font(body(16.0)).color(p.error));
        }

        // Kullanıcının bilmesi ya da karar vermesi gereken durum en üstte.
        if self.warned.as_deref() == Some(name) && !self.jobs.contains_key(name) && app.is_none() {
            let why = if repo.stars < 50 {
                tf!(
                    "Bu projeyi henüz çok az kişi yıldızlamış ({}).",
                    "Very few people have starred this project so far ({}).",
                    repo.stars
                )
            } else {
                tf!(
                    "Bu depo çok yeni: {} açılmış.",
                    "This repository is very new: created {}.",
                    ago(&repo.created_at)
                )
            };
            say(
                ui,
                &format!(
                    "{why} {}",
                    t(
                        "Rustalog paketlerin içini denetlemez, geliştiriciye güveniyorsan kur.",
                        "Rustalog doesn't review packages, so install it only if you trust the developer."
                    )
                ),
            );
            ui.horizontal(|ui| {
                if small_button(ui, p, t("Yine de kur", "Install anyway"), Look::Primary).clicked() {
                    acts.push(Act::Trust(repo.clone()));
                }
                if small_button(ui, p, t("GitHub'da incele", "Look on GitHub"), Look::Outline).clicked() {
                    acts.push(Act::Browse(repo.url.clone()));
                }
            });
            return;
        }
        if let Some(JobState::Ended(end)) = self.jobs.get(name).map(|j| &j.state) {
            match end {
                End::Library => {
                    say(
                        ui,
                        t(
                            "Bu depo bir kütüphane: başka Rust projelerinin içinde kullanılmak için yazılmış, kurulacak bir programı yok.",
                            "This repository is a library: it's meant to be used inside other Rust projects and has no program to install.",
                        ),
                    );
                }
                End::NoPackage => {
                    say(
                        ui,
                        &tf!(
                            "Bu depoda {} için hazır paket de derlenebilecek bir program da bulunamadı.",
                            "This repository has neither a {} package nor a program that can be built.",
                            system_name()
                        ),
                    );
                }
                End::NeedToolchain { linker_missing } => {
                    say(
                        ui,
                        if *linker_missing {
                            t(
                                "Bilgisayarındaki Rust, derlemek için Visual Studio araçlarını istiyor. Rustalog bunları gerektirmeyen kendi Rust araçlarını indirebilir (birkaç yüz MB, yalnızca Rustalog'un klasörüne).",
                                "The Rust on this computer needs the Visual Studio build tools. Rustalog can download its own Rust tools that don't (a few hundred MB, only into Rustalog's folder).",
                            )
                        } else {
                            t(
                                "Geliştirici hazır paket yayımlamamış. Rustalog programı kaynak kodundan derleyebilir; bunun için Rust araçları bir kez indirilir (birkaç yüz MB, yalnızca Rustalog'un klasörüne).",
                                "The developer hasn't published a package. Rustalog can build it from source; that needs a one-time download of the Rust tools (a few hundred MB, only into Rustalog's folder).",
                            )
                        },
                    );
                    if small_button(
                        ui,
                        p,
                        t("Araçları indir ve derle", "Download the tools and build"),
                        Look::Primary,
                    )
                    .clicked()
                    {
                        acts.push(Act::Build { repo: repo.clone(), package: None, toolchain_ok: true });
                    }
                }
                End::Choose(list) => {
                    say(
                        ui,
                        t(
                            "Bu depoda birden çok program var. Hangisi kurulsun?",
                            "This repository has several programs. Which one do you want?",
                        ),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for package in list.iter().take(24) {
                            if small_button(ui, p, package, Look::Outline).clicked() {
                                acts.push(Act::Build {
                                    repo: repo.clone(),
                                    package: Some(package.clone()),
                                    toolchain_ok: false,
                                });
                            }
                        }
                    });
                }
                End::Failed { message, log } => {
                    ui.label(egui::RichText::new(message).font(body(16.0)).color(p.error));
                    if let Some(log) = log {
                        if small_button(ui, p, t("Hata kaydını aç", "Open the error log"), Look::Outline)
                            .clicked()
                        {
                            acts.push(Act::Folder(log.clone()));
                        }
                    }
                }
                End::Done(_) | End::Cancelled => {}
            }
            ui.add_space(2.0);
        }

        // Açıklama satırda zaten tam okunuyorsa burada yinelenmez.
        if !repo.description.is_empty() && !in_row {
            say(ui, &repo.description);
        }

        if let Some(app) = app.filter(|a| !a.commands.is_empty()) {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    egui::RichText::new(t("Terminal komutu", "Terminal command"))
                        .font(body(15.0))
                        .color(p.dim),
                );
                for c in &app.commands {
                    Frame::new()
                        .fill(p.ground)
                        .corner_radius(4.0)
                        .inner_margin(Margin::symmetric(8, 2))
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(c).font(FontId::monospace(14.0)).color(p.ink),
                                )
                                .selectable(true),
                            );
                        });
                }
            });
            if !crate::platform::PATH_IS_AUTOMATIC && !on_path(&self.home.bin()) {
                let text = tf!(
                    "Komutların her terminalde çalışması için {} klasörünü PATH'e ekle.",
                    "Add {} to your PATH so the commands work in every terminal.",
                    self.home.bin().display()
                );
                ui.label(egui::RichText::new(text).font(body(14.0)).color(p.dim));
            }
        }

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let mut fact = |label: &str, value: &str| {
                if value.is_empty() {
                    return;
                }
                ui.label(egui::RichText::new(label).font(body(15.0)).color(p.dim));
                ui.label(egui::RichText::new(value).font(strong(15.0)).color(p.ink));
                ui.add_space(16.0);
            };
            if let Some(app) = app {
                fact(t("Sürüm", "Version"), &app.tag);
                if app.bytes > 0 {
                    fact(t("Boyut", "Size"), &bytes(app.bytes));
                }
            }
            fact(t("Yıldız", "Stars"), &long_number(repo.stars));
            fact(t("Son değişiklik", "Last change"), &ago(&repo.pushed_at));
            let license = match repo.license.as_deref() {
                None => t("belirtilmemiş", "not stated"),
                // GitHub lisans dosyasını bilinen bir lisansla eşleştirememiş.
                Some("NOASSERTION") => t("özel", "custom"),
                Some(id) => id,
            };
            fact(t("Lisans", "License"), license);
        });

        ui.horizontal(|ui| {
            if small_button(ui, p, t("GitHub sayfası", "GitHub page"), Look::Outline).clicked() {
                acts.push(Act::Browse(repo.url.clone()));
            }
            let Some(app) = app else { return };
            let busy = matches!(self.jobs.get(name).map(|j| &j.state), Some(JobState::Running(_)));
            if app.source == Source::Setup {
                if small_button(ui, p, t("Windows'tan kaldır", "Uninstall in Windows"), Look::Outline)
                    .clicked()
                {
                    acts.push(Act::SystemUninstall);
                }
                if small_button(ui, p, t("Listeden çıkar", "Remove from list"), Look::Outline).clicked() {
                    acts.push(Act::Forget(name.clone()));
                }
                return;
            }
            if small_button(ui, p, t("Klasörü aç", "Open folder"), Look::Outline).clicked() {
                acts.push(Act::Folder(self.home.app_dir(name)));
            }
            if app.source == Source::Cargo
                && !busy
                && small_button(ui, p, t("Yeniden derle", "Rebuild"), Look::Outline).clicked()
            {
                acts.push(Act::Install(repo.clone()));
            }
            if !busy && small_button(ui, p, t("Kaldır", "Uninstall"), Look::Outline).clicked() {
                acts.push(Act::Remove(name.clone()));
            }
        });
    }
}

/// Satırda ad ve açıklamaya kalan yer.
fn text_width(row: Rect) -> f32 {
    (row.width() - TEXT_X - EDGE - BUTTON - 22.0 - 84.0).max(60.0)
}

fn on_path(dir: &std::path::Path) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d == dir))
}

/// Kota hatasındaki sabit süreyi atar; geri sayım ayrı satırda gösterilir.
fn first_sentence(text: &str) -> String {
    text.split_inclusive(". ").next().unwrap_or(text).trim_end().to_owned()
}

// ---------------------------------------------------------------- parçalar

pub fn button(ui: &Ui, rect: Rect, id: Id, label: &str, look: Look, p: Palette, enabled: bool) -> Response {
    let resp = ui.interact(rect, id, if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, label));
    let hot = enabled && (resp.hovered() || resp.has_focus());
    let painter = ui.painter();
    let radius = CornerRadius::same(5);
    let color = match look {
        Look::Primary => {
            painter.rect_filled(rect, radius, if hot { p.enamel_hover } else { p.enamel });
            p.on_enamel
        }
        Look::Outline => {
            painter.rect(
                rect,
                radius,
                if hot { p.hover } else { p.ground },
                Stroke::new(1.5, p.blue),
                StrokeKind::Inside,
            );
            p.blue
        }
        Look::Label => {
            painter.rect_filled(rect, radius, if hot { p.label.gamma_multiply(0.85) } else { p.label });
            p.on_label
        }
        Look::Quiet => p.dim,
        Look::Progress(part) => {
            painter.rect_filled(rect, radius, p.steel);
            let fill = match part {
                Some(f) => Rect::from_min_size(rect.min, vec2(rect.width() * f, rect.height())),
                None => {
                    // Süre belli değilse ince bir parça gidip gelir.
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
                    let k = (ui.input(|i| i.time) * 0.9).rem_euclid(2.0) as f32;
                    let k = if k > 1.0 { 2.0 - k } else { k };
                    let w = rect.width() * 0.3;
                    Rect::from_min_size(
                        pos2(rect.left() + (rect.width() - w) * k, rect.bottom() - 3.0),
                        vec2(w, 3.0),
                    )
                }
            };
            let clip = painter.with_clip_rect(fill.intersect(ui.clip_rect()));
            clip.rect_filled(rect, radius, p.blue.gamma_multiply(if part.is_some() { 0.28 } else { 1.0 }));
            painter.rect_stroke(rect, radius, Stroke::new(1.0, p.line), StrokeKind::Inside);
            p.ink
        }
    };
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(), strong(15.0), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 8.0);
    let galley = painter.layout_job(job);
    painter.galley(Align2::CENTER_CENTER.align_size_within_rect(galley.size(), rect).min, galley, color);
    focus_ring(painter, &resp, rect.expand(2.0), p.blue);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp
    }
}

pub fn small_button(ui: &mut Ui, p: Palette, label: &str, look: Look) -> Response {
    let width = ui.painter().layout_no_wrap(label.to_owned(), strong(15.0), p.ink).size().x + 28.0;
    let (id, rect) = ui.allocate_space(vec2(width, 34.0));
    button(ui, rect, id, label, look, p, true)
}

fn menu_item(ui: &mut Ui, p: Palette, label: &str, enabled: bool) -> bool {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), sense);
    resp.widget_info(|| WidgetInfo::labeled(Role::MenuItem, enabled, label));
    if enabled && (resp.hovered() || resp.has_focus()) {
        ui.painter().rect_filled(rect, 4.0, p.steel);
    }
    let color = if enabled { p.ink } else { p.dim.gamma_multiply(0.6) };
    let at = pos2(rect.left() + 10.0, rect.center().y);
    ui.painter().text(at, Align2::LEFT_CENTER, label, body(15.0), color);
    resp.clicked()
}

/// Boş liste ya da hata: ne oldu, ne yapılabilir.
fn message(ui: &mut Ui, p: Palette, title: &str, hint: &str, action: Option<&str>) -> bool {
    let r = ui.max_rect();
    let width = (r.width() - 2.0 * EDGE).min(520.0);
    let mut y = r.top() + r.height() * 0.3;
    let center = r.center().x;
    let mut line = |text: &str, font: FontId, color: Color32| {
        let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, width);
        job.halign = Align::Center;
        let galley = ui.painter().layout_job(job);
        let h = galley.size().y;
        ui.painter().galley(pos2(center, y), galley, color);
        y += h + 8.0;
    };
    line(title, strong(20.0), p.ink);
    if !hint.is_empty() {
        line(hint, body(16.0), p.dim);
    }
    let Some(label) = action else { return false };
    let w = ui.painter().layout_no_wrap(label.to_owned(), strong(15.0), p.ink).size().x + 36.0;
    let rect = Rect::from_min_size(pos2(center - w / 2.0, y + 10.0), vec2(w, 38.0));
    button(ui, rect, Id::unique("ileti-dugmesi"), label, Look::Primary, p, true).clicked()
}

/// İlk sayfa gelene kadar satırların yeri.
fn placeholders(ui: &Ui, p: Palette) {
    let r = ui.max_rect();
    let painter = ui.painter();
    for i in 0..((r.height() / ROW) as usize + 1) {
        let top = r.top() + i as f32 * ROW;
        let y = top + ROW / 2.0;
        painter.rect_filled(
            Rect::from_min_size(pos2(r.left() + EDGE, y - AVATAR / 2.0), vec2(AVATAR, AVATAR)),
            5.0,
            p.steel,
        );
        let w = [150.0, 90.0, 120.0, 110.0][i % 4];
        painter.rect_filled(
            Rect::from_min_size(pos2(r.left() + TEXT_X, y - 18.0), vec2(w, 13.0)),
            3.0,
            p.steel,
        );
        let w = [420.0, 360.0, 480.0, 300.0][i % 4];
        painter.rect_filled(
            Rect::from_min_size(pos2(r.left() + TEXT_X, y + 6.0), vec2(w, 10.0)),
            3.0,
            p.steel,
        );
        painter.hline(r.x_range(), top + ROW - 0.5, Stroke::new(1.0, p.line));
    }
}

pub fn focus_ring(painter: &Painter, resp: &Response, rect: Rect, color: Color32) {
    if resp.has_focus() {
        painter.rect_stroke(rect, 5.0, Stroke::new(2.0, color), StrokeKind::Outside);
    }
}

// ---------------------------------------------------------------- simgeler

/// Altıgen somun.
fn nut(painter: &Painter, c: Pos2, r: f32, color: Color32, hole: Color32) {
    let points = (0..6)
        .map(|i| {
            let a = std::f32::consts::FRAC_PI_3 * i as f32 - std::f32::consts::FRAC_PI_2;
            c + r * vec2(a.cos(), a.sin())
        })
        .collect();
    painter.add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
    painter.circle_filled(c, r * 0.46, hole);
}

pub fn star(painter: &Painter, c: Pos2, r: f32, color: Color32) {
    let at = |i: usize, r: f32| {
        let a = std::f32::consts::PI / 5.0 * i as f32 - std::f32::consts::FRAC_PI_2;
        c + r * vec2(a.cos(), a.sin())
    };
    // İçbükey şekil parçalara bölünerek çizilir: beş uç ve ortadaki beşgen.
    let inner = r * 0.45;
    for i in 0..5 {
        let tip = vec![at(2 * i, r), at(2 * i + 1, inner), c, at((2 * i + 9) % 10, inner)];
        painter.add(egui::Shape::convex_polygon(tip, color, Stroke::NONE));
    }
}

fn magnifier(painter: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.8, color);
    painter.circle_stroke(c - vec2(1.5, 1.5), 5.5, stroke);
    painter.line_segment([c + vec2(2.5, 2.5), c + vec2(7.0, 7.0)], stroke);
}

fn cross(painter: &Painter, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.8, color);
    painter.line_segment([c - vec2(4.5, 4.5), c + vec2(4.5, 4.5)], stroke);
    painter.line_segment([c + vec2(-4.5, 4.5), c + vec2(4.5, -4.5)], stroke);
}

/// Ayar sürgüleri.
fn sliders(painter: &Painter, c: Pos2, color: Color32) {
    for (dy, knob) in [(-5.5, 3.0), (0.5, -4.0), (6.5, 2.0)] {
        painter.hline(c.x - 9.0..=c.x + 9.0, c.y + dy, Stroke::new(1.8, color));
        painter.circle_filled(pos2(c.x + knob, c.y + dy), 2.8, color);
    }
}
