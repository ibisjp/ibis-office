<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <b>Português</b> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>A suíte de escritório da próxima geração, construída com Rust e a GPU, que abre seus documentos exatamente como o Microsoft Office os mostra.</b><br>
  Word (.docx), Excel (.xlsx) e PowerPoint (.pptx) — rápido, preciso, em qualquer lugar.
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="Documentos Word, Excel e PowerPoint abertos no ibisOffice" width="100%">
</p>

## O que é o ibisOffice?

O ibisOffice é uma suíte de escritório para visualizar, editar e salvar documentos Word, Excel e PowerPoint. Ele é escrito inteiramente em Rust e desenha tudo na GPU. A mesma base de código roda como aplicativo de desktop no macOS, Windows e Linux e também no navegador da web.

Nosso objetivo é simples: um documento criado no Microsoft Office deve ter a mesma aparência quando você o abre no ibisOffice. Quebras de linha, quebras de página, bordas de tabela, até as marcas de escala dos gráficos — construímos cada parte para produzir o mesmo resultado do Office.

## Primeiros passos

### Baixe o aplicativo de desktop

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="Baixar para Windows" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64 bits)</small><br>
      <small>ARM64: veja o link abaixo</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="Baixar para Mac" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 ou posterior (Apple silicon)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="Baixar para Linux" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**: baixe e descompacte `ibisOffice-0.8.14-Windows.zip`, depois execute `ibisOffice.exe` na pasta `ibisOffice`. Em um PC com Windows on ARM (Snapdragon e outros), use da mesma forma o [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip).
- **macOS**: baixe e descompacte `ibisOffice-0.8.14-macOS.zip`, depois mova `ibisOffice.app` para a pasta Aplicativos.
- **Linux**: baixe `ibisOffice-0.8.14-Linux.AppImage`, permita que ele seja executado como programa (`chmod +x`) e dê um duplo clique. Roda nas principais distribuições Linux de desktop (glibc 2.31 ou posterior: Ubuntu, Debian, Fedora, Arch Linux etc.). Não é necessário instalar nada nem ter FUSE.
  No NixOS, veja [ibisOffice no NixOS](nixos.md) (somente em inglês).
- **Experimente a versão web**: abra o [playground](https://ibisjp.github.io/ibis-office/) no seu navegador — sem instalação (um navegador com WebGPU). Abra os documentos de exemplo de Word, Excel e PowerPoint e experimente imediatamente.
- **Histórico de alterações**: veja [CHANGELOG.md](../CHANGELOG.md) para as notas de versão e as atualizações recentes.
- **Assista ao vídeo**: uma introdução ao ibisOffice (YouTube).

  [![Vídeo de introdução ao ibisOffice](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **Interface de linha de comando**: para conversão em lote sem interface para PDF/PNG, configurações de impressão e medição de desempenho, veja [Opções da linha de comando](cli-options.md) (somente em inglês).
- **MCP**: controle o ibisOffice a partir de ferramentas de IA como ChatGPT, Claude Code, Codex, Antigravity e Visual Studio Code. Para a configuração, veja [MCP](mcp.md) (somente em inglês).
- **Incorporar a versão web**: coloque-a no seu próprio servidor web e abra documentos do seu sistema, com botões opcionais Fechar e Baixar que enviam um evento à sua página; veja [Incorporar a versão web](web-embedding.md) (somente em inglês).

## Objetivos

O ibisOffice pretende ser uma suíte de escritório de código aberto de nível mundial.

- **Velocidade e robustez**: código Rust seguro quanto à memória, que abre documentos grandes rapidamente e não trava.
- **Aparência igual à do Microsoft Office**: posições do texto, quebras de linha, quebras de página, tabelas, gráficos e formas desenhados exatamente como o Office os desenha.
- **Arquivos que continuam sendo arquivos do Microsoft Office**: abra e salve, depois reabra no Office — nada do conteúdo ou do layout se perde.
- **Qualquer sistema operacional**: o aplicativo de desktop funciona e tem a mesma aparência no macOS, Windows e Linux.
- **Velocidade nativa no navegador**: com WebAssembly e WebGPU, sem necessidade de instalação.
- **Colaboração em tempo real**: com a edição de servidor, várias pessoas editam o mesmo documento ao mesmo tempo.

## Recursos

### Três formatos, um aplicativo

- **Documentos (.docx)**: parágrafos e estilos, marcadores e numeração, tabelas, colunas, texto vertical, ruby e tipografia do Leste Asiático, notas de rodapé e de fim, cabeçalhos e rodapés, campos (números de página, sumários, índices, referências cruzadas), equações (OMML, LaTeX, UnicodeMath), formas, imagens, gráficos, SmartArt, anotações de tinta, controle de alterações e comentários, mala direta, controles de conteúdo, proteção de documento e conversão de formato (.doc, .rtf, .odt, .html, .txt, .pdf).
- **Planilhas (.xlsx)**: mais de 500 funções de planilha, matrizes dinâmicas e transbordamento, `LET` e `LAMBDA`, referências estruturadas e tridimensionais, formatação condicional (barras de dados, escalas de cores, conjuntos de ícones), formatos numéricos (incluindo eras japonesas e formatos personalizados), texto formatado e guias fonéticas (furigana) dentro das células, AutoFiltro, classificação de várias colunas, tabelas, tabelas dinâmicas e gráficos dinâmicos, segmentações e linhas do tempo, gráficos 2D/3D e gráficos do Office 2016 ou posterior (Cascata, Mapa de Árvore, Sunburst, Histograma, Pareto, Caixa e Bigode, Funil), minigráficos, controles de formulário, anotações de tinta, validação de dados, Preenchimento Relâmpago, consolidação, subtotais, Análise de Hipóteses (Atingir Meta, Tabelas de Dados, Gerenciador de Cenários, Planilha de Previsão, Solver), tabelas de dados do Power Query, comentários em thread e notas, proteção de planilha e de pasta de trabalho, e conversão de formato (.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf).
- **Apresentações (.pptx)**: mestres de slides, layouts, temas e variantes, tamanhos de slide personalizados, seções, cabeçalhos e rodapés, anotações do apresentador e panfletos; formas (todas as 187 geometrias predefinidas da ECMA-376, operações de mesclagem booleanas, edição de vértices, rotação 3D, bisel e extrusão), WordArt e efeitos de texto, equações, tabelas, gráficos, SmartArt, imagens (recorte para forma, efeitos artísticos, remoção de fundo), modelos 3D, vídeo e áudio (corte, fade, marcadores, legendas ocultas), anotações de tinta, botões de ação e links de zoom; animações (entrada, ênfase, saída, trajetórias de movimento, gatilhos, etapas de construção de gráficos e SmartArt), transições de slides (incluindo Morph e efeitos sonoros), apresentações de slides e Modo de Apresentador (dupla tela, teleprompter, laser e anotações com caneta), apresentações personalizadas, prévia de ensaio e gravação, comentários, comparação de apresentações, verificador de acessibilidade, criptografia por senha e conversão/exportação de formato (.ppt, .odp, .ppsx, .potx, .pdf, .png, .gif animado).
- **Arquivos com macros** (.docm, .xlsm, .pptm) também são abertos e salvos. No Windows, no macOS e no Linux, as macros VBA de uma pasta de trabalho podem ser executadas, editadas e depuradas depois que você clica em **Ativar Macros**; antes disso, nenhuma é executada. Este recurso é experimental. As macros de documentos e apresentações, e todas as macros no navegador e em celulares, são mantidas como estão e não são executadas.

### Compatibilidade medida — não estimada a olho

Verificamos a compatibilidade visual por medição. Para cada recurso, criamos documentos de teste e comparamos, pixel a pixel, o PDF gerado pelo Word, Excel e PowerPoint reais com o que o ibisOffice desenha. Os arquivos salvos pelo ibisOffice são verificados para abrir no Office sem reparo.

### Uma tela rápida, desenhada na GPU

A tela é desenhada na GPU (Metal no macOS, DirectX no Windows, Vulkan no Linux, WebGPU no navegador), por isso rolar, ampliar e trocar de planilha são fluidos. A interface é construída com o GPUI, o framework de interface criado para o editor de alto desempenho Zed.

### Desktop e navegador

O mesmo código Rust roda como aplicativo nativo e, como WebAssembly, dentro do navegador.

## Diferenciais

- **Uma implementação nova, escrita do zero em Rust**: sem código legado herdado de suítes de escritório antigas. Seguro quanto à memória, paralelo e rápido.
- **Compatibilidade de renderização garantida pelo processo**: mais de 70.000 testes comparam continuamente a saída do ibisOffice com a do Office, pixel a pixel.
- **Cada edição é um "comando"**: toda alteração passa por um comando que carrega apenas IDs e valores finais. Essa é a unidade de desfazer e refazer, e também a unidade trocada com o servidor na edição colaborativa.
- **Fiel ao padrão**: os arquivos são lidos e escritos seguindo o padrão internacional para Office Open XML (ECMA-376 / ISO/IEC 29500 / JIS X 4191). Definições integradas, como os contornos de formas, usam os dados oficiais da ECMA-376 distribuídos pela Ecma, sem modificação.
- **Nativo para IA, com MCP**: `ibisOffice --mcp` (no Windows, `ibisOffice-mcp.exe`) executa o ibisOffice como servidor MCP (Model Context Protocol) (veja [Usando o ibisOffice a partir de um assistente de IA](mcp.md), somente em inglês). Um assistente de IA como o Claude pode abrir arquivos Word, Excel e PowerPoint, ler e editar seu texto, células, tabelas e slides, desfazer edições e salvar ou exportá-los. Somente as pastas que você permitir podem ser acessadas.
- **Somente componentes seguros para uso comercial**: todas as bibliotecas de que dependemos têm licença que permite uso comercial, como Apache-2.0, MIT ou BSD. Nenhuma biblioteca copyleft é usada (verificado a cada alteração com `cargo deny`).

## Motivação

Oferecemos o ibisStorage, um serviço de armazenamento e compartilhamento de arquivos como o Google Drive. Ele precisa pré-visualizar e editar arquivos do Office online — com rapidez, precisão e sem sobrecarregar o servidor. Por isso estamos construindo o ibisOffice.

## Velocidade

Menor é mais rápido. Os números entre parênteses mostram quantas vezes mais cada produto levou em relação ao ibisOffice.

### Do abrir o arquivo até a primeira tela

Com o aplicativo já em execução, o tempo desde o pedido para abrir o arquivo até a primeira página (o primeiro slide no pptx, a primeira tela da primeira planilha no xlsx) estar totalmente exibida.

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Arquivo | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Apresentação (.pptx)<br>31 slides, 35.9 MB | **0.59 s** | 2.16 s (3.7×) | 4.40 s (7.5×) | 4.75 s (8.1×) |
| Documento (.docx)<br>140–154 páginas em inglês, 0.12 MB | **0.45 s** | 1.11 s (2.5×) | 1.70 s (3.8×) | 3.15 s (7.0×) |
| Planilha (.xlsx)<br>22 planilhas, 29 gráficos, 589.000 fórmulas, 13.7 MB | **0.52 s** | 14.07 s (27.0×) | 6.82 s (13.1×) | 9.36 s (17.9×) |

Gravamos a janela do aplicativo (até 60 quadros por segundo) e medimos, a partir do vídeo, o tempo desde o pedido de abertura até a tela parar de mudar. O último quadro foi conferido a olho.

### CSV de 1.000.000 de linhas: tempo até a primeira visualização

Com o aplicativo já em execução, o tempo desde o pedido para abrir um arquivo CSV de 1.000.000 de linhas até a primeira tela ser exibida e interativa para visualizar, rolar e ampliar.

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Arquivo | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| CSV grande (.csv)<br>1.048.576 linhas, 20 colunas, 116 MB<br>*(Tempo até a primeira visualização)* | **0.78 s** | 11.30 s (14.5×) | 19.04 s (24.4×) | 137.3 s* (176.0×) |

\* O ONLYOFFICE não conseguiu abrir o arquivo de 1.000.000 de linhas (tempo esgotado após 5 minutos); estimado em 3,3 vezes o seu tempo de carregamento de 300.000 linhas (41.60 s).

### Conversão para PDF

O tempo desde o início de uma conversão pela linha de comando até o PDF ser totalmente gravado.

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Arquivo | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Apresentação (.pptx)<br>31 slides, 35.9 MB | **1.42 s** | 8.40 s (5.9×) | 32.26 s (22.8×) | 5.87 s (4.1×) |
| Documento (.docx)<br>140–154 páginas em inglês, 0.12 MB | **0.69 s** | 12.49 s (18.1×) | 3.45 s (5.0×) | 4.19 s (6.1×) |
| Planilha (.xlsx)<br>22 planilhas, 29 gráficos, 589.000 fórmulas, 13.7 MB | **7.26 s** | 42.94 s (5.9×) | 19.46 s (2.7×) | 24.89 s (3.4×) |

Métodos de conversão: ibisOffice com `ibisOffice --export pdf`; Microsoft Office: aberto e salvo como PDF via AppleScript; LibreOffice com `soffice --headless --convert-to pdf`; ONLYOFFICE: o conversor x2t incluído no aplicativo.

### Condições do teste

- Ambiente: Apple M2 Pro, 16 GB de memória, macOS 26.5.1. Versões: ibisOffice 0.1.0 (build de desenvolvimento), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0. Medido entre 29 e 30 de setembro de 2026.
- Cada número é uma única execução. Toda execução começou com todos os processos do aplicativo encerrados.
- Os arquivos são feitos com dados fictícios e com um documento público com os metadados removidos, e são publicados em `test/benchmark/`.

## Casos de uso

### Aplicativo de desktop (macOS, Windows, Linux)

- **Seu software de escritório do dia a dia**: crie e edite documentos Word, Excel e PowerPoint e salve-os nos mesmos formatos do Office.
- **Confira instantaneamente os documentos que você recebe**: abra arquivos de e-mail ou chat sem esperar e leia-os exatamente como foram criados no Office. Pastas de trabalho grandes e apresentações longas também abrem rápido.
- **Exporte para PDF e imagens**: exporte para PDF ou PNG pela linha de comando sem abrir uma janela — pronto para conversão em lote e processamento automatizado em servidores.

### Edição web (WebAssembly + WebGPU)

- **Use sem instalar nada**: basta abrir no navegador para visualizar e editar documentos com a mesma tela e a mesma renderização do aplicativo de desktop. Funciona em computadores onde você não pode instalar software e em máquinas compartilhadas.
- **Incorpore a visualização e a edição de documentos em sistemas web**: dentro de sistemas corporativos, produtos SaaS e portais, visualize e edite na hora os documentos Word, Excel e PowerPoint anexados, com aparência idêntica à do Office.
- **Trate documentos sem enviá-los a um servidor**: a renderização e a edição acontecem dentro do navegador; assim, ao abrir um arquivo local, seu conteúdo não é enviado a nenhum servidor externo.

## Adicione o ibisOffice ao seu sistema web

A forma mais rápida é pelo npm. Um comando coloca a versão para navegador no seu projeto:

```sh
npm install @ibisjp/ibis-office
```

O pacote [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) contém o editor e o carregador que a sua página importa. `npx ibis-office-copy public/ibisoffice` copia o editor para a pasta que o seu servidor publica, e `npm update` obtém a próxima versão. Sem npm, use o arquivo abaixo.

A versão para navegador é um conjunto de arquivos estáticos. Baixe o [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) (a versão para navegador da [v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14)), confira-o com o [SHA-256](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256) e coloque-o no seu próprio servidor web. Sua página o carrega em um `iframe` e fornece ao ibisOffice algumas funções (listar, abrir e salvar arquivos); seu sistema mantém os arquivos, o login e as permissões, e o editor roda no navegador do visitante.

[Incorporar a versão web](web-embedding.md) (somente em inglês) tem o download e a verificação, a configuração mínima (onde colocar os arquivos, as configurações do servidor, a página mais simples que abre um documento) e todas as opções, funções e eventos.

## Compilação

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- No Windows, compile com `cargo build --release -p ibis-office-app` (o workspace inteiro inclui um crate somente para Linux); o aplicativo é `target\release\ibisOffice.exe`.
- No macOS, `scripts/bundle-macos.sh --release` compila o aplicativo em `target/release/ibisOffice.app`.
- No Linux, `scripts/bundle-linux.sh --release` compila um AppImage em `target/dist/ibisOffice-<version>-Linux.AppImage`, e `scripts/bundle-flatpak.sh --release` compila um pacote Flatpak em `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` (requer `flatpak-builder`).
- Para a edição web, compile com `scripts/build-web.sh --release` e sirva `www/` (navegadores com WebGPU: Chrome, Edge, Safari 26 ou posterior).

## Recursos implementados

O ibisOffice implementa um conjunto abrangente de recursos para documentos Word (.docx), Excel (.xlsx) e PowerPoint (.pptx), em estrita conformidade com a especificação ECMA-376.

Para a lista completa de recursos implementados nos três formatos (mais de 1.800 itens), veja:

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## Licença

O ibisOffice é **licenciado duplamente sob AGPL-3.0-only e uma licença comercial**.

- **AGPL-3.0**: livre para usar, modificar e distribuir como código aberto. Se você oferecer uma versão modificada como serviço pela rede, também deverá publicar o código-fonte dela sob AGPL-3.0. Veja [LICENSE](../LICENSE).
- **Licença comercial**: se você integrar o ibisOffice a um produto ou serviço que não possa cumprir os termos da AGPL-3.0 (publicação do código-fonte), use a licença comercial. Veja [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md).

Todos os direitos autorais do ibisOffice pertencem à ibis inc., o que permite oferecê-lo sob as duas licenças.

Os componentes que usamos e os avisos exigidos pelas suas licenças estão listados em [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) (para cada build: [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)). Nossos forks modificados do GPUI (Apache-2.0) são publicados como [gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) e [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web).

## Contribuições

Relatórios de bugs, pedidos e correções propostas são bem-vindos nas Issues (no momento não aceitamos pull requests). Para uma issue com código, uma resposta de uma linha ao nosso [CLA](CLA.md) nos permite usá-lo; veja [CONTRIBUTING.md](CONTRIBUTING.md) (somente em inglês). Relate problemas de segurança pelos canais de [SECURITY.md](SECURITY.md), não nas Issues.

## Marcas registradas

Microsoft, Microsoft Office, Microsoft 365, Word, Excel e PowerPoint são marcas registradas ou marcas da Microsoft Corporation nos Estados Unidos e em outros países. LibreOffice é marca registrada ou marca da The Document Foundation, e ONLYOFFICE da Ascensio System SIA. Todos os demais nomes de empresas e produtos são marcas registradas ou marcas de seus respectivos proprietários. O ibisOffice não é afiliado, endossado nem patrocinado por nenhuma dessas empresas.

O nome e o logotipo do ibisOffice são marcas da ibis inc. Veja [TRADEMARK.md](TRADEMARK.md) (somente em inglês) para saber como usá-los. Qualquer produto baseado no ibisOffice deve exibir "Powered by ibisOffice".

---

© ibis inc.
