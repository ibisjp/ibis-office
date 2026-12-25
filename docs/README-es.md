<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <b>Español</b> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>La suite ofimática de nueva generación, creada con Rust y la GPU, que abre sus documentos exactamente como los muestra Microsoft Office.</b><br>
  Word (.docx), Excel (.xlsx) y PowerPoint (.pptx): rápida, precisa, en cualquier lugar.
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="Documentos de Word, Excel y PowerPoint abiertos en ibisOffice" width="100%">
</p>

## ¿Qué es ibisOffice?

ibisOffice es una suite ofimática para ver, editar y guardar documentos de Word, Excel y PowerPoint. Está escrita íntegramente en Rust y dibuja todo en la GPU. La misma base de código se ejecuta como aplicación de escritorio en macOS, Windows y Linux, y en el navegador web.

Nuestro objetivo es sencillo: un documento creado en Microsoft Office debe verse igual al abrirlo en ibisOffice. Saltos de línea, saltos de página, bordes de tablas, incluso las marcas de escala de los gráficos: cada parte está diseñada para producir el mismo resultado que Office.

## Primeros pasos

### Descargar la aplicación de escritorio

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="Descargar para Windows" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64 bits)</small><br>
      <small>ARM64: vea el enlace de abajo</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="Descargar para Mac" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 o posterior (Apple silicon)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="Descargar para Linux" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**: descargue y descomprima `ibisOffice-0.8.14-Windows.zip`, y luego ejecute `ibisOffice.exe` en la carpeta `ibisOffice`. En un PC con Windows on ARM (Snapdragon y otros), use de la misma forma [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip).
- **macOS**: descargue y descomprima `ibisOffice-0.8.14-macOS.zip`, y luego mueva `ibisOffice.app` a la carpeta Aplicaciones.
- **Linux**: descargue `ibisOffice-0.8.14-Linux.AppImage`, permita que se ejecute como programa (`chmod +x`) y haga doble clic. Funciona en las principales distribuciones de Linux de escritorio (glibc 2.31 o posterior: Ubuntu, Debian, Fedora, Arch Linux, etc.). No necesita instalación ni FUSE.
  En NixOS, vea [ibisOffice on NixOS](nixos.md) (en inglés).
- **Pruebe la versión web**: abra el [playground](https://ibisjp.github.io/ibis-office/) en su navegador, sin instalar nada (se necesita un navegador con WebGPU). Abra los documentos de ejemplo de Word, Excel y PowerPoint y pruébelos al instante.
- **Registro de cambios**: consulte [CHANGELOG.md](../CHANGELOG.md) para ver las notas de las versiones y las novedades recientes.
- **Vea el vídeo**: una introducción a ibisOffice (YouTube).

  [![Vídeo de introducción a ibisOffice](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **Interfaz de línea de comandos**: para la conversión por lotes sin interfaz a PDF/PNG, la configuración de impresión y la medición del rendimiento, consulte [Opciones de línea de comandos](cli-options.md) (en inglés).
- **MCP**: controle ibisOffice desde herramientas de IA como ChatGPT, Claude Code, Codex, Antigravity y Visual Studio Code. Para la configuración, consulte [MCP](mcp.md) (en inglés).
- **Incrustar la versión web**: colóquela en su propio servidor web y abra documentos desde su sistema, con botones opcionales de Cerrar y Descargar que envían un evento a su página; consulte [Incrustar la versión web](web-embedding.md) (en inglés).

## Objetivos

ibisOffice aspira a ser una suite ofimática de código abierto de categoría mundial.

- **Velocidad y robustez**: código Rust seguro en cuanto a memoria, que abre documentos grandes con rapidez y no se bloquea.
- **Se ve igual que Microsoft Office**: las posiciones del texto, los saltos de línea y de página, las tablas, los gráficos y las formas se dibujan igual que lo hace Office.
- **Archivos que siguen siendo archivos de Microsoft Office**: abra y guarde, y luego vuelva a abrirlos en Office; no se pierde nada del contenido ni del diseño.
- **Cualquier sistema operativo**: la aplicación de escritorio funciona y se ve igual en macOS, Windows y Linux.
- **Velocidad nativa en el navegador**: con WebAssembly y WebGPU, sin necesidad de instalación.
- **Colaboración en tiempo real**: con la edición de servidor, varias personas pueden editar el mismo documento al mismo tiempo.

## Características

### Tres formatos, una sola aplicación

- **Documentos (.docx)**: párrafos y estilos, viñetas y numeración, tablas, columnas, texto vertical, ruby y tipografía de Asia oriental, notas al pie y notas finales, encabezados y pies de página, campos (números de página, tablas de contenido, índices, referencias cruzadas), ecuaciones (OMML, LaTeX, UnicodeMath), formas, imágenes, gráficos, SmartArt, anotaciones a mano alzada, control de cambios y comentarios, combinación de correspondencia, controles de contenido, protección del documento, y conversión de formatos (.doc, .rtf, .odt, .html, .txt, .pdf).
- **Hojas de cálculo (.xlsx)**: más de 500 funciones de hoja de cálculo, matrices dinámicas y desbordamiento, `LET` y `LAMBDA`, referencias estructuradas y 3D, formato condicional (barras de datos, escalas de color, conjuntos de iconos), formatos numéricos (incluidas las eras japonesas y los formatos personalizados), texto enriquecido y guías fonéticas (furigana) dentro de las celdas, autofiltro, ordenación por varias columnas, tablas, tablas dinámicas y gráficos dinámicos, segmentaciones de datos y escalas de tiempo, gráficos 2D/3D y gráficos de Office 2016 y posteriores (cascada, mapa de árbol, sunburst, histograma, Pareto, caja y bigotes, embudo), minigráficos, controles de formulario, anotaciones a mano alzada, validación de datos, Autorrellenar, consolidación, subtotales, Análisis de hipótesis (Buscar objetivo, Tablas de datos, Administrador de escenarios, Hoja de pronóstico, Solver), tablas de datos de Power Query, comentarios en hilo y notas, protección de hojas y libros, y conversión de formatos (.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf).
- **Presentaciones (.pptx)**: patrones de diapositiva, diseños, temas y variantes, tamaños de diapositiva personalizados, secciones, encabezados y pies de página, notas del orador y documentos para el público; formas (las 187 geometrías predefinidas de ECMA-376, operaciones booleanas de combinación, edición de vértices, rotación 3D, bisel y extrusión), WordArt y efectos de texto, ecuaciones, tablas, gráficos, SmartArt, imágenes (recortar a forma, efectos artísticos, quitar el fondo), modelos 3D, vídeo y audio (recorte, fundido, marcadores, subtítulos ocultos), anotaciones a mano alzada, botones de acción y enlaces de zoom; animaciones (entrada, énfasis, salida, trayectorias de movimiento, desencadenantes, pasos de construcción de gráficos y SmartArt), transiciones de diapositiva (incluidas Morph y efectos de sonido), presentaciones y Vista del presentador (doble pantalla, teleprompter, láser y anotaciones con lápiz), presentaciones personalizadas, vista previa de ensayo y grabación, comentarios, comparación de presentaciones, comprobador de accesibilidad, cifrado con contraseña, y conversión y exportación de formatos (.ppt, .odp, .ppsx, .potx, .pdf, .png, .gif animado).
- **Archivos con macros** (.docm, .xlsm, .pptm) también se abren y guardan. En Windows, macOS y Linux, las macros VBA de un libro se pueden ejecutar, editar y depurar después de pulsar **Habilitar macros**; antes no se ejecuta ninguna. Esta función es experimental. Las macros de documentos y presentaciones, y todas las macros en el navegador y en los teléfonos, se conservan tal como están y no se ejecutan.

### Compatibilidad medida, no estimada a ojo

Verificamos la compatibilidad visual mediante mediciones. Para cada función, creamos documentos de prueba y comparamos, píxel a píxel, el PDF que generan Word, Excel y PowerPoint reales con lo que dibuja ibisOffice. Los archivos guardados por ibisOffice se comprueban para que se abran en Office sin necesidad de reparación.

### Una pantalla rápida, dibujada en la GPU

La pantalla se dibuja en la GPU (Metal en macOS, DirectX en Windows, Vulkan en Linux, WebGPU en el navegador), por lo que el desplazamiento, el zoom y el cambio de hojas son fluidos. La interfaz está construida con GPUI, el framework de interfaz creado para el editor de alto rendimiento Zed.

### Escritorio y navegador

El mismo código Rust se ejecuta como aplicación nativa y, como WebAssembly, dentro del navegador.

## Ventajas

- **Una implementación nueva, escrita desde cero en Rust**: sin código heredado de suites ofimáticas antiguas. Segura en memoria, paralela y rápida.
- **Compatibilidad de renderizado garantizada por el proceso**: más de 70.000 pruebas comparan continuamente la salida de ibisOffice con la de Office, píxel a píxel.
- **Cada edición es un «comando»**: todo cambio pasa por un comando que solo contiene identificadores y valores finales. Es la unidad de deshacer y rehacer, y también la unidad que se intercambia con el servidor en la edición colaborativa.
- **Fiel al estándar**: los archivos se leen y escriben siguiendo el estándar internacional de Office Open XML (ECMA-376 / ISO/IEC 29500 / JIS X 4191). Las definiciones integradas, como los contornos de las formas, usan los datos oficiales de ECMA-376 que distribuye Ecma, sin modificar.
- **Nativa para IA, con MCP**: `ibisOffice --mcp` (en Windows, `ibisOffice-mcp.exe`) ejecuta ibisOffice como servidor MCP (Model Context Protocol) (consulte [Usar ibisOffice desde un asistente de IA](mcp.md), en inglés). Un asistente de IA como Claude puede abrir archivos de Word, Excel y PowerPoint, leer y editar su texto, celdas, tablas y diapositivas, deshacer cambios, y guardarlos o exportarlos. Solo se puede acceder a las carpetas que usted permita.
- **Solo componentes aptos para uso comercial**: todas las bibliotecas de las que dependemos tienen licencias que permiten el uso comercial, como Apache-2.0, MIT o BSD. No se usan bibliotecas copyleft (se comprueba en cada cambio con `cargo deny`).

## Motivación

Ofrecemos ibisStorage, un servicio de almacenamiento y uso compartido de archivos como Google Drive. Necesita previsualizar y editar archivos de Office en línea, con rapidez y precisión, y sin cargar el servidor. Por eso desarrollamos ibisOffice.

## Velocidad

Más pequeño es más rápido. Las cifras entre paréntesis indican cuántas veces más tardó cada producto que ibisOffice.

### Desde abrir un archivo hasta la primera pantalla

Con la aplicación ya en marcha, el tiempo desde que se pide abrir el archivo hasta que se muestra por completo la primera página (la primera diapositiva en pptx, la primera pantalla de la primera hoja en xlsx).

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Archivo | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Presentación (.pptx)<br>31 diapositivas, 35,9 MB | **0,59 s** | 2,16 s (3,7×) | 4,40 s (7,5×) | 4,75 s (8,1×) |
| Documento (.docx)<br>140–154 páginas en inglés, 0,12 MB | **0,45 s** | 1,11 s (2,5×) | 1,70 s (3,8×) | 3,15 s (7,0×) |
| Hoja de cálculo (.xlsx)<br>22 hojas, 29 gráficos, 589.000 fórmulas, 13,7 MB | **0,52 s** | 14,07 s (27,0×) | 6,82 s (13,1×) | 9,36 s (17,9×) |

Grabamos la ventana de la aplicación (hasta 60 fotogramas por segundo) y medimos en el vídeo el tiempo desde la solicitud de apertura hasta que la pantalla deja de cambiar. El último fotograma se comprobó a ojo.

### CSV de 1.000.000 de filas: tiempo hasta la primera vista

Con la aplicación ya en marcha, el tiempo desde que se pide abrir un CSV de 1.000.000 de filas hasta que se muestra la primera pantalla y se puede ver, desplazar y ampliar.

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Archivo | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| CSV grande (.csv)<br>1.048.576 filas, 20 columnas, 116 MB<br>*(Tiempo hasta la primera vista)* | **0,78 s** | 11,30 s (14,5×) | 19,04 s (24,4×) | 137,3 s* (176,0×) |

\* ONLYOFFICE no pudo abrir el archivo de 1.000.000 de filas (se agotó el tiempo tras 5 minutos); se estima como 3,3 veces su tiempo de carga de 300.000 filas (41,60 s).

### Conversión a PDF

El tiempo desde que se inicia una conversión desde la línea de comandos hasta que el PDF está completamente escrito.

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Archivo | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Presentación (.pptx)<br>31 diapositivas, 35,9 MB | **1,42 s** | 8,40 s (5,9×) | 32,26 s (22,8×) | 5,87 s (4,1×) |
| Documento (.docx)<br>140–154 páginas en inglés, 0,12 MB | **0,69 s** | 12,49 s (18,1×) | 3,45 s (5,0×) | 4,19 s (6,1×) |
| Hoja de cálculo (.xlsx)<br>22 hojas, 29 gráficos, 589.000 fórmulas, 13,7 MB | **7,26 s** | 42,94 s (5,9×) | 19,46 s (2,7×) | 24,89 s (3,4×) |

Métodos de conversión: ibisOffice con `ibisOffice --export pdf`; Microsoft Office: abierto y guardado como PDF mediante AppleScript; LibreOffice con `soffice --headless --convert-to pdf`; ONLYOFFICE: el convertidor x2t incluido en la aplicación.

### Condiciones de la prueba

- Entorno: Apple M2 Pro, 16 GB de memoria, macOS 26.5.1. Versiones: ibisOffice 0.1.0 (compilación de desarrollo), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0. Medido los días 29 y 30 de septiembre de 2026.
- Cada cifra es el resultado de una única ejecución. Cada ejecución comenzó con todos los procesos de la aplicación cerrados.
- Los archivos se crean con datos ficticios y con un documento público al que se le han eliminado los metadatos, y se publican en `test/benchmark/`.

## Casos de uso

### Aplicación de escritorio (macOS, Windows, Linux)

- **Su software ofimático de todos los días**: cree y edite documentos de Word, Excel y PowerPoint, y guárdelos en los mismos formatos que Office.
- **Revise al instante los documentos que recibe**: abra archivos de correo o de chat sin esperar, y léalos exactamente como se crearon en Office. Los libros grandes y las presentaciones largas también se abren rápidamente.
- **Exportación a PDF e imágenes**: exporte a PDF o PNG desde la línea de comandos sin abrir una ventana, listo para la conversión por lotes y el procesamiento automatizado en servidores.

### Edición web (WebAssembly + WebGPU)

- **Úselo sin instalar nada**: basta con abrirlo en el navegador para ver y editar documentos con la misma pantalla y el mismo renderizado que la aplicación de escritorio. Funciona en equipos donde no se puede instalar software y en equipos compartidos.
- **Integre la visualización y edición de documentos en sistemas web**: dentro de sistemas empresariales, productos SaaS y portales, vea y edite en el mismo lugar los documentos adjuntos de Word, Excel y PowerPoint, con el mismo aspecto que en Office.
- **Trate los documentos sin enviarlos a un servidor**: el renderizado y la edición se realizan dentro del navegador, así que al abrir un archivo local su contenido no se envía a ningún servidor externo.

## Añada ibisOffice a su sistema web

La forma más rápida es npm. Un solo comando añade la versión para navegador a su proyecto:

```sh
npm install @ibisjp/ibis-office
```

El paquete [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) incluye el editor y el cargador que importa su página. `npx ibis-office-copy public/ibisoffice` copia el editor a la carpeta que sirve su servidor, y `npm update` obtiene la siguiente versión. Sin npm, use el archivo comprimido de abajo.

La versión para navegador es un conjunto de archivos estáticos. Descargue [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) (la versión para navegador de [v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14)), compruébelo con [su SHA-256](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256) y colóquelo en su propio servidor web. Su página lo carga en un `iframe` y entrega a ibisOffice algunas funciones (listar, abrir y guardar archivos); su sistema sigue gestionando los archivos, el inicio de sesión y los permisos, y el editor se ejecuta en el navegador del visitante.

[Incrustar la versión web](web-embedding.md) (en inglés) incluye la descarga y la comprobación, la configuración mínima (dónde colocar los archivos, la configuración del servidor, la página más sencilla que abre un documento) y todas las opciones, funciones y eventos.

## Compilación

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- En Windows, compile con `cargo build --release -p ibis-office-app` (el espacio de trabajo completo incluye un crate solo para Linux); la aplicación es `target\release\ibisOffice.exe`.
- En macOS, `scripts/bundle-macos.sh --release` compila la aplicación en `target/release/ibisOffice.app`.
- En Linux, `scripts/bundle-linux.sh --release` compila un AppImage en `target/dist/ibisOffice-<version>-Linux.AppImage`, y `scripts/bundle-flatpak.sh --release` un paquete Flatpak en `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` (requiere `flatpak-builder`).
- Para la edición web, compile con `scripts/build-web.sh --release` y sirva `www/` (navegadores con WebGPU: Chrome, Edge, Safari 26 o posterior).

## Funciones implementadas

ibisOffice implementa un conjunto completo de funciones para documentos de Word (.docx), Excel (.xlsx) y PowerPoint (.pptx), cumpliendo estrictamente la especificación ECMA-376.

Para la lista completa de funciones implementadas en los tres formatos (más de 1.800 elementos), consulte:

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## Licencia

ibisOffice tiene **doble licencia: AGPL-3.0-only y licencia comercial**.

- **AGPL-3.0**: uso, modificación y distribución gratuitos como software de código abierto. Si ofrece una versión modificada como servicio a través de una red, también debe publicar su código fuente bajo AGPL-3.0. Consulte [LICENSE](../LICENSE).
- **Licencia comercial**: si incorpora ibisOffice en un producto o servicio que no puede cumplir las condiciones de AGPL-3.0 (publicar el código fuente), utilice la licencia comercial. Consulte [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md).

Todos los derechos de autor de ibisOffice pertenecen a ibis inc., lo que permite ofrecerlo bajo ambas licencias.

Los componentes que utilizamos y los avisos que exigen sus licencias se enumeran en [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) (para cada compilación: [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)). Nuestras bifurcaciones modificadas de GPUI (Apache-2.0) se publican como [gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) y [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web).

## Contribuir

Los informes de errores, las solicitudes y las propuestas de corrección son bienvenidos en Issues (por el momento no aceptamos pull requests). Para un issue con código, una respuesta de una línea a nuestro [CLA](CLA.md) nos permite utilizarlo; consulte [CONTRIBUTING.md](CONTRIBUTING.md) (en inglés). Notifique los problemas de seguridad por los canales indicados en [SECURITY.md](SECURITY.md), no en Issues.

## Marcas comerciales

Microsoft, Microsoft Office, Microsoft 365, Word, Excel y PowerPoint son marcas registradas o marcas comerciales de Microsoft Corporation en los Estados Unidos y otros países. LibreOffice es una marca registrada o marca comercial de The Document Foundation, y ONLYOFFICE de Ascensio System SIA. Todos los demás nombres de empresas y productos son marcas registradas o marcas comerciales de sus respectivos propietarios. ibisOffice no está afiliado, avalado ni patrocinado por ninguna de estas empresas.

El nombre y el logotipo de ibisOffice son marcas comerciales de ibis inc. Consulte [TRADEMARK.md](TRADEMARK.md) (en inglés) para saber cómo usarlos. Cualquier producto basado en ibisOffice debe mostrar «Powered by ibisOffice».

---

© ibis inc.
