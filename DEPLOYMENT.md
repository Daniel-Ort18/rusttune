# Distribución de RustTune para Windows

## Crear el paquete

Desde la raíz del proyecto, ejecuta:

```powershell
.\packaging\windows\build-package.ps1
```

El archivo `dist\RustTune-<version>-windows-x64.zip` contiene la aplicación lista para ejecutar. La compilación requiere Rust y Cargo; los usuarios finales no los necesitan.

## Ejecutar

Extrae el ZIP y abre `rusttune.exe`. La primera ejecución necesita conexión a internet para descargar yt-dlp y ffmpeg. RustTune guarda esos binarios y sus archivos de trabajo en `%LOCALAPPDATA%\RustTune`, sin escribir en la carpeta de instalación.

## Servicios opcionales

MongoDB y Supabase requieren configuración propia. Copia `.env.example` a `%LOCALAPPDATA%\RustTune\.env`, completa sus valores y reinicia la aplicación. No incluyas credenciales reales en paquetes distribuidos.
