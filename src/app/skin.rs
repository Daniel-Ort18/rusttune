// ===== Tema, recursos visuales y utilidades de interfaz =====
use super::*;

pub(super) fn format_tiempo(segundos: f64) -> String {
    let total = segundos.max(0.0) as u64;
    format!("{:02}  {:02}", total / 60, total % 60)
}
pub(super) fn format_tiempo_points(segundos: f64) -> String {
    let total = segundos.max(0.0) as u64;
    format!("{:02} : {:02}", total / 60, total % 60)
}
pub(super) fn id_corto(id: Uuid) -> String {
    id.to_string().chars().take(8).collect()
}

pub(super) fn escala_responsiva(size: egui::Vec2, skin_height: f32) -> f32 {
    ((size.x - FRAME_WIDTH) / SKIN_WIDTH)
        .min((size.y - FRAME_HEIGHT) / skin_height)
        .clamp(0.75, 2.0)
}

pub(super) fn actualizar_zoom_responsivo(ctx: &egui::Context, panel_abierto: bool) {
    let zoom_actual = ctx.zoom_factor();
    let size_sin_zoom = ctx.content_rect().size() * zoom_actual;
    let panel_height = if panel_abierto {
        SKIN_HEIGHT
    } else {
        PLAYER_HEIGHT
    };
    let zoom_objetivo = escala_responsiva(size_sin_zoom, panel_height);
    if (zoom_objetivo - zoom_actual).abs() > 0.01 {
        ctx.set_zoom_factor(zoom_objetivo);
    }
}

pub(super) fn configurar_fuente_times_new_roman(ctx: &egui::Context) -> Result<(), String> {
    let windows_dir = std::env::var_os("WINDIR")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(r"C:\Windows"));
    let font_path = windows_dir.join("Fonts").join("times.ttf");
    let font_bytes = std::fs::read(&font_path).map_err(|error| {
        format!(
            "No se pudo leer Times New Roman en {}: {error}",
            font_path.display()
        )
    })?;

    let font_name = "times_new_roman".to_string();
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        font_name.clone(),
        std::sync::Arc::new(egui::FontData::from_owned(font_bytes)),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        let family_fonts = fonts
            .families
            .get_mut(&family)
            .ok_or_else(|| format!("No está configurada la familia de fuentes {family:?}"))?;
        family_fonts.retain(|name| name != &font_name);
        family_fonts.insert(0, font_name.clone());
    }

    ctx.set_fonts(fonts);
    Ok(())
}

pub(super) fn configurar_visuales_gothamp(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.window_fill = egui::Color32::BLACK;
    visuals.window_corner_radius = egui::CornerRadius::ZERO;
    visuals.panel_fill = egui::Color32::BLACK;
    visuals.extreme_bg_color = egui::Color32::BLACK;
    visuals.faint_bg_color = egui::Color32::from_rgb(47, 47, 49);
    visuals.override_text_color = Some(egui::Color32::from_rgb(128, 0, 0));
    visuals.selection.bg_fill = egui::Color32::from_rgb(84, 84, 86);
    visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(165, 165, 165));
    visuals.widgets.noninteractive.bg_fill = egui::Color32::BLACK;
    visuals.widgets.noninteractive.fg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(128, 0, 0));
    visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(47, 47, 49);
    visuals.widgets.inactive.fg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(220, 48, 54));
    visuals.widgets.inactive.bg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(92, 22, 28));
    visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(84, 84, 86);
    visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    visuals.widgets.hovered.bg_stroke =
        egui::Stroke::new(1.0, egui::Color32::from_rgb(220, 48, 54));
    visuals.widgets.active.bg_fill = egui::Color32::from_rgb(84, 84, 86);
    visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    visuals.widgets.active.bg_stroke = egui::Stroke::new(1.0, egui::Color32::from_rgb(220, 48, 54));
    visuals.widgets.noninteractive.corner_radius = egui::CornerRadius::ZERO;
    visuals.widgets.inactive.corner_radius = egui::CornerRadius::ZERO;
    visuals.widgets.hovered.corner_radius = egui::CornerRadius::ZERO;
    visuals.widgets.active.corner_radius = egui::CornerRadius::ZERO;
    ctx.set_visuals(visuals);
    ctx.style_mut_of(ctx.theme(), |style| {
        style.override_font_id = Some(egui::FontId::proportional(11.0));
        style.spacing.item_spacing = egui::vec2(4.0, 3.0);
        style.spacing.button_padding = egui::vec2(4.0, 2.0);
        style.spacing.interact_size.y = 18.0;
        style.visuals.selection.bg_fill = egui::Color32::from_rgb(47, 47, 49);
        style.visuals.selection.stroke = egui::Stroke::new(1.0, egui::Color32::WHITE);
    });
}

pub(super) fn decodificar_bmp(
    bytes: &[u8],
    negro_transparente: bool,
) -> Result<egui::ColorImage, String> {
    if bytes.len() < 54 || bytes.get(0..2) != Some(b"BM") {
        return Err("Cabecera BMP no válida".to_string());
    }

    let leer_u16 = |offset| {
        bytes
            .get(offset..offset + 2)
            .map(|slice| u16::from_le_bytes([slice[0], slice[1]]))
            .ok_or_else(|| "Cabecera BMP incompleta".to_string())
    };
    let leer_u32 = |offset| {
        bytes
            .get(offset..offset + 4)
            .map(|slice| u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
            .ok_or_else(|| "Cabecera BMP incompleta".to_string())
    };
    let leer_i32 = |offset| {
        bytes
            .get(offset..offset + 4)
            .map(|slice| i32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
            .ok_or_else(|| "Cabecera BMP incompleta".to_string())
    };

    let pixel_offset = leer_u32(10)? as usize;
    let width = leer_i32(18)?;
    let signed_height = leer_i32(22)?;
    let bits_per_pixel = leer_u16(28)?;
    let compression = leer_u32(30)?;
    if width <= 0 || signed_height == 0 || bits_per_pixel != 24 || compression != 0 {
        return Err("Formato BMP no compatible (se requiere BMP RGB de 24 bits)".to_string());
    }

    let width = width as usize;
    let height = signed_height.unsigned_abs() as usize;
    let row_stride = width
        .checked_mul(3)
        .and_then(|row| row.checked_add(3))
        .map(|row| row & !3)
        .ok_or_else(|| "Dimensiones BMP demasiado grandes".to_string())?;
    row_stride
        .checked_mul(height)
        .and_then(|size| pixel_offset.checked_add(size))
        .filter(|end| *end <= bytes.len())
        .ok_or_else(|| "Datos de píxeles BMP incompletos".to_string())?;
    let rgba_capacity = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or_else(|| "Dimensiones BMP demasiado grandes".to_string())?;
    let mut rgba = Vec::with_capacity(rgba_capacity);

    for y in 0..height {
        let source_y = if signed_height > 0 { height - 1 - y } else { y };
        let row_start = pixel_offset + source_y * row_stride;
        for x in 0..width {
            let pixel = row_start + x * 3;
            let blue = bytes[pixel];
            let green = bytes[pixel + 1];
            let red = bytes[pixel + 2];
            let alpha = if negro_transparente && red == 0 && green == 0 && blue == 0 {
                0
            } else {
                255
            };
            rgba.extend_from_slice(&[red, green, blue, alpha]);
        }
    }

    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [width, height],
        &rgba,
    ))
}

#[cfg(test)]
mod skin_tests {
    use super::{
        PLAYER_HEIGHT, PanelTab, SKIN_HEIGHT, configurar_fuente_times_new_roman, decodificar_bmp,
        escala_responsiva, id_corto, siguiente_estado_pestana,
    };

    #[test]
    fn panel_tabs_open_switch_and_collapse() {
        let (tab, abierta) =
            siguiente_estado_pestana(PanelTab::Reproduccion, false, PanelTab::Playlists);
        assert!(tab == PanelTab::Playlists);
        assert!(abierta);

        let (tab, abierta) = siguiente_estado_pestana(tab, abierta, PanelTab::Playlists);
        assert!(tab == PanelTab::Playlists);
        assert!(!abierta);

        let (tab, abierta) = siguiente_estado_pestana(tab, abierta, PanelTab::Cuenta);
        assert!(tab == PanelTab::Cuenta);
        assert!(abierta);
    }

    #[test]
    fn gothamp_player_and_button_bitmaps_decode() {
        let main = decodificar_bmp(include_bytes!("../../assets/gothamp/main.bmp"), false).unwrap();
        let buttons =
            decodificar_bmp(include_bytes!("../../assets/gothamp/cbuttons.bmp"), true).unwrap();
        let playlist =
            decodificar_bmp(include_bytes!("../../assets/gothamp/pledit.bmp"), false).unwrap();

        assert_eq!(main.size, [275, 116]);
        assert_eq!(buttons.size, [133, 36]);
        assert_eq!(playlist.size, [280, 257]);
        assert!(buttons.pixels.iter().any(|color| color.a() == 0));
    }

    #[test]
    fn account_id_is_shortened_to_eight_characters() {
        let id = uuid::Uuid::parse_str("12345678-9abc-def0-1234-56789abcdef0").unwrap();
        assert_eq!(id_corto(id), "12345678");
    }

    #[test]
    fn responsive_zoom_fits_the_skin_and_caps_extremes() {
        assert_eq!(
            escala_responsiva(eframe::egui::vec2(306.0, 542.0), SKIN_HEIGHT),
            1.0
        );
        assert_eq!(
            escala_responsiva(eframe::egui::vec2(1920.0, 1082.0), SKIN_HEIGHT),
            2.0
        );
        assert_eq!(
            escala_responsiva(eframe::egui::vec2(236.0, 407.0), SKIN_HEIGHT),
            0.75
        );
        assert_eq!(
            escala_responsiva(eframe::egui::vec2(306.0, 118.0), PLAYER_HEIGHT),
            1.0
        );
        assert!(
            (escala_responsiva(eframe::egui::vec2(306.0 * 1.3, 118.0 * 1.3), PLAYER_HEIGHT) - 1.3)
                .abs()
                < 0.01
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn times_new_roman_loads_from_windows_fonts() {
        let ctx = eframe::egui::Context::default();
        configurar_fuente_times_new_roman(&ctx).unwrap();
    }
}
