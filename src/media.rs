// src/media.rs
use crate::setup::RutasBinarios;
use rodio::{Decoder, DeviceSinkBuilder, Player};
use std::io::Cursor;
use std::process::Command;
use std::sync::Arc;

/// Resultado de una descarga de audio.
pub struct AudioDescargado {
    pub titulo: String,
    pub duracion_segundos: Option<u64>, // Ahora guardamos la duración real
    pub bytes: Vec<u8>,
}

/// Obtiene solo los metadatos (título, duración) sin descargar el audio.
pub fn obtener_metadatos(
    url: &str,
    binarios: &RutasBinarios,
) -> Result<(String, Option<u64>), String> {
    let output = Command::new(&binarios.yt_dlp)
        .args(["--print", "%(title)s", "--print", "%(duration)s", url])
        .output()
        .map_err(|e| format!("Error al ejecutar yt-dlp: {e}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let mut lineas = stdout.lines();
    let titulo = lineas.next().unwrap_or("").trim().to_string();
    let duracion = lineas
        .next()
        .unwrap_or("")
        .trim()
        .parse::<f64>()
        .ok()
        .map(|d| d.round() as u64);
    if titulo.is_empty() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("yt-dlp no devolvió título: {stderr}"));
    }
    Ok((titulo, duracion))
}

/// Descarga el audio de una URL usando el `yt-dlp` local y lo convierte a MP3.
/// Es una función bloqueante; debe llamarse desde un hilo aparte.
pub fn descargar_audio(url: &str, binarios: &RutasBinarios) -> Result<AudioDescargado, String> {
    // 1. Obtener título y duración en una sola llamada a yt-dlp.
    let info_output = Command::new(&binarios.yt_dlp)
        .args(["--print", "%(title)s", "--print", "%(duration)s", url])
        .output()
        .map_err(|e| format!("No se pudo ejecutar yt-dlp local: {e}"))?;

    let stdout = String::from_utf8_lossy(&info_output.stdout);
    let mut lineas = stdout.lines();
    let titulo = lineas.next().unwrap_or("").trim().to_string();
    let duracion_linea = lineas.next().unwrap_or("").trim();

    let duracion_segundos = duracion_linea.parse::<f64>().ok().map(|d| d.round() as u64);

    if titulo.is_empty() {
        let stderr = String::from_utf8_lossy(&info_output.stderr);
        return Err(format!("yt-dlp no devolvió título. Detalles: {stderr}"));
    }

    // 2. Ruta temporal única para el archivo MP3.
    let mut ruta_salida = std::env::temp_dir();
    ruta_salida.push(format!(
        "rusttune_{}_{}.mp3",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let ruta_str = ruta_salida.to_string_lossy().to_string();

    // 3. Directorio donde vive el ffmpeg local (para que yt-dlp lo encuentre).
    let ffmpeg_dir = binarios
        .ffmpeg
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let ffmpeg_dir_str = ffmpeg_dir.to_string_lossy().to_string();

    // 4. Ejecutar yt-dlp forzando conversión a MP3 real.
    let output = Command::new(&binarios.yt_dlp)
        .args([
            "--ffmpeg-location",
            &ffmpeg_dir_str,
            "-x",
            "--audio-format",
            "mp3",
            "--audio-quality",
            "0",
            "-o",
            &ruta_str,
            url,
        ])
        .output()
        .map_err(|e| format!("Error al ejecutar yt-dlp local: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let _ = std::fs::remove_file(&ruta_salida);
        return Err(format!("yt-dlp falló: {stderr}"));
    }

    // 5. Leer bytes del MP3 generado y limpiar el temporal.
    let bytes =
        std::fs::read(&ruta_salida).map_err(|e| format!("Error al leer el archivo generado: {e}"))?;
    let _ = std::fs::remove_file(&ruta_salida);

    Ok(AudioDescargado {
        titulo,
        duracion_segundos,
        bytes,
    })
}

/// Reproductor de audio con `rodio` (API 0.22+).
pub struct Reproductor {
    _stream: rodio::MixerDeviceSink,
    player: Player,
}

impl Reproductor {
    pub fn nuevo() -> Result<Self, String> {
        let stream = DeviceSinkBuilder::open_default_sink()
            .map_err(|e| format!("No se pudo abrir el dispositivo de audio: {e}"))?;
        let player = Player::connect_new(stream.mixer());
        Ok(Self {
            _stream: stream,
            player,
        })
    }

    /// Ajusta el volumen del reproductor (0.0 = silencio, 1.0 = máximo).
    pub fn set_volume(&self, volumen: f32) {
        self.player.set_volume(volumen.clamp(0.0, 1.0));
    }
    /// Intenta buscar una posición en segundos en la fuente actual.
    /// Devuelve un error si el formato no admite búsqueda o esta falla.
    pub fn buscar(&self, segundos: f64) -> Result<(), String> {
        use std::time::Duration;
        self.player
            .try_seek(Duration::from_secs_f64(segundos.max(0.0)))
            .map_err(|e| format!("Seek falló: {e}"))
    }

    pub fn reproducir(&self, bytes: &[u8]) -> Result<(), String> {
        let datos: Arc<[u8]> = Arc::from(bytes);
        let cursor = Cursor::new(datos);
        let source = Decoder::builder()
            .with_data(cursor)
            .with_hint("mp3")
            .with_byte_len(bytes.len() as u64)
            .with_seekable(true)
            .with_coarse_seek(true)
            .build()
            .map_err(|e| format!("Error al decodificar audio: {e}"))?;
        self.player.stop();
        self.player.append(source);
        self.player.play();
        Ok(())
    }

    pub fn pausar(&self) {
        self.player.pause();
    }

    pub fn reanudar(&self) {
        self.player.play();
    }

    pub fn detener(&self) {
        self.player.stop();
    }

    pub fn esta_vacio(&self) -> bool {
        self.player.empty()
    }
}