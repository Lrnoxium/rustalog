//! Renkler ve yazı tipleri.
//!
//! Görünüm eski dükkân tabelalarından geliyor: emaye mavisi üstüne beyaz yazı,
//! galvaniz grisi zemin, sarı fiyat etiketi.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, FontTweak, Stroke, Visuals,
};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Palette {
    /// Üstteki tabela.
    pub sign: Color32,
    pub on_sign: Color32,
    pub on_sign_dim: Color32,
    /// Liste zemini.
    pub ground: Color32,
    /// Raf şeridi ve açılan çekmece.
    pub steel: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub ink: Color32,
    pub dim: Color32,
    /// Birincil düğme.
    pub enamel: Color32,
    pub enamel_hover: Color32,
    pub on_enamel: Color32,
    /// Zemindeki mavi yazı ve ince çerçeveler.
    pub blue: Color32,
    pub label: Color32,
    pub on_label: Color32,
    pub error: Color32,
}

const fn hex(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub const LIGHT: Palette = Palette {
    sign: hex(0x12418F),
    on_sign: hex(0xFFFFFF),
    on_sign_dim: hex(0xB9CCEE),
    ground: hex(0xFFFFFF),
    steel: hex(0xEDF0F3),
    hover: hex(0xF6F8FA),
    line: hex(0xDCE2E8),
    ink: hex(0x17212B),
    dim: hex(0x586673),
    enamel: hex(0x12418F),
    enamel_hover: hex(0x0D3375),
    on_enamel: hex(0xFFFFFF),
    blue: hex(0x12418F),
    label: hex(0xFFC93C),
    on_label: hex(0x2B2100),
    error: hex(0xB02A1D),
};

pub const DARK: Palette = Palette {
    sign: hex(0x0F3677),
    on_sign: hex(0xFFFFFF),
    on_sign_dim: hex(0xA9C0E8),
    ground: hex(0x1B232C),
    steel: hex(0x242E39),
    hover: hex(0x202932),
    line: hex(0x323E4A),
    ink: hex(0xE9EEF3),
    dim: hex(0x9DABB8),
    enamel: hex(0x2A62C4),
    enamel_hover: hex(0x3672DB),
    on_enamel: hex(0xFFFFFF),
    blue: hex(0x93B8FF),
    label: hex(0xFFC93C),
    on_label: hex(0x2B2100),
    error: hex(0xFF9C8F),
};

pub fn palette(ctx: &egui::Context) -> Palette {
    if ctx.global_style().visuals.dark_mode {
        DARK
    } else {
        LIGHT
    }
}

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("strong".into()))
}
pub fn sign(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("sign".into()))
}

/// `extra`: Çince, Japonca, Korece açıklamalar için sistemden bulunan yazı tipleri.
pub fn fonts(extra: Vec<(String, Vec<u8>)>) -> FontDefinitions {
    let mut f = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        f.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add("barlow", include_bytes!("../assets/fonts/Barlow-Medium.ttf"));
    add("barlow-semi", include_bytes!("../assets/fonts/Barlow-SemiBold.ttf"));
    add("barlow-sign", include_bytes!("../assets/fonts/BarlowSemiCondensed-Bold.ttf"));
    // Barlow'da Rus harfleri yok. Sofia Sans aynı tabela havasında; harf yüksekliği
    // Barlow'unkiyle eşitlenir. Dosyalarda yalnızca Kiril harfleri var;
    // yazı tipinin varsayılanı olan Bulgar biçimleri Rus biçimleriyle değiştirildi.
    let mut cyrillic = |name: &str, bytes: &'static [u8]| {
        let tweak = FontTweak { scale: 1.045, ..Default::default() };
        f.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes).tweak(tweak)));
    };
    cyrillic("sofia", include_bytes!("../assets/fonts/SofiaSans-Cyrillic-Medium.ttf"));
    cyrillic("sofia-semi", include_bytes!("../assets/fonts/SofiaSans-Cyrillic-Bold.ttf"));
    cyrillic("sofia-sign", include_bytes!("../assets/fonts/SofiaSansSemiCondensed-Cyrillic-Bold.ttf"));
    let mut fallback: Vec<String> = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (name, bytes) in extra {
        f.font_data.insert(name.clone(), Arc::new(FontData::from_owned(bytes)));
        fallback.push(name);
    }
    for (family, latin, cyrillic) in [
        (FontFamily::Proportional, "barlow", "sofia"),
        (FontFamily::Name("strong".into()), "barlow-semi", "sofia-semi"),
        (FontFamily::Name("sign".into()), "barlow-sign", "sofia-sign"),
    ] {
        let mut list = vec![latin.to_owned(), cyrillic.to_owned()];
        list.extend(fallback.iter().cloned());
        f.families.insert(family, list);
    }
    f
}

/// Bilgisayarda varsa Doğu Asya yazı tiplerini okur.
pub fn system_fonts() -> Vec<(String, Vec<u8>)> {
    let candidates: &[&[&str]] = if cfg!(windows) {
        &[
            &[r"C:\Windows\Fonts\msyh.ttc", r"C:\Windows\Fonts\simsun.ttc", r"C:\Windows\Fonts\YuGothM.ttc"],
            &[r"C:\Windows\Fonts\malgun.ttf"],
        ]
    } else {
        &[&[
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
        ]]
    };
    candidates
        .iter()
        .filter_map(|group| group.iter().find_map(|p| std::fs::read(p).ok().map(|b| ((*p).to_owned(), b))))
        .collect()
}

pub fn apply(ctx: &egui::Context) {
    for (theme, p, mut v) in
        [(egui::Theme::Light, LIGHT, Visuals::light()), (egui::Theme::Dark, DARK, Visuals::dark())]
    {
        v.panel_fill = p.ground;
        v.window_fill = p.ground;
        v.extreme_bg_color = p.ground;
        v.override_text_color = Some(p.ink);
        v.window_stroke = Stroke::new(1.0, p.line);
        v.window_corner_radius = CornerRadius::same(6);
        v.menu_corner_radius = CornerRadius::same(6);
        v.selection.bg_fill = p.enamel.gamma_multiply(0.35);
        v.selection.stroke = Stroke::new(1.0, p.ink);
        ctx.style_mut_of(theme, |s| {
            s.visuals = v;
            s.spacing.scroll.floating = true;
            s.interaction.selectable_labels = false;
            for font in s.text_styles.values_mut() {
                font.size = font.size.max(15.0);
            }
        });
    }
}
