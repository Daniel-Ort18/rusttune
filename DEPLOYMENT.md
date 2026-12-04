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

## Sesiones compartidas en cloud

El servidor WebSocket puede ejecutarse como contenedor. Escucha en `0.0.0.0:$PORT`; configura un proxy TLS en el proveedor y, en cada escritorio, `RUSTTUNE_WS_URL=wss://<dominio-publico>`. `ws://` solo se acepta para localhost.

En la pestaña **Cuenta** también se puede elegir `LOCAL` (servidor integrado en este equipo) o `DOMINIO` e introducir la URL `wss://` del servidor público. La selección se aplica al crear o aceptar una sesión y no se conserva al cerrar la aplicación. `LOCAL` solo conecta instancias en el mismo equipo.

La ruta `GET /health` devuelve `ok` para las comprobaciones de disponibilidad del proveedor.

Construye localmente:

```powershell
docker build -t rusttune-ws .
docker run --rm -p 3000:3000 `
  -e "SUPABASE_URL=$env:SUPABASE_URL" `
  -e "SUPABASE_ANON_KEY=$env:SUPABASE_ANON_KEY" `
  -e PORT=3000 rusttune-ws
```

En un servicio cloud, usa el `Dockerfile`, define `SUPABASE_URL`, `SUPABASE_ANON_KEY` y el `PORT` del proveedor, y habilita HTTPS/WSS en el dominio público. El despliegue real requiere elegir proveedor y tener acceso a la cuenta; no se ha publicado ningún servicio desde este repositorio.

**Antes de publicar, elimina el bloque anónimo de desarrollo del SQL.** La anon key se distribuye con el escritorio y no es un secreto; las políticas de desarrollo permitirían a cualquiera modificar sesiones:

```sql
DROP POLICY IF EXISTS dev_users_all_anon ON public.users;
DROP POLICY IF EXISTS dev_sessions_all_anon ON public.shared_sessions;
REVOKE ALL ON TABLE public.users FROM anon;
REVOKE ALL ON TABLE public.shared_sessions FROM anon;
```

No uses la clave `service_role` en el cliente ni en el servidor. Las cuentas antiguas sin una identidad Auth vinculada deben migrarse manualmente tras verificar a sus propietarios; no se asocian automáticamente.

## Reproducción sin bases de datos

MongoDB se requiere para el catálogo y las listas, no para reproducir una URL. Sin conexión a MongoDB ni Supabase, el reproductor todavía puede descargar y reproducir audio localmente; necesita internet y yt-dlp/ffmpeg. Si MongoDB está desconectado, RustTune no guarda esa reproducción.
