# Activity Tracker

Plugin de Omarchy que muestra dónde se va tu tiempo, con **ActivityWatch** como
motor de datos. Un watcher propio en Rust, muy liviano, observa la ventana
activa de Hyprland y el estado de inactividad; el panel de Quickshell muestra
tiempo enfocado por app y categoría, línea del día, tendencia de 7 días e
insights.

## Piezas

- `watcher/` — binario Rust `activity-tracker`:
  - `watch`: consulta el socket IPC de Hyprland (sin `hyprctl`, sin tokio, sin
    polling de procesos) y envía heartbeats a `aw-server` en los buckets
    estándar `aw-watcher-window_<host>` (`currentwindow`) y
    `aw-watcher-afk_<host>` (`afkstatus`, usando `ext-idle-notify-v1`).
  - `report`: lee eventos de ActivityWatch, resta el tiempo AFK, aplica las
    reglas de categorías de la config y emite un JSON compacto para QML.
- `Service.qml` + `BarWidget.qml` — plugin de Omarchy (`service` +
  `bar-widget`): widget de barra y panel con detalle.
- `config/config.toml` — categorías por regex (app o título) y ajustes.
- `install.sh` / `uninstall.sh` — construye el watcher, crea la config inicial
  y unidades systemd de usuario. Requiere que `aw-server-rust` ya esté
  instalado (si falta, falla indicando cómo instalarlo).

## Requisitos

- Omarchy con Hyprland.
- Rust (`cargo`) para compilar el watcher.
- `aw-server-rust` para almacenar los datos. Solo hace falta el servidor: no
  necesitas `aw-qt`, la WebUI ni los watchers de Python (nuestra UI los
  sustituye). Si ya hay algo respondiendo en `http://127.0.0.1:5600/api/0/info`,
  el instalador lo reutiliza.

### Instalar `aw-server-rust` antes (obligatorio)

Opción A — compilar solo el servidor, sin WebUI ni `npm` (más rápido):

```bash
git clone --depth 1 https://github.com/ActivityWatch/aw-server-rust.git
cd aw-server-rust
 cargo build --release --bin aw-server
 install -Dm755 target/release/aw-server ~/.local/bin/aw-server
```

El aviso `compiling without webui` es esperado y no afecta: este plugin no usa
la WebUI de ActivityWatch.

Opción B — paquete AUR (compila también la WebUI, tarda bastante más):

```bash
yay -S aw-server-rust-git
```

Si no está en el `PATH`, apunta al binario al ejecutar el instalador:

```bash
AW_SERVER_BIN="$HOME/.local/bin/aw-server" ./install.sh
```

Si no lo instalas tú, `install.sh` busca `aw-server` / `aw-server-rust` en el
`PATH` y en `~/.local/bin`; si no lo encuentra, **falla con un mensaje claro**
recordando instalar `aw-server-rust` (o pasar `AW_SERVER_BIN=/ruta/a/aw-server`).
No instala paquetes automáticamente.

## Instalación

```bash
omarchy plugin add https://github.com/<tu-usuario>/activity-tracker.git --enable
~/.config/omarchy/plugins/felixzsh.activity-tracker/install.sh
omarchy bar put felixzsh.activity-tracker --section right
```

Si ya tenías el repo clonado, ejecuta `./install.sh` desde esta carpeta.
El instalador es idempotente; tras un `git pull`, vuelve a ejecutarlo.

Comprueba que todo corre:

```bash
systemctl --user status activity-tracker-watcher.service
journalctl --user -u activity-tracker-watcher.service -f
curl -s http://127.0.0.1:5600/api/0/buckets/ | jq 'keys'
```

## Uso del widget

- Clic izquierdo: abre/cierra el panel.
- Clic derecho: alterna solo icono / icono + tiempo (se recuerda).
- Clic medio: refresca el reporte ahora.
- El panel se refresca cada 15 s abierto y cada 60 s cerrado.

El panel muestra: tiempo enfocado de hoy, ventana actual, reparto por categoría,
top 6 apps, línea del día (00–24 h), últimos 7 días con su media, sesión más
larga, número de cambios de app y hora pico. El tiempo ausente/AFK se descuenta
del tiempo enfocado.

## Configuración

Archivo: `~/.config/activity-tracker/config.toml`. Los cambios de categorías se
aplican al siguiente `report` (sin reiniciar nada); los de `[general]`
requieren `systemctl --user restart activity-tracker-watcher.service`.

```toml
[general]
server = "http://127.0.0.1:5600"
poll_seconds = 1          # consulta al socket de Hyprland
heartbeat_seconds = 20    # heartbeat a ActivityWatch si nada cambia
idle_seconds = 180        # umbral AFK (0 desactiva)

[fallback]
id = "other"
label = "Other"
color = "#8a8a8a"

[[category]]
id = "development"
label = "Development"
color = "#7aa2f7"
match_apps = ["^code$", "^herdr-app$"]
match_titles = ["(?i)github|gitlab"]

[[category]]
id = "ignored"
ignore = true
match_apps = ["(?i)^(omarchy-.*|hyprlock)$"]
```

Reglas de asignación:

1. Primero se evalúan los `match_titles` (título de ventana) en el orden del
   archivo; gana la primera categoría que coincida. Así una pestaña de GitHub
   en Firefox cuenta como Development y no como Browsing.
2. Si ningún título coincide, se evalúan los `match_apps` (clase/app id).
3. Si nada coincide, se usa `[fallback]`.
4. `ignore = true` excluye ese tiempo de los totales (el tiempo AFK siempre se
   excluye).

Los patrones son regex de Rust; usa `(?i)` para ignorar mayúsculas.

## Datos

- SQLite de ActivityWatch: `~/.local/share/activitywatch/aw-server-rust/sqlite.db`
- Buckets: `aw-watcher-window_<hostname>` y `aw-watcher-afk_<hostname>`, los
  mismos nombres que usa ActivityWatch, así que otras herramientas (WebUI,
  queries) pueden leerlos sin cambios.

## Desarrollo

```bash
cd watcher && cargo test && cargo build --release
node tests/format.test.js
omarchy plugin validate .
ACTIVITY_TRACKER_BIN="$PWD/tests/mock-report.sh" omarchy agent look plugin .
```

`tests/mock-report.sh` imprime un reporte de ejemplo para probar la UI sin
servidor.

## Desinstalación

```bash
./uninstall.sh          # quita watcher, unidades y binario; conserva config y datos
./uninstall.sh --purge  # además borra ~/.config/activity-tracker
```

`aw-server-rust` y la base de datos de ActivityWatch no se eliminan
automáticamente.
