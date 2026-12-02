// ===== Descarga y reproducción de audio =====
use crate::setup::RutasBinarios;
use rodio::{Decoder, DeviceSinkBuilder, Player};
use std::io::Cursor;
use std::process::Command;
use std::sync::Arc;

/// Contiene título, duración y bytes del audio descargado.
pub struct AudioDescargado {
    pub titulo: String,
    pub duracion_segundos: Option<u64>, // Duración detectada por yt-dlp, si está disponible.
    pub bytes: Vec<u8>,
}

/// Obtiene título y duración sin descargar el archivo de audio.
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

/// Descarga y convierte audio a MP3 usando los binarios locales.
/// Es bloqueante y debe ejecutarse en un hilo independiente.
pub fn descargar_audio(url: &str, binarios: &RutasBinarios) -> Result<AudioDescargado, String> {
    // ===== Obtención de metadatos =====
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

    // ===== Preparación del archivo temporal =====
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

    // ===== Localización del conversor ffmpeg =====
    let ffmpeg_dir = binarios
        .ffmpeg
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let ffmpeg_dir_str = ffmpeg_dir.to_string_lossy().to_string();

    // ===== Descarga y conversión a MP3 =====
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

    // ===== Lectura del resultado y limpieza temporal =====
    let bytes =
        std::fs::read(&ruta_salida).map_err(|e| format!("Error al leer el archivo generado: {e}"))?;
    let _ = std::fs::remove_file(&ruta_salida);

    Ok(AudioDescargado {
        titulo,
        duracion_segundos,
        bytes,
    })
}

/// Administra la salida y los controles de reproducción de audio.
pub struct Reproductor {
    _stream: rodio::MixerDeviceSink,
    player: Player,
}

impl Reproductor {
    /// Abre el dispositivo de audio predeterminado y crea el reproductor.
    pub fn nuevo() -> Result<Self, String> {
        let stream = DeviceSinkBuilder::open_default_sink()
            .map_err(|e| format!("No se pudo abrir el dispositivo de audio: {e}"))?;
        let player = Player::connect_new(stream.mixer());
        Ok(Self {
            _stream: stream,
            player,
        })
    }

    /// Ajusta el volumen entre silencio y nivel máximo.
    pub fn set_volume(&self, volumen: f32) {
        self.player.set_volume(volumen.clamp(0.0, 1.0));
    }
    /// Busca una posición en segundos dentro de la pista actual.
    /// Devuelve un error cuando el formato no permite buscar.
    pub fn buscar(&self, segundos: f64) -> Result<(), String> {
        use std::time::Duration;
        self.player
            .try_seek(Duration::from_secs_f64(segundos.max(0.0)))
            .map_err(|e| format!("Seek falló: {e}"))
    }

    /// Decodifica y reproduce audio MP3 almacenado en memoria.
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

    /// Pausa la reproducción actual.
    pub fn pausar(&self) {
        self.player.pause();
    }

    /// Reanuda la reproducción pausada.
    pub fn reanudar(&self) {
        self.player.play();
    }

    /// Detiene la reproducción y vacía la cola de audio.
    pub fn detener(&self) {
        self.player.stop();
    }

    /// Indica si el reproductor terminó todo el audio en cola.
    pub fn esta_vacio(&self) -> bool {
        self.player.empty()
    }
}