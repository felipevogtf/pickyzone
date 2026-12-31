<p align="center">
  <img src="docs/images/social-preview.png" alt="PickyZone, comparte una parte de una pantalla ultra ancha en una llamada, se abre con Win + Shift + Z" width="820">
</p>

<h1 align="center">PickyZone: comparte una parte de tu pantalla en Windows 11</h1>

<p align="center">
  Presiona <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>Z</kbd>, elige una zona y la llamada ve solo eso.<br>
  Hecha para monitores ultra anchos, donde compartir la pantalla completa deja todo muy chico para los demás.
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="Licencia MIT"></a>
  <img src="https://img.shields.io/badge/Windows-11-0078D4" alt="Windows 11">
  <img src="https://img.shields.io/badge/built_with-Rust-b7410e" alt="Rust">
</p>

<p align="center">
  <a href="#instalación">Instalar</a> ·
  <a href="#compartir-una-zona">Compartir una zona</a> ·
  <a href="#preguntas-frecuentes">Preguntas frecuentes</a> ·
  <a href="README.md">English</a>
</p>

## Qué hace

- **Se abre donde estés** con un atajo que puedes cambiar.
- **Izquierda, centro o derecha** con una tecla, o arrastra para compartir cualquier parte de la pantalla.
- **Una ventana normal para la llamada:** comparte una ventana llamada **Zona compartida**, así que no necesita complementos ni cámara virtual.
- **Tus controles son tuyos:** el borde y los botones alrededor de la zona no salen en lo que ven los demás.
- **Pausa** cuando necesites mirar otra cosa. Los demás se quedan con la última imagen.
- **Se ve como Windows**, con su modo claro u oscuro y su color de énfasis.
- **En español e inglés,** según el idioma de Windows o el que elijas.
- **Liviana:** unos 2 MB de memoria y nada de CPU mientras espera. El selector abre en unos 50 ms. Ver [las mediciones](docs/architecture.md#performance).

<table>
  <tr>
    <td align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/settings-dark.png">
        <img src="docs/images/settings-light.png" alt="Ajustes con los dos atajos, el inicio con Windows y el idioma" width="300">
      </picture><br>Ajustes
    </td>
    <td align="center">
      <picture>
        <source media="(prefers-color-scheme: dark)" srcset="docs/images/language-dark.png">
        <img src="docs/images/language-light.png" alt="La vista de idioma, con Automático, Español y English" width="300">
      </picture><br>Idioma
    </td>
  </tr>
</table>

<sub>Las capturas muestran la app en inglés.</sub>

## Instalación

1. Abre [Releases](https://github.com/felipevogtf/pickyzone/releases) y descarga `PickyZone_x.y.z_x64-setup.exe`.
2. Ejecútalo. Se instala solo para tu usuario, sin permisos de administrador.
3. El instalador no está firmado, así que Windows puede mostrar «Windows protegió su PC». Si confías en el proyecto, elige **Más información** y **Ejecutar de todas formas**.
   También puedes [compilarlo tú](#desarrollo).

Queda en la bandeja del sistema. Para tenerla siempre, activa **Iniciar con Windows** en sus ajustes.

Para actualizarla, ejecuta el instalador nuevo: tus ajustes se mantienen. Para desinstalarla, ve a **Configuración > Aplicaciones > Aplicaciones instaladas** en Windows; eso también borra sus ajustes.

## Compartir una zona

1. Presiona <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>Z</kbd>, o haz clic en el icono de la bandeja.
2. Elige **Izquierda**, **Centro** o **Derecha**, o arrastra sobre la parte que quieras.
3. En tu llamada, elige compartir una **ventana** y selecciona **Zona compartida**.

Un borde marca lo que se está compartiendo. Los botones de al lado pausan, cambian la zona, la mueven o dejan de compartir. Para moverla, mantén apretado el botón de las cuatro flechas y arrastra: los demás ven la última imagen hasta que sueltas, y <kbd>Esc</kbd> la devuelve a su lugar. Puedes cambiar o mover la zona sin volver a compartir en la llamada.

## Atajos de teclado

| Tecla | Acción |
|---|---|
| <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>Z</kbd> | Abrir o cerrar el selector de zona. Mientras tanto se sigue compartiendo |
| <kbd>Win</kbd> + <kbd>Shift</kbd> + <kbd>X</kbd> | Pausar o reanudar |

En el selector:

| Tecla | Acción |
|---|---|
| <kbd>1</kbd> <kbd>2</kbd> <kbd>3</kbd> o clic | Compartir la zona izquierda, centro o derecha |
| <kbd>←</kbd> <kbd>→</kbd> y <kbd>Enter</kbd> | Moverse entre zonas y compartir una |
| Arrastrar | Compartir cualquier parte. Mantén <kbd>Shift</kbd> para que sea 16:9 |
| <kbd>Supr</kbd> | Dejar de compartir |
| <kbd>Esc</kbd> | Cerrar el selector |

## Ajustes

Haz clic derecho en el icono de la bandeja y elige **Ajustes…**. Los cambios se guardan al instante.

| Ajuste | Qué hace |
|---|---|
| Elegir zona, Pausar | Elige **Cambiar** y presiona las teclas nuevas. Necesita `Win`, o dos entre `Ctrl`, `Alt` y `Shift`. `Ctrl` o `Alt` solos sirven únicamente con `F1` a `F24`, menos `Alt` + `F4` |
| Iniciar con Windows | Abre PickyZone en la bandeja cuando inicias sesión. Viene apagado |
| Idioma | **Automático** sigue a Windows: español si Windows está en español, inglés con cualquier otro idioma. También puedes elegir uno |

Si una combinación ya está ocupada, o escribe un carácter con `AltGr`, no se acepta y la fila dice por qué.

## Privacidad

- Sin cuenta, sin telemetría y sin conexión a internet. La imagen va solo a la ventana que compartes.
- No se graba ni se guarda nada en el disco.
- Mientras grabas un atajo nuevo, y solo entonces, PickyZone escucha el teclado para saber qué teclas presionas. Ignora lo que se escribe en otras ventanas.
- Los ajustes quedan en tu PC, en el registro, en `HKCU\Software\PickyZone`.

El texto completo está en la [política de privacidad](PRIVACY.es.md).

## Preguntas frecuentes

**El atajo no hace nada.** Puede que otra app lo esté usando. Abre **Ajustes…** desde el icono de la bandeja y elige otro.

**No veo «Zona compartida» en la llamada.** Elige primero la zona: la ventana existe solo mientras compartes. Después búscala entre las ventanas, no entre las pantallas.

**¿Qué ven los demás en pausa?** La última imagen antes de pausar. Elegir otra zona termina la pausa; moverla, no.

**¿Puedo compartir un monitor en vertical?** Todavía no. PickyZone te avisa si el monitor está girado.

**¿Funciona con un lector de pantalla?** El menú de la bandeja sí. El panel de ajustes se usa con el teclado, pero los lectores todavía no lo leen.

**¿Cómo la cierro por completo?** Clic derecho en el icono de la bandeja y **Salir**.

**¿Funciona en Windows 10, macOS o Linux?** Está hecha y probada solo en Windows 11.

## Desarrollo

Necesitas Rust estable y las Visual Studio C++ Build Tools.

```powershell
git clone https://github.com/felipevogtf/pickyzone.git
cd pickyzone
cargo build --release
.\target\release\pickyzone.exe
```

| Comando | Para qué |
|---|---|
| `cargo run` | Una versión de depuración |
| `scripts\check.ps1` | Formato, lint y pruebas. Necesita PowerShell 7 |
| `scripts\icon.ps1` | Dibuja `assets\icon.ico` y las imágenes del paquete de la Store |
| `scripts\installer.ps1` | Crea el instalador. Necesita PowerShell 7 e [Inno Setup 6](https://jrsoftware.org/isinfo.php) |
| `scripts\msix.ps1` | Crea el paquete para Microsoft Store. Necesita PowerShell 7 y el SDK de Windows |
| `cargo run --release --example window_check` | Comparte una zona, captura su ventana como lo haría una llamada y cuenta los cambios que llegan |

PickyZone está hecha con Rust y la API de Windows, sin vista web. La estructura y sus razones están en [docs/architecture.md](docs/architecture.md), en inglés.

## Licencia

[MIT](LICENSE) © Felipe Vogt. Las licencias de lo que incluye están en [THIRD_PARTY_LICENSES.txt](THIRD_PARTY_LICENSES.txt), en inglés.

PickyZone es un proyecto independiente, sin relación con Microsoft. Del autor de [StickyPicky](https://github.com/felipevogtf/stickypicky), un panel de stickers y GIF para Windows 11.
