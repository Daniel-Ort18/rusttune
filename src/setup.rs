// ===== Preparación de herramientas externas =====
use std::path::PathBuf;
use yt_dlp::Downloader;

/// Guarda las rutas locales de yt-dlp y ffmpeg.
#[derive(Clone)]
pub struct RutasBinarios {
    pub yt_dlp: PathBuf,
    pub ffmpeg: PathBuf,
}

/// Descarga yt-dlp y ffmpeg cuando aún no están disponibles localmente.
pub async fn preparar_binarios() -> Result<RutasBinarios, String> {
    let libs_dir = PathBuf::from("libs");
    let output_dir = PathBuf::from("output");

    // ===== Descarga o preparación de binarios =====
    let _downloader = Downloader::with_new_binaries(&libs_dir, &output_dir)
        .await
        .map_err(|e| format!("Error al preparar los binarios: {e}"))?
        .build()
        .await
        .map_err(|e| format!("Error al construir el Downloader: {e}"))?;

    // ===== Resolución de rutas instaladas =====
    let yt_dlp_path = encontrar_binario(&libs_dir, "yt-dlp")
        .ok_or_else(|| format!("No se encontró yt-dlp en {:?}", libs_dir))?;
    let ffmpeg_path = encontrar_binario(&libs_dir, "ffmpeg")
        .ok_or_else(|| format!("No se encontró ffmpeg en {:?}", libs_dir))?;

    Ok(RutasBinarios {
        yt_dlp: yt_dlp_path,
        ffmpeg: ffmpeg_path,
    })
}

/// Busca un ejecutable en la carpeta indicada y sus subcarpetas inmediatas.
fn encontrar_binario(base: &PathBuf, nombre: &str) -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        format!("{nombre}.exe")
    } else {
        nombre.to_string()
    };

    let directo = base.join(&exe);
    if directo.exists() {
        return Some(directo);
    }

    if let Ok(entries) = std::fs::read_dir(base) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                let sub = p.join(&exe);
                if sub.exists() {
                    return Some(sub);
                }
            }
        }
    }
    None
}