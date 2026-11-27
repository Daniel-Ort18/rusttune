// src/media.rs
use rodio::{Decoder, DeviceSinkBuilder, Player};
use std::io::Cursor;
use std::process::Command;
use std::sync::Arc;

pub struct AudioDescargado {
    pub titulo: String,
    pub bytes: Vec<u8>,
}

pub fn descargar_audio(url: &str) -> Result<AudioDescargado, String> {
    // 1. Obtener el título (rápido, no descarga nada)
    let titulo_output = Command::new("yt-dlp")
        .args(["--get-title", url])
        .output()
        .map_err(|e| format!("No se pudo ejecutar yt-dlp (¿está en el PATH?): {e}"))?;

    let titulo = String::from_utf8_lossy(&titulo_output.stdout).trim().to_string();
    if titulo.is_empty() {
        let stderr = String::from_utf8_lossy(&titulo_output.stderr);
        return Err(format!("yt-dlp no devolvió título. Detalles: {stderr}"));
    }

    // 2. Ruta temporal única para el archivo MP3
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

    // 3. Ejecutar yt-dlp con los flags que FUERZAN la conversión a MP3 real
    let output = Command::new("yt-dlp")
        .args([
            "-x",                     // Extraer solo audio
            "--audio-format", "mp3",  // Convertir a MP3 usando ffmpeg
            "--audio-quality", "0",   // Mejor calidad
            "-o", &ruta_str,          // Ruta de salida
            url,
        ])
        .output()
        .map_err(|e| format!("Error al ejecutar yt-dlp: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let _ = std::fs::remove_file(&ruta_salida);
        return Err(format!("yt-dlp falló: {stderr}"));
    }

    // 4. Leer los bytes del MP3 generado
    let bytes = std::fs::read(&ruta_salida)
        .map_err(|e| format!("Error al leer el archivo generado: {e}"))?;

    // 5. Limpiar el archivo temporal
    let _ = std::fs::remove_file(&ruta_salida);

    Ok(AudioDescargado { titulo, bytes })
}

pub struct Reproductor {
    _stream: rodio::MixerDeviceSink,
    player: Player,
}

impl Reproductor {
    pub fn nuevo() -> Result<Self, String> {
        let stream = DeviceSinkBuilder::open_default_sink()
            .map_err(|e| format!("No se pudo abrir el dispositivo de audio: {e}"))?;
        let player = Player::connect_new(stream.mixer());
        Ok(Self { _stream: stream, player })
    }

    pub fn reproducir(&self, bytes: &[u8]) -> Result<(), String> {
        let datos: Arc<[u8]> = Arc::from(bytes);
        let cursor = Cursor::new(datos);
        let source = Decoder::new(cursor).map_err(|e| format!("Error al decodificar audio: {e}"))?;
        self.player.stop();
        self.player.append(source);
        self.player.play();
        Ok(())
    }

    pub fn pausar(&self) { self.player.pause(); }
    pub fn reanudar(&self) { self.player.play(); }
    pub fn detener(&self) { self.player.stop(); }
    pub fn esta_vacio(&self) -> bool { self.player.empty() }
}