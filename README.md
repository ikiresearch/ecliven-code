# Ecliven Code

Agente de codigo con IA en terminal construido en Rust.

## Caracteristicas base

- **Multi-proveedor unificado (`LlmProvider`)**:
  - APIs: Ecliven Gateway, Anthropic (Claude), OpenAI y compatibles (OpenRouter, DeepSeek, Groq), Ollama local
  - **CLIs externos conectados (`/connect`)**: `codex`, `agy`, `claude`, `opencode`, `gemini` y cualquier CLI personalizado (`/connect custom <cmd>`) sin necesitar API keys adicionales
- **Herramientas de codigo con sandbox al workspace**:
  - `read_file`, `write_file`, `edit_file` (con preview de diff unificado antes de escribir)
  - `list_dir`, `search_files` (glob), `grep_content` (regex)
  - `apply_patch` (edita, crea, mueve y borra varios archivos en un solo parche con un formato propio de bloques `*** Begin Patch`)
  - `run_command` (ejecucion de comandos con timeout configurable y sandbox del sistema operativo)
- **Instrucciones de proyecto (`AGENTS.md`)**: se cargan `~/.config/ecliven-code/AGENTS.md` y un `AGENTS.md` (o `AGENTS.override.md` / `CLAUDE.md`) por carpeta, desde la raiz del repo hasta el workspace (max. 32 KiB)
- **Sesiones guardadas (JSONL)** en `<data dir>/ecliven-code/sessions/` (o `ECLIVEN_SESSIONS_DIR`): `ecliven sessions`, `ecliven resume [id]`, `--resume <id|last>`, `/sessions`, `/resume`
- **Compactacion de contexto**: automatica al llegar a `auto_compact_percent` (80% por defecto) y manual con `/compact`
- **Checkpoints**: antes de cada edicion se guarda el estado de los archivos; `/undo` revierte el ultimo turno y `/checkpoints` los lista
- **Cliente MCP** (stdio y HTTP streamable): las herramientas aparecen como `mcp__<servidor>__<tool>`; `ecliven mcp` o `/mcp` las lista
- **Politicas de aprobacion**: `ask` (default), `auto-edit`, `auto-all`
- **Modo Swarm con dos apartados aislados**:
  - **Swarm: Code (Best-of-3 -> CHIEF)** (`--swarm code` / `/swarm code`): 3 codificadores independientes (`[CLEAN]`, `[PERF]`, `[ROBUST]`) resuelven la misma tarea en paralelo y un Agente Mayor (`[CHIEF]`) evalua y combina lo mejor de cada uno en una sola solucion optima.
  - **Swarm: Security (2 modos defensivos)** (`--swarm security-defense` / `--swarm security-threat`):
    - **Defensa (Codigo/Carpeta)** (`/swarm security defense [carpeta]`): audita una carpeta o codigo fuente con `[SURFACE]` + `[AUDIT]` (OWASP/CWE) + `[PATCH]` -> `[DEFENSE LEAD]`.
    - **Threat Model & Hardening** (`/swarm security threat [carpeta]`): modelado `[STRIDE]` + `[CONFIG]` (dependencias/CI) + `[BLUETEAM]` -> `[SEC ARCHITECT]`.
  - Pestanas separadas (`F2`), selector **Swarm Hub** (`F3` o `/swarm`), cambio de sub-modo de seguridad (`F4`) y foco por carpeta (`/scope <carpeta>` o `--scope <carpeta>`).
- **TUI en Ratatui con atajos estandar (`Ctrl+tecla`)** y modo headless (`--prompt`)

## Instalacion rapida

### Windows (PowerShell)

```powershell
irm https://ecliven.com/code/install.ps1 | iex
```

Una vez instalado, solo escribe en cualquier terminal:

```powershell
ecliven
```

Para actualizar rapidamente a la ultima version:

```powershell
ecliven update
```

*(Tambien te avisa automaticamente al abrir la TUI cuando hay una nueva version y puedes ejecutar `/update` desde el chat.)*

Para desinstalar:

```powershell
$env:ECLIVEN_UNINSTALL = "1"; irm https://ecliven.com/code/install.ps1 | iex
```

### macOS / Linux

```sh
curl -fsSL https://ecliven.com/code/install.sh | sh
```

### Como funciona

`https://ecliven.com/code/install.ps1` y `https://ecliven.com/code/install.sh` redirigen al instalador del ultimo release en GitHub. `https://ecliven.com/code/install` elige solo: PowerShell recibe `install.ps1` y `curl`/`wget` reciben `install.sh`.

Si el dominio no responde, usa GitHub directamente:

```text
https://github.com/ikiresearch/ecliven-code/releases/latest/download/install.ps1
https://github.com/ikiresearch/ecliven-code/releases/latest/download/install.sh
```

`install.ps1` descarga los binarios compilados y valida su `SHA256SUMS.txt` automaticamente desde GitHub Releases (`ikiresearch/ecliven-code`).

## Configuracion rapida (desarrollo local)

1. Copia `.env.example` a `.env` y agrega tu API key (o usa Ollama local):

```bash
cp .env.example .env
```

2. Ejecuta en modo interactivo (TUI):

```bash
cargo run
```

3. O en modo de un solo turno (headless):

```bash
cargo run -- --provider ollama --model qwen2.5-coder:14b --prompt "Resume la estructura del proyecto"
```

## Ecliven Gateway

Guarda tu clave de Gateway en la variable de entorno `ECLIVEN_API_KEY`. Para usarlo por defecto, define también `ECLIVEN_PROVIDER=gateway`. El cliente usa `https://gateway.ecliven.com/v1` y envía el modelo `ecliven/auto` para que el servidor elija la ruta.

```bash
ecliven --provider gateway models
ecliven --provider gateway
```

En una sesión abierta, usa `/provider gateway` y después `/model` para consultar el catálogo. Puedes elegir un identificador completo con `/model anthropic/claude-sonnet-4` si está disponible. Para volver al enrutamiento automático, usa `/model ecliven/auto`. Si el catálogo está vacío o falla la consulta, el selector muestra `ecliven/auto` como alternativa local. Su disponibilidad depende de la configuración del servidor.

Para una instalación propia, configura `base_url` con el sufijo `/v1` en `[providers.gateway]` en tu `config.toml`. En el router y en Swarm utiliza referencias como `gateway/ecliven/auto`. Para búsqueda semántica usa `gateway/<id-del-modelo-de-embeddings>` con un modelo de embeddings habilitado en el servidor.

## Atajos de teclado

| Atajo | Accion |
|---|---|
| `Enter` | Enviar prompt |
| `Ctrl+J` / `Shift+Enter` | Insertar salto de linea |
| `Ctrl+V` | Pegar una imagen o texto desde el portapapeles |
| `Alt+V` | Adjuntar una imagen del portapapeles |
| `Ctrl+U` | Limpiar el texto y las imágenes pendientes |
| `Ctrl+L` | Limpiar historial de conversacion |
| `PgUp` / `PgDn` / Rueda | Hacer scroll en la conversacion |
| `Up` / `Down` | Navegar historial de prompts |
| `F2` | Cambiar de pestana (`Chat` -> `Swarm: Code` -> `Swarm: Security`) |
| `F3` | Abrir Swarm Hub (selector separado de Codigo y Ciberseguridad) |
| `F4` | Alternar sub-modo de Seguridad (`Defensa` <-> `Threat Model`) |
| `F5` | Instalar actualizacion disponible inmediatamente |
| `F6` | Abrir selector de carpeta de trabajo |
| `Ctrl+P` / `F7` | Abrir selector interactivo de modelos con buscador |
| `F1` | Mostrar/ocultar ayuda |
| `Ctrl+Q` | Salir |

## Comandos slash en el chat

- `/connect` | `/connect codex|agy|claude|opencode|gemini|custom <cmd>`
- `/models` / `/model` (abre el selector automatico de modelos)
- `/swarm` | `/swarm code [carpeta]` | `/swarm security defense|threat [carpeta]` | `/swarm off`
- `/scope <carpeta|off>`
- `/setup` | `/folder` | `/telemetry <on|off>`
- `/update [check]`
- `/provider <nombre>`
- `/model <conector/modelo>` (por ejemplo `/model codex/gpt-5` o `/model opencode/model1`) cambia de conector y modelo a la vez; `/model <modelo>` cambia solo el modelo del conector activo. En OpenRouter y Ecliven Gateway, `openai/gpt-4o` conserva el conector activo.
- `/approval <ask|auto-edit|auto-all>`
- `/sandbox [read-only|workspace-write|danger-full-access]`
- `/compact`
- `/undo` (alias `/revert`) | `/checkpoints`
- `/sessions` | `/resume [id|last]`
- `/mcp`
- `/router [on|off]` | `/saver [on|off]` | `/swarm-models`
- `/memory [search <q>|add [--user] <texto>|forget <id>|confirm <id>|stale]`
- `/trust [yes|deny|revoke|status]`
- `/index [rebuild]` | `/tasks` | `/goal [<texto>|done|clear]` | `/workflow [on|off]`
- `/queue [clear|pop]` (muestra o limpia mensajes en cola)
- `/status`
- `/clear`
- `/help`
- `/quit`

## Modos de trabajo en Chat

Usa un proveedor por API como `/provider gateway` u Ollama para que Ecliven controle las herramientas. Los modos de inspección, Auto, Goal y los turnos con Remote activo excluyen los CLI externos. Plan, Spec, Review y Background investigan en sesiones independientes de solo lectura, sin shell ni MCP.

| Modo | Ejemplo | Comportamiento |
| --- | --- | --- |
| Plan | `/plan Mejora el inicio de sesión` | Escribe comentarios para ajustar la propuesta. Usa `/plan approve` para implementarla con los permisos vigentes o `/plan cancel` para descartarla. |
| Spec | `/spec Recuperar contraseña` | Guarda requisitos, diseño, tareas y criterios de aceptación en Markdown. La última especificación sustituye a la anterior en los datos locales del proyecto. Consúltala con `/spec show` e impleméntala con `/spec run`. |
| Auto | `/auto on` | Permite reemplazos puntuales en archivos de código y documentación habituales, con un límite de 60 líneas y 4096 bytes por fragmento. Pide permiso para comandos, archivos nuevos y otros cambios. `/auto off` restaura la política configurada. |
| Goal | `/goal run Corrige el inicio de sesión -- cargo test login` | Pide aprobación para ejecutar el comando indicado tras cada intento. Solo marca el objetivo como verificado si el comando pasa. Se detiene tras tres intentos o al rechazar la verificación. |
| Review | `/review Busca regresiones de permisos` | Revisa los cambios locales frente a HEAD, incluidos los preparados. Añade archivos nuevos al índice para incluirlos. Envía al modelo hasta 48 KB del diff y avisa si lo recorta. |
| Background | `/background Localiza las pruebas de sesión` | Investiga una tarea mientras sigues en el chat. Usa `/background status` o `/background cancel`. Requiere mantener abierto el editor. |
| Remote | `/remote on` | Muestra la dirección local y una clave privada para consultar el chat, enviar texto y aprobar o rechazar acciones desde un navegador. |

### Conexión desde el móvil

1. Ejecuta `/remote on` en Chat. El servidor solo escucha en `127.0.0.1`. Guarda la clave en privado porque da acceso a la conversación y a las aprobaciones.
2. En el cliente SSH del móvil, reenvía el puerto local 8787 al puerto indicado por el editor. El comando equivalente es `ssh -N -L 8787:127.0.0.1:PUERTO usuario@equipo`. Sustituye `PUERTO` y el destino SSH.
3. Abre `http://127.0.0.1:8787` en el móvil e introduce la clave. Revisa cada solicitud antes de aprobarla. Los comandos con barra, las imágenes y las respuestas a preguntas interactivas se gestionan en la terminal.
4. Usa `/remote off` para revocar la clave y cierra el túnel. El editor debe permanecer abierto durante la conexión.

## Interaccion: preguntas, cola de mensajes y mouse

- **Preguntas del agente (`ask_user`):** cuando el agente tiene dudas o necesita una decision, abre un modal con opciones (seleccion unica o multiple) y un campo para escribir una respuesta personalizada. Puedes elegir haciendo clic, pulsando `1-9`, usando flechas o escribiendo directamente. En modo CLI sin interfaz, pregunta por consola.
- **Mensajes en cola:** mientras el agente trabaja, puedes escribir y pulsar `Enter` para encolar mensajes de seguimiento. Se ejecutan automaticamente en orden al terminar el turno actual. Encima del prompt aparece la barra de cola con `[Clear queue]`, y puedes gestionarla con `/queue`, `/queue pop` o `/queue clear`.
- **Soporte de mouse en la terminal:** puedes hacer clic en las opciones de preguntas, botones de aprobacion (`Approve` / `Deny`), pestanas de la barra superior, lista de modelos, tarjetas de Swarm Hub, asistente inicial y `[Clear queue]`. La rueda del mouse desplaza el historial o las listas abiertas.

## Autocompletado, imagenes y skills

- **Autocompletado:** al escribir `/` aparece la lista de comandos; `Tab` completa el comando y sus argumentos (`/swarm red` → `/swarm red-eclipse`, `/model cod` → `/model codex/`).
- **Pegar capturas.** Copia una imagen y pulsa `Ctrl+V` en el editor. Si la terminal intercepta el atajo, pulsa `Alt+V` o escribe `/image paste` y presiona Enter. El contador indica cuántas imágenes se adjuntarán. Escribe tu pregunta y pulsa Enter para enviarlas. Cada captura se convierte a PNG (máximo 5 MB). El portapapeles debe estar disponible en la máquina que ejecuta Ecliven. Para sesiones SSH puedes usar `/image` con un archivo de la máquina remota. Los CLI externos y Swarm reciben una ruta temporal que se elimina al terminar el turno.
- **Imagenes:** `/image ruta/captura.png` o `@ruta/captura.png` dentro del mensaje adjunta la imagen (png, jpg, gif, webp; maximo 5 MB). Se envia como imagen a los proveedores por API; a los CLI externos y al Swarm se les pasa la ruta. `/image clear` las quita.
- **Skills:** instrucciones reutilizables en `<nombre>/SKILL.md` dentro de `.ecliven/skills/`, `.agents/skills/` o `~/.config/ecliven-code/skills/`. El frontmatter `name` y `description` es opcional. Al modelo solo le llega el nombre y la descripcion de cada skill; el contenido se carga con la herramienta `load_skill` cuando la tarea lo necesita. `/skills` las lista.
## Sandbox de comandos

`run_command` corre dentro de un sandbox del sistema operativo:

| Modo | Escritura permitida |
|---|---|
| `workspace-write` (defecto) | workspace, `/tmp`, `/dev` y `sandbox_writable_roots` |
| `read-only` | solo `/tmp` y `/dev` |
| `danger-full-access` | todo (sin sandbox) |

- Linux: Landlock (kernel 5.13+; si el kernel no lo soporta, avisa y corre sin sandbox). `sandbox_network = false` bloquea TCP (kernel 6.7+).
- macOS: Seatbelt (`sandbox-exec`).
- Windows: aun sin sandbox; el resultado del comando lo indica.

Se cambia con `--sandbox <modo>`, `/sandbox <modo>` o en `.ecliven.toml`.

## Swarm con varios laboratorios, model router y modo ahorro

Los modelos se indican como `proveedor/modelo` (por ejemplo `anthropic/test-model`, `openrouter/vendor/test-model`) y usan las API keys ya configuradas.

- **Swarm multi-modelo:** `[swarm].workers` asigna un modelo a cada especialista por turnos, y `lead` el modelo que sintetiza. Cada agente muestra su modelo en la Swarm Hub. Sin configuracion se usa el modelo activo.
- **Model router:** con `[router].enabled = true`, cada turno se clasifica sin llamar a ningun modelo (dificultad `simple`/`standard`/`complex` y especialidad: security, frontend, backend, data, tests, docs, devops). Se usa el modelo de la especialidad si existe; si no, `cheap`, `standard` o `strong` segun la dificultad. El chat muestra que modelo eligio y por que.
- **Modo ahorro** (`--saver`, `/saver on` o `saver_mode = true`): baja un nivel de modelo (o usa `cheap` si el router esta apagado), limita la respuesta a 2048 tokens, recorta a 4000 caracteres la salida de herramientas que queda en el historial, compacta al 60 % y pide al modelo respuestas cortas y lecturas minimas. En Swarm, los especialistas hacen como maximo 4 iteraciones y usan `cheap` si no hay `[swarm].workers`.

### Router adaptativo

El router aprende del rendimiento real de cada modelo, con estadisticas guardadas en `router-stats.json` dentro del directorio de datos del usuario: tasa de exito de las ultimas 20 llamadas, latencia media, tokens y costo.

- **Salud:** se salta un modelo si esta en enfriamiento (60 s tras un 429, 30 s tras un 5xx o un fallo de red), si su tasa de exito baja del 60 % (con al menos 5 llamadas) o si supera `max_latency_ms`. En ese caso escala al siguiente modelo del orden del tier.
- **Fallback y escalamiento:** cada turno prueba una cadena de modelos: el elegido, los tiers superiores (`standard`, `strong`), `fallbacks` y por ultimo el modelo activo. Ante un 429 o una caida pasa al siguiente modelo; si se excede el contexto, escala a uno mayor. Los errores de autenticacion o de peticion no se reintentan.
- **Presupuestos:** `max_session_usd` y `max_daily_usd` usan los precios de `[router.prices]` (USD por millon de tokens). Al llegar al 80 % el router baja un tier, y al 100 % solo usa modelos sin precio (locales o CLI). Los modelos sin precio configurado no suman costo.
- **Comandos:** `/router` muestra estadisticas, gasto y enfriamientos; `/router reset` borra lo aprendido. `adaptive = false` desactiva el aprendizaje.

```toml
[router]
enabled = true
cheap = "ollama/test-small"
standard = "openai/test-model"
strong = "anthropic/test-large"
fallbacks = ["openrouter/vendor/test-model", "codex/test-model"]
max_daily_usd = 5.0
max_latency_ms = 30000

[router.prices]
"openai/test-model" = { input = 2.5, output = 10.0 }
"anthropic/test-large" = { input = 3.0, output = 15.0 }
```

## Modos de Swarm por equipos

| Modo | Comando | Qué hace |
|---|---|---|
| Competitive | `/swarm competitive` · `--swarm competitive` | 3 candidatos implementan la misma tarea, cada uno en una copia aislada del workspace (sin shell). Ecliven ejecuta la verificación en cada copia, ordena por resultado y tamaño del cambio, y aplica el ganador tras tu aprobación. |
| Collaborative | `/swarm collaborative` · `--swarm collaborative` | Un planificador divide el proyecto por áreas; solo se ejecutan las necesarias, en orden base de datos → backend → frontend → seguridad → testing, cada una con el handoff de las anteriores. |
| Red Eclipse | `/swarm red-eclipse` · `--swarm red-eclipse` | Por ronda: el equipo rojo (solo lectura) mapea rutas de ataque, el azul corrige y añade tests de regresión, y Ecliven ejecuta la verificación. Solo uso defensivo sobre tu propio workspace. |

```toml
[swarm]
verify = "cargo test --quiet"   # si falta se detecta: cargo, npm, go, pytest o make
verify_timeout_secs = 600
rounds = 2                      # Red Eclipse, de 1 a 3
```

- La verificación pasa por la misma política y aprobación que `run_command`; `swarm.verify` de un repo desconocido requiere Workspace Trust.
- Competitive necesita `workspace-write` y parte de una instantánea inmutable: todas las copias salen de ella y los cambios se comparan contra ella. Si un archivo que el ganador modifica cambió en el workspace durante la ejecución, no se aplica nada.
- Solo gana un candidato que pasó la verificación; sin comando de verificación, o si se omite, no se aplica ningún cambio.
- Antes de verificar, los tests existentes y la configuración del runner (`conftest.py`, `pytest.ini`, `Makefile`, `jest.config.*`, `.cargo/`, ...) se restauran desde la instantánea. Cambiar opciones de test en `Cargo.toml`, `package.json` o `pyproject.toml` descalifica al candidato. Los tests nuevos sí se conservan.
- Los backends CLI externos se ejecutan dentro de la copia de cada candidato (`workspace-write`) y en solo lectura para los roles de análisis (planificador, equipo rojo, especialistas de los swarms de código y seguridad).
- En Red Eclipse, si el equipo azul modifica tests existentes o la configuración de tests, la verificación de esa ronda se marca como no confiable.
- En modo ahorro no se llama al modelo líder (el informe es determinista) y Red Eclipse hace 1 ronda.

## Prompt caching

Activado por defecto (`prompt_cache = "5m"` en `.ecliven.toml`; `"1h"` alarga la vida de la cache, `"off"` lo desactiva). Ecliven mantiene estable el prefijo de cada peticion (instrucciones, herramientas e historial) para que el proveedor lo reutilice en el turno siguiente:

| Proveedor | Que hace Ecliven |
|---|---|
| API con breakpoints explicitos | Marca herramientas + instrucciones del sistema y el final de la conversacion (3 de los 4 breakpoints permitidos). `1h` envia `ttl = "1h"`. |
| API OpenAI | La cache es automatica; Ecliven envia una `prompt_cache_key` estable (hash del modelo y las instrucciones) y pide el uso de tokens tambien en streaming. |
| OpenRouter | Breakpoints en instrucciones y ultimo mensaje para modelos que los necesitan (`anthropic/*`, `google/gemini*`); el resto se cachea automaticamente. |
| Ollama y CLIs externos | Sin cambios (gestionan su propia cache). |

`/status` muestra los tokens servidos desde la cache y el porcentaje sobre la entrada. El contador de contexto sigue incluyendo los tokens cacheados.

## Politica de seguridad central

Todas las herramientas pasan por la misma politica antes de ejecutarse:

- `read-only` bloquea `write_file`, `edit_file`, `apply_patch` y las herramientas MCP no confiables, no solo `run_command`.
- Sin sandbox del sistema (Windows): en `workspace-write` cada comando pide aprobacion aunque uses `auto-all`; en `read-only` los comandos se bloquean.
- Las escrituras resuelven symlinks en todos los directorios existentes, rechazan symlinks colgantes y archivos dentro de `.git`, y se hacen con archivo temporal + rename en un directorio verificado.

## Backends CLI externos

- `cli_timeout_secs` (por defecto 900) limita cada ejecucion; al vencer, o al cancelar el turno, se termina el proceso y todos sus hijos.
- El modo de sandbox se traslada a los permisos propios del CLI (`--sandbox` en un backend, `--permission-mode` en otro).
- Con salida JSON se recuperan sus llamadas a herramientas (comandos, cambios de archivos, MCP) y se muestran en la TUI como `external:<herramienta>`.

## Confianza en el workspace

El `.ecliven.toml` de un repositorio puede incluir ajustes que ejecutan codigo o reducen la seguridad.
Esos ajustes quedan desactivados hasta que confies en el workspace:

- `approval_mode` distinto de `ask`;
- `sandbox_mode = "danger-full-access"` y `sandbox_writable_roots`;
- servidores `[mcp_servers]` (inician procesos o conectan a URLs);
- `command` y `base_url` de `[providers.*]` (ejecutan programas o reciben tu API key).

El resto del archivo (modelo, limites, router, modo ahorro, memoria) se aplica siempre. La configuracion
global, las variables de entorno y los flags de la CLI son tuyos y no necesitan confianza.

Al abrir un workspace desconocido, Ecliven lista esos ajustes y pregunta `[y]es / [n]ot now / [d]eny`.
La decision se guarda en `<config>/ecliven-code/trusted_workspaces.json` (o `ECLIVEN_TRUST_FILE`) junto con
una huella de los ajustes: si cambian (por ejemplo, tras un `git pull` que agrega un servidor MCP), vuelve a preguntar.

- TUI: `/trust`, `/trust deny`, `/trust revoke`, `/trust status`.
- CLI: `ecliven trust [--deny|--revoke]`.
- Modo sin interfaz y CI: no pregunta; usa `--trust-workspace` para confiar solo en esa ejecucion.

## Memoria y conocimiento del proyecto

Ecliven guarda el conocimiento de cada proyecto en una base SQLite fuera del repositorio
(`<datos-del-usuario>/ecliven-code/knowledge/`, o `ECLIVEN_KNOWLEDGE_DIR`). Las memorias del usuario
van en `user.db` y se comparten entre proyectos.

**Capas:** instrucciones (`AGENTS.md`), trabajo activo (objetivo y plan), sesiones y tareas
(un registro por turno, sin llamar al modelo), conocimiento del proyecto (memorias con procedencia)
e indice del codigo.

**Vistas del repositorio:**
- indice textual (FTS5 con ranking BM25) por fragmentos de codigo;
- simbolos y relaciones (definiciones e imports) con un analizador ligero por lenguaje;
- busqueda semantica opcional (apagada por defecto y nunca en modo ahorro);
- estado de Git (rama y archivos modificados).

**Frescura:** cada archivo indexado guarda ruta, hash, lenguaje y version del analizador. Antes de cada
consulta se comparan tamano y fecha, y si cambian, el hash; solo se reanaliza lo que cambio. Las memorias
que citan un archivo modificado o borrado quedan marcadas `POSSIBLY STALE`; los renombrados se detectan por
hash y conservan sus memorias. Los embeddings se guardan por hash del fragmento, asi que solo se generan
para contenido nuevo.

**Contexto barato:** cada mensaje lleva un bloque `<project_context>` de 1500 tokens como maximo (600 en
modo ahorro) con la tarea activa, Git, memorias relevantes y referencias `ruta:lineas`, nunca archivos enteros.

**Herramientas del agente:** `code_search`, `find_symbol`, `memory_search`, `memory_save` y `update_plan`

**Comprension de codigo:** Rust, Python, JavaScript/TypeScript y Go se analizan con tree-sitter (los demas lenguajes siguen con reglas ligeras). Cada simbolo guarda su rango de lineas y su contenedor (`Tipo::metodo`), y se indexan las llamadas (con la funcion que las hace) y los usos de tipos. Los imports se resuelven a archivos del workspace.

- `read_symbol`: lee solo el cuerpo de una funcion o tipo, no el archivo entero.
- `find_references`: donde se llama una funcion o se usa un tipo.
- `call_graph`: quien llama a una funcion y a que llama, hasta 3 niveles.
- `impact`: archivos que dependen de un archivo o simbolo y tests probablemente afectados.
- El resumen de contexto incluye los archivos centrales del proyecto (PageRank sobre los imports), salvo en modo ahorro.
(sin aprobacion: no modifican el repositorio). En la CLI: `ecliven index [--rebuild]`.

**Workflow opcional** (`/workflow on`): recuperar contexto, inspeccionar archivos, planificar, aplicar
cambios, verificar, revisar el diff, informar y guardar memoria util.

## Configuracion nueva en `.ecliven.toml`

```toml
sandbox_mode = "workspace-write"   # read-only | workspace-write | danger-full-access
sandbox_network = true
sandbox_writable_roots = ["/home/me/.cargo"]
auto_compact_percent = 80          # 0 desactiva la compactacion automatica
# context_window = 128000          # sobrescribe la ventana del proveedor
saver_mode = false

[swarm]
workers = ["anthropic/test-model-a", "openai/test-model-b", "openrouter/vendor/test-model-c"]
lead = "anthropic/test-model-lead"

[router]
enabled = true
cheap = "ollama/test-small"
standard = "openai/test-medium"
strong = "anthropic/test-large"

[router.specialties]
security = "anthropic/test-large"
frontend = "openrouter/vendor/test-frontend"

[mcp_servers.docs]
command = "npx"
args = ["-y", "@example/mcp-server"]
env = { EXAMPLE_TOKEN = "..." }

[knowledge]
enabled = true                     # brief por turno y herramientas de conocimiento
brief_tokens = 1500                # en modo ahorro el maximo es 600
workflow = false
# embeddings = "ollama/nomic-embed-text"   # opcional: busqueda semantica

[mcp_servers.remoto]
url = "https://example.com/mcp"
headers = { Authorization = "Bearer ..." }
trusted = true                     # sin pedir aprobacion (por defecto se pide como run_command)
```

## Verificacion

```bash
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
cargo deny check
```

Guia completa en [CONTRIBUTING.md](CONTRIBUTING.md).

## Ejecucion en benchmarks (modo desatendido)

Para harnesses de evaluacion o CI sin intervencion humana:

```bash
ecliven --dir /ruta/al/repo \
  --non-interactive \
  --sandbox workspace-write \
  --max-iterations 40 \
  --trajectory /tmp/trajectory.json \
  --prompt "Resuelve el fallo en los tests de autenticacion"
```

- `--non-interactive`: oculta la herramienta `ask_user`, activa aprobacion automatica dentro del sandbox (salvo que pases `--approval`), omite comprobaciones de actualizacion y devuelve codigo de salida distinto de 0 si el turno termina en error.
- `--trajectory <ruta>`: guarda un JSON con proveedor, modelo, duracion, uso de tokens, eventos de herramientas, respuesta final y estado (`success` / `error`).
- `scripts/run-benchmark.sh`: wrapper minimo para invocar Ecliven desde suites de evaluacion externas.

## Seguridad

Reporta vulnerabilidades en privado desde [Security -> Report a vulnerability](https://github.com/ikiresearch/ecliven-code/security/advisories/new), nunca en un issue publico. Alcance, plazos y como verificar un release en [SECURITY.md](SECURITY.md).

## Licencia

Disponible bajo cualquiera de estas licencias, a tu eleccion:

- [Apache License, Version 2.0](LICENSE-APACHE)
- [MIT](LICENSE-MIT)

Salvo que indiques lo contrario, cualquier contribucion que envies para incluirla en el proyecto se licencia de la misma forma, sin terminos adicionales.

### Optional usage telemetry

Telemetry is off by default. Use /telemetry on or the setup wizard to opt in, and /telemetry off to stop. The interactive client sends one session_start event per launch when enabled, or when you opt in during a session. The HTTPS destination is https://gateway.ecliven.com/v1/events. The payload contains a random installation UUID, app version, OS, architecture, event name and UTC timestamp. `session_start` adds the preferred provider, model and approval mode. A `model_usage` event, sent every few minutes and on exit, adds the provider, model and the input, output and cache token counts and number of requests used. Model names that are not plain public identifiers (for example local file paths) are sent as `custom`. It excludes prompts, code, paths, endpoint URLs, account details and credentials. To reset the identifier, close the app and delete telemetry-id next to preferences.toml.
