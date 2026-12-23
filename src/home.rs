//! Soldaki raf listesi ve ana sayfa.

use crate::app::{Act, App, FeedKey, Tab, HOME_SHELVES};
use crate::github::Repo;
use crate::i18n::{short_number, t};
use crate::install::main_program;
use crate::shelves::{self, GROUPS, SHELVES};
use crate::tf;
use crate::theme::{body, sign, strong, Palette};
use crate::ui::{button, focus_ring, star, Look, AVATAR, EDGE};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, Id, Painter, Rect, Role, ScrollArea, Sense, Stroke, Ui, WidgetInfo,
};
use std::sync::Arc;

const CELL: f32 = 66.0;
const GAP: f32 = 36.0;
const SHOWN: usize = 6;

impl App {
    // ------------------------------------------------------------ raf listesi

    pub fn side(&mut self, ui: &mut Ui, p: Palette, acts: &mut Vec<Act>) {
        ScrollArea::vertical().id_salt("kenar").auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 2.0);
            ui.add_space(12.0);
            let home = t("Ana sayfa", "Home");
            if nav_item(ui, p, "ana-sayfa", home, None, self.tab == Tab::Home).clicked() {
                acts.push(Act::Show(Tab::Home));
            }
            let count =
                (!self.installed.is_empty()).then_some((self.installed.len(), !self.updates.is_empty()));
            let label = t("Kurulu", "Installed");
            if nav_item(ui, p, "kurulu", label, count, self.tab == Tab::Installed).clicked() {
                acts.push(Act::Show(Tab::Installed));
            }
            ui.add_space(8.0);
            for group in GROUPS {
                if !group.tr.is_empty() {
                    ui.add_space(14.0);
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                    ui.painter().text(
                        pos2(rect.left() + EDGE, rect.center().y),
                        Align2::LEFT_CENTER,
                        t(group.tr, group.en),
                        body(14.0),
                        p.dim,
                    );
                }
                for (i, shelf) in SHELVES.iter().enumerate().take(group.to).skip(group.from) {
                    let active = self.tab == Tab::List && self.key == FeedKey::Shelf(i);
                    let resp = nav_item(ui, p, shelf.id, shelf.title(), None, active);
                    if active
                        && std::mem::take(&mut self.reveal_shelf)
                        && !ui.clip_rect().contains_rect(resp.rect)
                    {
                        resp.scroll_to_me(Some(egui::Align::Center));
                    }
                    if resp.clicked() {
                        acts.push(Act::Pick(i));
                    }
                }
            }
            ui.add_space(16.0);
        });
    }

    // ------------------------------------------------------------ ana sayfa

    pub fn home_page(&mut self, ui: &mut Ui, p: Palette, acts: &mut Vec<Act>) {
        ScrollArea::vertical().id_salt("ana-sayfa").auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let full = ui.available_rect_before_wrap();
            let (left, width) = (full.left() + EDGE, full.width() - 2.0 * EDGE);
            let mut y = full.top() + 22.0;

            y = self.my_programs(ui, p, pos2(left, y), width, acts);
            for i in HOME_SHELVES {
                y = self.section(ui, p, i, pos2(left, y), width, acts);
            }
            ui.allocate_rect(Rect::from_min_max(full.min, pos2(full.right(), y)), Sense::hover());
        });
    }

    /// Kurulu programlar: tek tıkla açılır.
    fn my_programs(
        &mut self,
        ui: &mut Ui,
        p: Palette,
        at: egui::Pos2,
        width: f32,
        acts: &mut Vec<Act>,
    ) -> f32 {
        let apps: Vec<_> = self.shortcuts.iter().filter_map(|n| self.installed.get(n)).cloned().collect();
        if apps.is_empty() {
            return at.y;
        }
        let waiting = self.updates.len();
        let link = if waiting > 0 {
            tf!("{} güncelleme var", "Updates available: {}", waiting)
        } else {
            t("Tümünü gör", "See all").to_owned()
        };
        if heading(ui, p, at, width, t("Kurulu programların", "Your programs"), &link, "kurulu-basligi") {
            acts.push(Act::Show(Tab::Installed));
        }
        let (mut x, mut y) = (at.x, at.y + 44.0);
        let mut rows = 1;
        for app in apps {
            let name = &app.repo.full_name;
            let galley = ui.painter().layout_no_wrap(app.repo.name.clone(), strong(15.0), p.ink);
            let w = (galley.size().x + 58.0).min(width);
            if x + w > at.x + width {
                if rows == 2 {
                    break;
                }
                rows += 1;
                x = at.x;
                y += 48.0;
            }
            let rect = Rect::from_min_size(pos2(x, y), vec2(w, 40.0));
            let resp = ui.interact(rect, Id::unique(("programim", name)), Sense::click());
            resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, &app.repo.name));
            let fill = if resp.hovered() { p.line } else { p.steel };
            ui.painter().rect_filled(rect, 5.0, fill);
            let pic = Rect::from_min_size(rect.min + vec2(7.0, 7.0), vec2(26.0, 26.0));
            self.avatar(ui, p, pic, &app.repo, 14.0);
            let text = pos2(rect.left() + 43.0, rect.center().y - galley.size().y / 2.0);
            ui.painter().galley(text, galley, p.ink);
            focus_ring(ui.painter(), &resp, rect, p.blue);
            let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                acts.push(match main_program(&app) {
                    Some(_) => Act::Open(name.clone()),
                    None => Act::Show(Tab::Installed),
                });
            }
            x += w + 8.0;
        }
        y + 40.0 + 34.0
    }

    /// Bir raftan altı program ve rafın tamamına giden bağlantı.
    fn section(
        &mut self,
        ui: &mut Ui,
        p: Palette,
        shelf: usize,
        at: egui::Pos2,
        width: f32,
        acts: &mut Vec<Act>,
    ) -> f32 {
        let s = &SHELVES[shelf];
        if heading(ui, p, at, width, s.title(), t("Tümünü gör", "See all"), s.id) {
            acts.push(Act::Pick(shelf));
        }
        let repos = self.feeds.get(&FeedKey::Shelf(shelf)).map(|f| f.repos.clone()).unwrap_or_default();
        // Öne çıkanlar her gün başka bir altılıyla başlar.
        let skip = if shelf == shelves::FEATURED_SHELF && repos.len() > SHOWN {
            let day = crate::i18n::days_since("2026-01-01").unwrap_or(0) as usize;
            (day * SHOWN) % repos.len()
        } else {
            0
        };
        let columns = if width >= 620.0 { 2 } else { 1 };
        let w = (width - GAP * (columns - 1) as f32) / columns as f32;
        let top = at.y + 40.0;
        let picks: Vec<Arc<Repo>> =
            repos.iter().cycle().skip(skip).take(SHOWN.min(repos.len())).cloned().collect();
        for (n, repo) in picks.iter().enumerate() {
            let min = pos2(at.x + (n % columns) as f32 * (w + GAP), top + (n / columns) as f32 * CELL);
            let rect = Rect::from_min_size(min, vec2(w, CELL));
            if ui.is_rect_visible(rect) {
                self.cell(ui, p, rect, shelf, repo, acts);
            }
        }
        let lines = picks.len().div_ceil(columns).max(1);
        top + lines as f32 * CELL + 34.0
    }

    fn cell(
        &mut self,
        ui: &mut Ui,
        p: Palette,
        rect: Rect,
        shelf: usize,
        repo: &Arc<Repo>,
        acts: &mut Vec<Act>,
    ) {
        let name = &repo.full_name;
        // Aynı program iki bölümde birden görünebilir.
        let resp = ui.interact(rect, Id::unique(("hucre", shelf, name)), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        if resp.hovered() {
            ui.painter().rect_filled(rect.expand2(vec2(10.0, 0.0)), 5.0, p.hover);
        }
        if resp.clicked() {
            acts.push(Act::Visit(shelf, name.clone()));
        }
        let y = rect.center().y;
        let pic = Rect::from_min_size(pos2(rect.left(), y - AVATAR / 2.0), vec2(AVATAR, AVATAR));
        self.avatar(ui, p, pic, repo, 21.0);

        let b = Rect::from_min_size(pos2(rect.right() - 106.0, y - 16.0), vec2(106.0, 32.0));
        let (mut label, look, act, enabled) = self.button_for(repo);
        if matches!(look, Look::Progress(_)) && enabled && ui.rect_contains_pointer(b) {
            label = t("Vazgeç", "Cancel").to_owned();
        }
        if button(ui, b, Id::unique(("hucre-dugmesi", shelf, name)), &label, look, p, enabled).clicked() {
            // Açıklama ya da seçim gereken işler deponun rafında sürer.
            acts.push(if matches!(act, Act::Toggle(_)) { Act::Visit(shelf, name.clone()) } else { act });
        }

        let painter = ui.painter().clone();
        let left = pic.right() + 14.0;
        let width = (b.left() - 14.0 - left).max(40.0);
        let stars = painter.layout_no_wrap(short_number(repo.stars), body(14.0), p.dim);
        let title = one_line(&painter, &repo.name, strong(17.0), p.ink, width - stars.size().x - 26.0);
        let title_right = left + title.size().x;
        painter.galley(pos2(left, y - 23.0), title, p.ink);
        star(&painter, pos2(title_right + 15.0, y - 12.0), 5.0, p.dim);
        painter.galley(pos2(title_right + 23.0, y - 12.0 - stars.size().y / 2.0), stars, p.dim);
        let (text, color) = self.second_line(repo, p);
        let line = one_line(&painter, &text, body(15.0), color, width);
        painter.galley(pos2(left, y + 2.0), line, color);
        painter.hline(rect.x_range(), rect.bottom() - 0.5, Stroke::new(1.0, p.line));
        focus_ring(&painter, &resp, rect.shrink2(vec2(-6.0, 3.0)), p.blue);
    }

    /// Sahibin resmi; gelene kadar ya da yoksa baş harf.
    pub fn avatar(&mut self, ui: &Ui, p: Palette, rect: Rect, repo: &Repo, letter: f32) {
        if let Some(texture) = self.avatars.get(&repo.avatar) {
            egui::Image::new((texture.id(), rect.size())).corner_radius(5.0).paint_at(ui, rect);
            return;
        }
        ui.painter().rect_filled(rect, 5.0, if rect.width() < AVATAR { p.ground } else { p.steel });
        let first: String = repo.name.chars().next().into_iter().flat_map(char::to_uppercase).collect();
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, first, sign(letter), p.dim);
    }
}

fn one_line(
    painter: &Painter,
    text: &str,
    font: egui::FontId,
    color: Color32,
    width: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(20.0));
    painter.layout_job(job)
}

/// Bölüm başlığı ve sağındaki bağlantı. Bağlantıya basıldıysa `true`.
fn heading(ui: &Ui, p: Palette, at: egui::Pos2, width: f32, title: &str, link: &str, id: &str) -> bool {
    ui.painter().text(at, Align2::LEFT_TOP, title, strong(21.0), p.ink);
    let galley = ui.painter().layout_no_wrap(link.to_owned(), strong(15.0), p.blue);
    let size = galley.size();
    let rect = Rect::from_min_size(pos2(at.x + width - size.x, at.y + 4.0), size);
    let resp = ui.interact(rect.expand(6.0), Id::unique(("baslik-baglantisi", id)), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Link, true, link));
    ui.painter().galley(rect.min, galley, p.blue);
    if resp.hovered() {
        ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, Stroke::new(1.0, p.blue));
    }
    focus_ring(ui.painter(), &resp, rect.expand(4.0), p.blue);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

fn nav_item(
    ui: &mut Ui,
    p: Palette,
    id: &str,
    label: &str,
    count: Option<(usize, bool)>,
    active: bool,
) -> egui::Response {
    let (_, space) = ui.allocate_space(vec2(ui.available_width(), 32.0));
    let rect = space.shrink2(vec2(12.0, 0.0));
    let resp = ui.interact(rect, Id::unique(("raf-baglantisi", id)), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::Tab, true, active, label));
    let color = if active { p.on_enamel } else { p.ink };
    if active {
        ui.painter().rect_filled(rect, 5.0, p.enamel);
    } else if resp.hovered() {
        ui.painter().rect_filled(rect, 5.0, p.line);
    }
    let y = rect.center().y;
    let font = if active { strong(16.0) } else { body(16.0) };
    ui.painter().text(pos2(rect.left() + 12.0, y), Align2::LEFT_CENTER, label, font, color);
    if let Some((n, news)) = count {
        let at = pos2(rect.right() - 12.0, y);
        let n =
            ui.painter().text(at, Align2::RIGHT_CENTER, n, strong(15.0), if active { color } else { p.dim });
        if news {
            ui.painter().circle_filled(pos2(n.left() - 10.0, y), 4.0, p.label);
        }
    }
    focus_ring(ui.painter(), &resp, rect.shrink(1.0), if active { p.on_enamel } else { p.blue });
    resp
}
