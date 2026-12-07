# RustTune

Reproductor de audio de escritorio en Rust, con una interfaz inspirada en Winamp. Permite reproducir audio desde una URL, administrar una biblioteca y listas de reproducción, y sincronizar la escucha con otras personas mediante sesiones compartidas.

## Funciones

- Reproducción de audio desde URL, con controles de pausa, búsqueda, volumen, reproducción aleatoria y repetición.
- Descarga y conversión a MP3 mediante `yt-dlp` y `ffmpeg`. La aplicación prepara estas herramientas automáticamente y necesita conexión a internet para descargarlas.
- Biblioteca y listas de reproducción respaldadas por MongoDB.
- Cuentas, invitaciones y sesiones compartidas respaldadas por Supabase y un servidor WebSocket.
- Servidor WebSocket local para sesiones en el mismo equipo, o conexión a un servidor remoto mediante `wss://`.

MongoDB y Supabase son opcionales para la reproducción desde URL. Sin ellos se puede reproducir audio localmente, pero no se podrán usar las funciones que dependen de esos servicios.

## Requisitos

- Rust y Cargo (canal estable).
- Conexión a internet para descargar las herramientas multimedia y obtener audio desde una URL.
- Un dispositivo de salida de audio.
- MongoDB y Supabase solo si se quieren usar la biblioteca, las listas, las cuentas o las sesiones compartidas.

## Ejecutar desde el código fuente

En la carpeta del proyecto:

```powershell
cargo run
```

En el primer inicio, RustTune descarga `yt-dlp` y `ffmpeg`. En Windows, los binarios y archivos de trabajo se guardan en `%LOCALAPPDATA%\RustTune`; la configuración de servicios se lee primero desde `%LOCALAPPDATA%\RustTune\.env` y, si no existe, desde `.env` en la carpeta del proyecto.

Para configurar servicios durante el desarrollo, copia `.env.example` a `.env` y completa solo los valores que vayas a utilizar:

```dotenv
MONGODB_URI=
SUPABASE_URL=
SUPABASE_ANON_KEY=
RUSTTUNE_WS_URL=ws://127.0.0.1:3000
RUSTTUNE_WS_PORT=3000
```

- `MONGODB_URI`: conexión a MongoDB, necesaria para el catálogo y las listas.
- `SUPABASE_URL` y `SUPABASE_ANON_KEY`: proyecto Supabase, necesario para cuentas e invitaciones.
- `RUSTTUNE_WS_URL`: URL del servidor de sesiones. Por defecto se usa el servidor local.
- `RUSTTUNE_WS_PORT`: puerto del servidor WebSocket local (por defecto `3000`).

No guardes credenciales reales en el repositorio ni las incluyas en paquetes públicos. Para la configuración de una instalación de Windows, despliegue y notas de seguridad, consulta [DEPLOYMENT.md](DEPLOYMENT.md).

## Servidor WebSocket

La aplicación inicia el servidor local automáticamente cuando se usa el modo local. También se puede ejecutar por separado:

```powershell
$env:PORT = "3000"
cargo run -- --websocket-server
```

El servidor escucha en `0.0.0.0` y expone `GET /health` para comprobaciones de disponibilidad. Para sesiones a través de internet, despliega el servidor detrás de un proxy TLS y configura el cliente con una URL `wss://`. El modo `LOCAL` solo conecta instancias del mismo equipo.

Para crear una imagen Docker del servidor:

```powershell
docker build -t rusttune-ws .
docker run --rm -p 3000:3000 `
  -e "SUPABASE_URL=$env:SUPABASE_URL" `
  -e "SUPABASE_ANON_KEY=$env:SUPABASE_ANON_KEY" `
  -e PORT=3000 rusttune-ws
```

Consulta [DEPLOYMENT.md](DEPLOYMENT.md) antes de publicar un servidor: incluye los pasos de configuración y las advertencias de seguridad para Supabase.

## Paquete de Windows

Desde PowerShell, en la raíz del proyecto:

```powershell
.\packaging\windows\build-package.ps1
```

El ZIP generado se guarda en `dist\` y contiene la aplicación lista para ejecutar. Quien la instale no necesita Rust ni Cargo; la primera ejecución sí requiere internet para preparar `yt-dlp` y `ffmpeg`.
