// ===== Preparación de herramientas externas =====
use std::path::{Path, PathBuf};
use yt_dlp::Downloader;

/// Guarda las rutas locales de yt-dlp y ffmpeg.
#[derive(Clone)]
pub struct RutasBinarios {
    pub yt_dlp: PathBuf,
    pub ffmpeg: PathBuf,
}

/// Devuelve y crea la carpeta de datos específica del usuario.
pub fn directorio_datos() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .or_else(|| {
            std::env::var_os("HOME")
                .map(|home| PathBuf::from(home).join(".local/share").into_os_string())
        })
        .ok_or_else(|| "No se encontró una carpeta de datos del usuario".to_string())?;
    let directorio = PathBuf::from(base).join("RustTune");
    std::fs::create_dir_all(&directorio)
        .map_err(|e| format!("No se pudo crear {}: {e}", directorio.display()))?;
    Ok(directorio)
}

/// Carga configuración instalada o, durante desarrollo, el archivo local.
pub fn cargar_configuracion() -> Result<(), String> {
    let configuracion_instalada = directorio_datos()?.join(".env");
    if configuracion_instalada.is_file() {
        dotenv::from_path(&configuracion_instalada)
            .map(|_| ())
            .map_err(|e| {
                format!(
                    "No se pudo cargar {}: {e}",
                    configuracion_instalada.display()
                )
            })
    } else if Path::new(".env").is_file() {
        dotenv::dotenv()
            .map(|_| ())
            .map_err(|e| format!("No se pudo cargar la configuración local: {e}"))
    } else {
        Ok(())
    }
}

/// Descarga yt-dlp y ffmpeg cuando aún no están disponibles localmente.
pub async fn preparar_binarios() -> Result<RutasBinarios, String> {
    let data_dir = directorio_datos()?;
    let libs_dir = data_dir.join("libs");
    let output_dir = data_dir.join("output");
    for directorio in [&libs_dir, &output_dir] {
        std::fs::create_dir_all(directorio)
            .map_err(|e| format!("No se pudo crear {}: {e}", directorio.display()))?;
    }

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