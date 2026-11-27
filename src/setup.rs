// src/setup.rs
use std::path::PathBuf;
use yt_dlp::Downloader;

/// Rutas a los binarios descargados localmente.
/// Se deriva `Clone` porque lo necesitamos clonar antes de moverlo al hilo de descarga.
#[derive(Clone)]
pub struct RutasBinarios {
    pub yt_dlp: PathBuf,
    pub ffmpeg: PathBuf,
}

/// Asegura que `yt-dlp` y `ffmpeg` estén descargados en la carpeta `libs/`.
/// Si ya existen, la operación es casi instantánea.
pub async fn preparar_binarios() -> Result<RutasBinarios, String> {
    let libs_dir = PathBuf::from("libs");
    let output_dir = PathBuf::from("output");

    // `with_new_binaries` descarga yt-dlp y ffmpeg si no existen en `libs_dir`.
    let _downloader = Downloader::with_new_binaries(&libs_dir, &output_dir)
        .await
        .map_err(|e| format!("Error al preparar los binarios: {e}"))?
        .build()
        .await
        .map_err(|e| format!("Error al construir el Downloader: {e}"))?;

    // Buscamos los binarios de forma flexible (en la carpeta o en subcarpetas).
    let yt_dlp_path = encontrar_binario(&libs_dir, "yt-dlp")
        .ok_or_else(|| format!("No se encontró yt-dlp en {:?}", libs_dir))?;
    let ffmpeg_path = encontrar_binario(&libs_dir, "ffmpeg")
        .ok_or_else(|| format!("No se encontró ffmpeg en {:?}", libs_dir))?;

    Ok(RutasBinarios {
        yt_dlp: yt_dlp_path,
        ffmpeg: ffmpeg_path,
    })
}

/// Busca un binario por nombre (sin extensión) en `base` o en sus subdirectorios de primer nivel.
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