<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <b>Français</b> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>La suite bureautique de nouvelle génération, construite avec Rust et le GPU, qui ouvre vos documents exactement comme Microsoft Office les affiche.</b><br>
  Word (.docx), Excel (.xlsx) et PowerPoint (.pptx) — rapide, précis, partout.
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="Documents Word, Excel et PowerPoint ouverts dans ibisOffice" width="100%">
</p>

## Qu'est-ce qu'ibisOffice ?

ibisOffice est une suite bureautique permettant d'afficher, de modifier et d'enregistrer des documents Word, Excel et PowerPoint. Elle est entièrement écrite en Rust et dessine tous ses éléments sur le GPU. Le même code source fonctionne comme application de bureau sous macOS, Windows et Linux, ainsi que dans le navigateur web.

Notre objectif est simple : un document créé dans Microsoft Office doit avoir le même aspect lorsqu'il est ouvert dans ibisOffice. Retours à la ligne, sauts de page, bordures de tableaux, jusqu'aux graduations des graphiques : nous concevons chaque élément pour produire le même résultat qu'Office.

## Premiers pas

### Télécharger l'application de bureau

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="Télécharger pour Windows" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64 bits)</small><br>
      <small>ARM64 : voir le lien ci-dessous</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="Télécharger pour Mac" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 ou ultérieur (Apple silicon)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="Télécharger pour Linux" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows** : téléchargez et décompressez `ibisOffice-0.8.14-Windows.zip`, puis lancez `ibisOffice.exe` dans le dossier `ibisOffice`. Sur un PC Windows on ARM (Snapdragon et autres), utilisez de la même façon [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip).
- **macOS** : téléchargez et décompressez `ibisOffice-0.8.14-macOS.zip`, puis déplacez `ibisOffice.app` dans le dossier Applications.
- **Linux** : téléchargez `ibisOffice-0.8.14-Linux.AppImage`, autorisez son exécution en tant que programme (`chmod +x`), puis double-cliquez. Fonctionne sur les principales distributions Linux de bureau (glibc 2.31 ou ultérieur : Ubuntu, Debian, Fedora, Arch Linux, etc.). Aucune installation ni FUSE n'est nécessaire.
  Sur NixOS, consultez [ibisOffice on NixOS](nixos.md) (en anglais).
- **Essayez la version web** : ouvrez le [playground](https://ibisjp.github.io/ibis-office/) dans votre navigateur, sans rien installer (navigateur compatible WebGPU). Ouvrez les exemples de documents Word, Excel et PowerPoint et essayez-les immédiatement.
- **Journal des modifications** : consultez [CHANGELOG.md](../CHANGELOG.md) pour les notes de version et les mises à jour récentes.
- **Regardez la vidéo** : une présentation d'ibisOffice (YouTube).

  [![Vidéo de présentation d'ibisOffice](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **Interface en ligne de commande** : pour la conversion par lots sans interface vers PDF/PNG, les paramètres d'impression et la mesure des performances, consultez [Options de la ligne de commande](cli-options.md) (en anglais).
- **MCP** : pilotez ibisOffice depuis des outils d'IA comme ChatGPT, Claude Code, Codex, Antigravity et Visual Studio Code. Pour la configuration, consultez [MCP](mcp.md) (en anglais).
- **Intégrer la version web** : placez-la sur votre propre serveur web et ouvrez des documents depuis votre système, avec des boutons Fermer et Télécharger facultatifs qui envoient un événement à votre page ; consultez [Intégrer la version web](web-embedding.md) (en anglais).

## Objectifs

ibisOffice vise à devenir une suite bureautique libre de niveau mondial.

- **Rapidité et robustesse** : du code Rust sûr en mémoire, qui ouvre rapidement les grands documents et ne plante pas.
- **Le même aspect que Microsoft Office** : positions du texte, retours à la ligne, sauts de page, tableaux, graphiques et formes dessinés exactement comme Office les dessine.
- **Des fichiers qui restent des fichiers Microsoft Office** : ouvrez et enregistrez, puis rouvrez dans Office — rien n'est perdu, ni dans le contenu ni dans la mise en page.
- **Tous les systèmes** : l'application de bureau fonctionne et s'affiche de la même façon sous macOS, Windows et Linux.
- **La vitesse native dans le navigateur** : grâce à WebAssembly et WebGPU, aucune installation n'est nécessaire.
- **La collaboration en temps réel** : avec l'édition serveur, plusieurs personnes peuvent modifier le même document en même temps.

## Fonctionnalités

### Trois formats, une seule application

- **Documents (.docx)** : paragraphes et styles, puces et numérotation, tableaux, colonnes, texte vertical, ruby et typographie est-asiatique, notes de bas de page et notes de fin, en-têtes et pieds de page, champs (numéros de page, tables des matières, index, renvois), équations (OMML, LaTeX, UnicodeMath), formes, images, graphiques, SmartArt, annotations à l'encre, suivi des modifications et commentaires, publipostage, contrôles de contenu, protection du document, et conversion de format (.doc, .rtf, .odt, .html, .txt, .pdf).
- **Tableurs (.xlsx)** : plus de 500 fonctions de feuille de calcul, tableaux dynamiques et débordement, `LET` et `LAMBDA`, références structurées et 3D, mise en forme conditionnelle (barres de données, échelles de couleurs, jeux d'icônes), formats de nombres (y compris les ères japonaises et les formats personnalisés), texte enrichi et guides phonétiques (furigana) dans les cellules, filtre automatique, tri sur plusieurs colonnes, tableaux, tableaux croisés dynamiques et graphiques croisés dynamiques, segments et chronologies, graphiques 2D/3D et graphiques d'Office 2016 et versions ultérieures (cascade, arborescence, rayons de soleil, histogramme, Pareto, boîte à moustaches, entonnoir), sparklines, contrôles de formulaire, annotations à l'encre, validation des données, Remplissage instantané, consolidation, sous-totaux, Analyse de scénarios (Valeur cible, Tables de données, Gestionnaire de scénarios, Feuille de prévision, Solveur), tables de données Power Query, commentaires en fil et notes, protection des feuilles et des classeurs, et conversion de format (.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf).
- **Présentations (.pptx)** : masques des diapositives, dispositions, thèmes et variantes, dimensions de diapositive personnalisées, sections, en-têtes et pieds de page, notes de l'orateur et documents destinés au public ; formes (les 187 géométries prédéfinies d'ECMA-376, opérations de fusion booléennes, édition des sommets, rotation 3D, biseau et extrusion), WordArt et effets de texte, équations, tableaux, graphiques, SmartArt, images (recadrage dans une forme, effets artistiques, suppression d'arrière-plan), modèles 3D, vidéo et audio (découpage, fondu, signets, sous-titres), annotations à l'encre, boutons d'action et liens de zoom ; animations (entrée, accentuation, sortie, trajectoires, déclencheurs, étapes de construction des graphiques et du SmartArt), transitions entre diapositives (y compris Morph et effets sonores), diaporamas et Mode présentateur (double écran, téléprompteur, laser et annotations au stylet), diaporamas personnalisés, aperçu de répétition et d'enregistrement, commentaires, comparaison de présentations, vérificateur d'accessibilité, chiffrement par mot de passe, et conversion et exportation de format (.ppt, .odp, .ppsx, .potx, .pdf, .png, .gif animé).
- **Fichiers avec macros** (.docm, .xlsm, .pptm) : ils s'ouvrent et s'enregistrent également. Sous Windows, macOS et Linux, les macros VBA d'un classeur peuvent être exécutées, modifiées et déboguées après un clic sur **Activer les macros** ; aucune ne s'exécute avant. Cette fonction est expérimentale. Les macros des documents et des présentations, ainsi que toutes les macros dans le navigateur et sur les téléphones, sont conservées telles quelles et ne sont pas exécutées.

### Une compatibilité mesurée, non estimée à l'œil

Nous vérifions la compatibilité visuelle par la mesure. Pour chaque fonctionnalité, nous créons des documents de test et comparons, pixel par pixel, le PDF produit par les vrais Word, Excel et PowerPoint avec ce que dessine ibisOffice. Les fichiers enregistrés par ibisOffice sont vérifiés pour s'ouvrir dans Office sans réparation.

### Un écran rapide, dessiné sur le GPU

L'écran est dessiné sur le GPU (Metal sous macOS, DirectX sous Windows, Vulkan sous Linux, WebGPU dans le navigateur), si bien que le défilement, le zoom et le changement de feuille sont fluides. L'interface est construite avec GPUI, le framework d'interface conçu pour l'éditeur haute performance Zed.

### Bureau et navigateur

Le même code Rust s'exécute comme application native et, sous forme de WebAssembly, dans le navigateur.

## Atouts

- **Une implémentation nouvelle, écrite depuis zéro en Rust** : aucun code hérité des anciennes suites bureautiques. Sûre en mémoire, parallèle et rapide.
- **Une compatibilité de rendu garantie par le processus** : plus de 70 000 tests comparent en continu les résultats d'ibisOffice à ceux d'Office, pixel par pixel.
- **Chaque modification est une « commande »** : toute modification passe par une commande qui ne contient que des identifiants et des valeurs finales. C'est l'unité d'annulation et de rétablissement, et aussi l'unité échangée avec le serveur lors de l'édition collaborative.
- **Fidèle au standard** : les fichiers sont lus et écrits selon la norme internationale Office Open XML (ECMA-376 / ISO/IEC 29500 / JIS X 4191). Les définitions intégrées, comme les contours de formes, utilisent les données officielles ECMA-376 diffusées par Ecma, sans modification.
- **Natif pour l'IA, avec MCP** : `ibisOffice --mcp` (sous Windows, `ibisOffice-mcp.exe`) lance ibisOffice comme serveur MCP (Model Context Protocol) (voir [Utiliser ibisOffice depuis un assistant IA](mcp.md), en anglais). Un assistant IA comme Claude peut ouvrir des fichiers Word, Excel et PowerPoint, lire et modifier leur texte, leurs cellules, leurs tableaux et leurs diapositives, annuler des modifications, puis les enregistrer ou les exporter. Seuls les dossiers que vous autorisez sont accessibles.
- **Uniquement des composants utilisables à des fins commerciales** : toutes les bibliothèques dont nous dépendons sont sous une licence qui autorise l'usage commercial, comme Apache-2.0, MIT ou BSD. Aucune bibliothèque copyleft n'est utilisée (vérifié à chaque modification avec `cargo deny`).

## Motivation

Nous proposons ibisStorage, un service de stockage et de partage de fichiers comparable à Google Drive. Il doit prévisualiser et modifier en ligne les fichiers Office — rapidement, avec précision, et sans surcharger le serveur. C'est pourquoi nous développons ibisOffice.

## Vitesse

Plus c'est petit, plus c'est rapide. Les valeurs entre parenthèses indiquent combien de fois plus de temps chaque produit a mis par rapport à ibisOffice.

### De l'ouverture d'un fichier à la première vue

L'application étant déjà lancée, le temps écoulé entre la demande d'ouverture du fichier et l'affichage complet de la première page (la première diapositive pour un pptx, le premier écran de la première feuille pour un xlsx).

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Fichier | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Présentation (.pptx)<br>31 diapositives, 35,9 Mo | **0,59 s** | 2,16 s (3,7×) | 4,40 s (7,5×) | 4,75 s (8,1×) |
| Document (.docx)<br>140–154 pages en anglais, 0,12 Mo | **0,45 s** | 1,11 s (2,5×) | 1,70 s (3,8×) | 3,15 s (7,0×) |
| Tableur (.xlsx)<br>22 feuilles, 29 graphiques, 589 000 formules, 13,7 Mo | **0,52 s** | 14,07 s (27,0×) | 6,82 s (13,1×) | 9,36 s (17,9×) |

Nous avons enregistré la fenêtre de l'application (jusqu'à 60 images par seconde) et mesuré à partir de la vidéo le temps entre la demande d'ouverture et le moment où l'écran cesse de changer. La dernière image a été vérifiée à l'œil.

### CSV d'un million de lignes : délai jusqu'à la première vue

L'application étant déjà lancée, le temps entre la demande d'ouverture d'un fichier CSV d'un million de lignes et l'affichage du premier écran, utilisable pour consulter, faire défiler et zoomer.

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Fichier | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Grand CSV (.csv)<br>1 048 576 lignes, 20 colonnes, 116 Mo<br>*(Délai jusqu'à la première vue)* | **0,78 s** | 11,30 s (14,5×) | 19,04 s (24,4×) | 137,3 s* (176,0×) |

\* ONLYOFFICE n'a pas pu ouvrir le fichier d'un million de lignes (délai dépassé après 5 minutes) ; la valeur est estimée à 3,3 fois son temps de chargement de 300 000 lignes (41,60 s).

### Conversion en PDF

Le temps écoulé entre le lancement d'une conversion en ligne de commande et l'écriture complète du PDF.

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Fichier | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Présentation (.pptx)<br>31 diapositives, 35,9 Mo | **1,42 s** | 8,40 s (5,9×) | 32,26 s (22,8×) | 5,87 s (4,1×) |
| Document (.docx)<br>140–154 pages en anglais, 0,12 Mo | **0,69 s** | 12,49 s (18,1×) | 3,45 s (5,0×) | 4,19 s (6,1×) |
| Tableur (.xlsx)<br>22 feuilles, 29 graphiques, 589 000 formules, 13,7 Mo | **7,26 s** | 42,94 s (5,9×) | 19,46 s (2,7×) | 24,89 s (3,4×) |

Méthodes de conversion : ibisOffice avec `ibisOffice --export pdf` ; Microsoft Office : ouvert puis enregistré en PDF via AppleScript ; LibreOffice avec `soffice --headless --convert-to pdf` ; ONLYOFFICE : le convertisseur x2t fourni avec l'application.

### Conditions de test

- Environnement : Apple M2 Pro, 16 Go de mémoire, macOS 26.5.1. Versions : ibisOffice 0.1.0 (version de développement), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0. Mesures réalisées les 29 et 30 septembre 2026.
- Chaque valeur correspond à une seule exécution. Chaque exécution a commencé avec tous les processus de l'application fermés.
- Les fichiers sont créés à partir de données fictives et d'un document public dont les métadonnées ont été supprimées ; ils sont publiés dans `test/benchmark/`.

## Cas d'utilisation

### Application de bureau (macOS, Windows, Linux)

- **Votre logiciel bureautique au quotidien** : créez et modifiez des documents Word, Excel et PowerPoint, et enregistrez-les dans les mêmes formats que Office.
- **Vérifiez instantanément les documents reçus** : ouvrez les fichiers reçus par e-mail ou par messagerie sans attendre, et lisez-les exactement comme ils ont été créés dans Office. Les gros classeurs et les longues présentations s'ouvrent aussi rapidement.
- **Exportation en PDF et en images** : exportez en PDF ou en PNG depuis la ligne de commande sans ouvrir de fenêtre, prêt pour la conversion par lots et le traitement automatisé sur des serveurs.

### Édition web (WebAssembly + WebGPU)

- **Utilisation sans rien installer** : il suffit de l'ouvrir dans le navigateur pour consulter et modifier des documents avec le même écran et le même rendu que l'application de bureau. Cela fonctionne sur les ordinateurs où l'installation de logiciels est impossible et sur les postes partagés.
- **Intégrer la consultation et la modification de documents dans vos systèmes web** : dans les systèmes d'entreprise, les produits SaaS et les portails, consultez et modifiez sur place les documents Word, Excel et PowerPoint joints, avec le même aspect que dans Office.
- **Traiter les documents sans les envoyer à un serveur** : le rendu et la modification se font dans le navigateur ; ainsi, lorsque vous ouvrez un fichier local, son contenu n'est envoyé à aucun serveur externe.

## Ajouter ibisOffice à votre système web

Le plus rapide est npm. Une seule commande ajoute la version navigateur à votre projet :

```sh
npm install @ibisjp/ibis-office
```

Le paquet [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) contient l'éditeur et le chargeur que votre page importe. `npx ibis-office-copy public/ibisoffice` copie l'éditeur dans le dossier servi par votre serveur, et `npm update` récupère la version suivante. Sans npm, utilisez l'archive ci-dessous.

La version navigateur est un ensemble de fichiers statiques. Téléchargez [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) (la version navigateur de [v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14)), vérifiez-la avec [son SHA-256](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256), et placez-la sur votre propre serveur web. Votre page la charge dans un `iframe` et fournit à ibisOffice quelques fonctions (lister, ouvrir et enregistrer des fichiers) ; votre système conserve les fichiers, la connexion et les autorisations, et l'éditeur s'exécute dans le navigateur du visiteur.

[Intégrer la version web](web-embedding.md) (en anglais) présente le téléchargement et la vérification, la configuration minimale (où placer les fichiers, les paramètres du serveur, la page la plus simple qui ouvre un document) ainsi que toutes les options, fonctions et événements.

## Compilation

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- Sous Windows, compilez avec `cargo build --release -p ibis-office-app` (l'espace de travail complet inclut un crate réservé à Linux) ; l'application est `target\release\ibisOffice.exe`.
- Sous macOS, `scripts/bundle-macos.sh --release` compile l'application dans `target/release/ibisOffice.app`.
- Sous Linux, `scripts/bundle-linux.sh --release` compile un AppImage dans `target/dist/ibisOffice-<version>-Linux.AppImage`, et `scripts/bundle-flatpak.sh --release` un paquet Flatpak dans `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` (nécessite `flatpak-builder`).
- Pour l'édition navigateur, compilez avec `scripts/build-web.sh --release` et servez `www/` (navigateurs compatibles WebGPU : Chrome, Edge, Safari 26 ou ultérieur).

## Fonctionnalités implémentées

ibisOffice implémente un ensemble complet de fonctionnalités pour les documents Word (.docx), Excel (.xlsx) et PowerPoint (.pptx), en conformité stricte avec la spécification ECMA-376.

Pour la liste complète des fonctionnalités implémentées dans les trois formats (plus de 1 800 éléments), consultez :

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## Licence

ibisOffice est **distribué sous double licence : AGPL-3.0-only et licence commerciale**.

- **AGPL-3.0** : utilisation, modification et distribution gratuites en tant que logiciel libre. Si vous proposez une version modifiée en tant que service accessible par réseau, vous devez aussi publier son code source sous AGPL-3.0. Voir [LICENSE](../LICENSE).
- **Licence commerciale** : si vous intégrez ibisOffice dans un produit ou un service qui ne peut pas respecter les conditions de l'AGPL-3.0 (publication du code source), utilisez la licence commerciale. Voir [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md).

Tous les droits d'auteur sur ibisOffice appartiennent à ibis inc., ce qui permet de le proposer sous les deux licences.

Les composants que nous utilisons, ainsi que les mentions que leurs licences exigent, sont listés dans [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) (pour chaque build : [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)). Nos forks modifiés de GPUI (Apache-2.0) sont publiés sous les noms [gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) et [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web).

## Contribuer

Les rapports de bogues, les demandes et les propositions de correctifs sont les bienvenus dans les Issues (nous n'acceptons pas les pull requests pour le moment). Pour une issue contenant du code, une réponse d'une ligne à notre [CLA](CLA.md) nous permet de l'utiliser ; voir [CONTRIBUTING.md](CONTRIBUTING.md) (en anglais). Veuillez signaler les problèmes de sécurité par les canaux indiqués dans [SECURITY.md](SECURITY.md), et non dans les Issues.

## Marques

Microsoft, Microsoft Office, Microsoft 365, Word, Excel et PowerPoint sont des marques déposées ou des marques de Microsoft Corporation aux États-Unis et dans d'autres pays. LibreOffice est une marque déposée ou une marque de The Document Foundation, et ONLYOFFICE une marque d'Ascensio System SIA. Tous les autres noms de sociétés et de produits sont des marques déposées ou des marques de leurs propriétaires respectifs. ibisOffice n'est affilié, approuvé ni parrainé par aucune de ces sociétés.

Le nom et le logo d'ibisOffice sont des marques d'ibis inc. Consultez [TRADEMARK.md](TRADEMARK.md) (en anglais) pour savoir comment les utiliser. Tout ce qui est basé sur ibisOffice doit afficher « Powered by ibisOffice ».

---

© ibis inc.
