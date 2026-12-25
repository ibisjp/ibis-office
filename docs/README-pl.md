<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <b>Polski</b> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>Pakiet biurowy nowej generacji, zbudowany w języku Rust i rysowany przez GPU, który otwiera Twoje dokumenty dokładnie tak, jak wyświetla je Microsoft Office.</b><br>
  Word (.docx), Excel (.xlsx) i PowerPoint (.pptx) — szybko, wiernie, wszędzie.
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="Dokumenty programów Word, Excel i PowerPoint otwarte w ibisOffice" width="100%">
</p>

## Czym jest ibisOffice?

ibisOffice to pakiet biurowy do przeglądania, edytowania i zapisywania dokumentów programów Word, Excel i PowerPoint. Jest napisany w całości w języku Rust i rysuje wszystko na GPU. Ta sama, jedna baza kodu działa jako aplikacja klasyczna w systemach macOS, Windows i Linux oraz w przeglądarce internetowej.

Nasz cel jest prosty: dokument utworzony w Microsoft Office ma wyglądać tak samo po otwarciu w ibisOffice. Podziały wierszy, podziały stron, obramowania tabel, a nawet znaczniki osi wykresów — każdy element budujemy tak, aby dawał ten sam wynik co Office.

## Pierwsze kroki

### Pobierz aplikację klasyczną

<table>
  <tr>
<td align="center" valign="top">
  <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
<img src="../asset/download-windows.svg" alt="Pobierz dla systemu Windows" height="54">
  </a><br>
  <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
  <small>Windows 10 / 11 (64-bitowy)</small><br>
  <small>ARM64: zobacz łącze poniżej</small>
</td>
<td align="center" valign="top">
  <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
<img src="../asset/download-mac.svg" alt="Pobierz dla komputera Mac" height="54">
  </a><br>
  <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
  <small>macOS 11 lub nowszy (Apple silicon)</small>
</td>
<td align="center" valign="top">
  <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
<img src="../asset/download-linux.svg" alt="Pobierz dla systemu Linux" height="54">
  </a><br>
  <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
  <small>Linux x86_64</small>
</td>
  </tr>
</table>

- **Windows**: pobierz i rozpakuj `ibisOffice-0.8.14-Windows.zip`, a następnie uruchom `ibisOffice.exe` w folderze `ibisOffice`. Na komputerze z systemem Windows on ARM (Snapdragon i inne) użyj w ten sam sposób pliku [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip).
- **macOS**: pobierz i rozpakuj `ibisOffice-0.8.14-macOS.zip`, a następnie przenieś `ibisOffice.app` do folderu Aplikacje.
- **Linux**: pobierz `ibisOffice-0.8.14-Linux.AppImage`, zezwól na uruchamianie go jako programu (`chmod +x`) i kliknij go dwukrotnie. Działa w popularnych dystrybucjach Linuksa na komputery stacjonarne (glibc 2.31 lub nowsza: Ubuntu, Debian, Fedora, Arch Linux itp.). Instalacja ani FUSE nie są potrzebne.
  W systemie NixOS zobacz [ibisOffice on NixOS](nixos.md) (po angielsku).
- **Wypróbuj wersję internetową**: otwórz [playground](https://ibisjp.github.io/ibis-office/) w przeglądarce — bez instalacji (przeglądarka z obsługą WebGPU). Otwórz przykładowe dokumenty programów Word, Excel i PowerPoint i od razu wypróbuj działanie.
- **Lista zmian**: informacje o wersjach i ostatnich aktualizacjach znajdziesz w pliku [CHANGELOG.md](../CHANGELOG.md).
- **Obejrzyj film**: wprowadzenie do ibisOffice (YouTube).

  [![Film wprowadzający do ibisOffice](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **Interfejs wiersza polecenia**: wsadowa konwersja do PDF/PNG bez okna, ustawienia drukowania i pomiary wydajności — zobacz [Command-Line Options](cli-options.md) (po angielsku).
- **MCP**: steruj ibisOffice z narzędzi AI, takich jak ChatGPT, Claude Code, Codex, Antigravity i Visual Studio Code. Konfigurację opisuje strona [MCP](mcp.md) (po angielsku).
- **Osadzanie wersji przeglądarkowej**: umieść ją na własnym serwerze internetowym i otwieraj dokumenty ze swojego systemu, z opcjonalnymi przyciskami Zamknij i Pobierz, które przekazują zdarzenie do Twojej strony; zobacz [Embedding the browser version](web-embedding.md) (po angielsku).

## Cele

ibisOffice ma być światowej klasy pakietem biurowym o otwartym kodzie źródłowym.

- **Szybkość i niezawodność**: bezpieczny pod względem pamięci kod w języku Rust, który szybko otwiera duże dokumenty i nie ulega awariom.
- **Wygląda tak samo jak Microsoft Office**: położenie tekstu, podziały wierszy, podziały stron, tabele, wykresy i kształty rysowane tak samo jak w Office.
- **Pliki pozostają plikami Microsoft Office**: otwórz i zapisz, a potem otwórz ponownie w Office — nic z treści ani układu nie ginie.
- **Dowolny system operacyjny**: aplikacja klasyczna działa i wygląda tak samo w systemach macOS, Windows i Linux.
- **Natywna szybkość w przeglądarce**: dzięki WebAssembly i WebGPU, bez instalacji.
- **Współpraca w czasie rzeczywistym**: w wersji serwerowej kilka osób edytuje ten sam dokument jednocześnie.

## Funkcje

### Trzy formaty, jedna aplikacja

- **Dokumenty (.docx)**: akapity i style, punktory i numerowanie, tabele, kolumny, tekst pionowy, ruby i typografia wschodnioazjatycka, przypisy dolne i końcowe, nagłówki i stopki, pola (numery stron, spisy treści, indeksy, odsyłacze), równania (OMML, LaTeX, UnicodeMath), kształty, obrazy, wykresy, SmartArt, adnotacje odręczne, śledzenie zmian i komentarze, korespondencja seryjna, formanty zawartości, ochrona dokumentu oraz konwersja formatów (.doc, .rtf, .odt, .html, .txt, .pdf).
- **Arkusze kalkulacyjne (.xlsx)**: ponad 500 funkcji arkusza, tablice dynamiczne i rozlewanie, `LET` i `LAMBDA`, odwołania strukturalne i trójwymiarowe, formatowanie warunkowe (paski danych, skale kolorów, zestawy ikon), formaty liczb (w tym japońskie ery i formaty niestandardowe), tekst sformatowany i prowadnice fonetyczne (furigana) w komórkach, Autofiltr, sortowanie według wielu kolumn, tabele, tabele przestawne i wykresy przestawne, fragmentatory i osie czasu, wykresy 2-W/3-W oraz wykresy Office 2016+ (kaskadowy, mapa drzewa, pierścieniowy wielopoziomowy, histogram, Pareto, pudełkowy, lejkowy), wykresy przebiegu w czasie, formanty formularza, adnotacje odręczne, poprawność danych, Wypełnianie błyskawiczne, konsolidacja, sumy częściowe, analiza warunkowa (Szukaj wyniku, tabele danych, Menedżer scenariuszy, Arkusz prognozy, Solver), tabele danych Power Query, komentarze wątkowe i notatki, ochrona arkuszy i skoroszytów oraz konwersja formatów (.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf).
- **Prezentacje (.pptx)**: wzorce slajdów, układy, motywy i warianty, niestandardowe rozmiary slajdów, sekcje, nagłówki i stopki, notatki prelegenta i materiały informacyjne; kształty (wszystkie 187 predefiniowanych geometrii ECMA-376, operacje scalania kształtów, edycja punktów, obrót 3-W, skos i wytłoczenie), WordArt i efekty tekstowe, równania, tabele, wykresy, SmartArt, obrazy (przycinanie do kształtu, efekty artystyczne, usuwanie tła), modele 3D, wideo i audio (przycinanie, zanikanie, zakładki, napisy), adnotacje odręczne, przyciski akcji i łącza powiększenia; animacje (wejście, wyróżnienie, wyjście, ścieżki ruchu, wyzwalacze, kroki budowania wykresów/SmartArt), przejścia slajdów (w tym Morfing i efekty dźwiękowe), pokazy slajdów i widok prezentera (dwa ekrany, prompter, wskaźnik laserowy i adnotacje piórem), pokazy niestandardowe, próba tempa i podgląd nagrania, komentarze, porównywanie prezentacji, narzędzie sprawdzania ułatwień dostępu, szyfrowanie hasłem oraz konwersja i eksport formatów (.ppt, .odp, .ppsx, .potx, .pdf, .png, animowany .gif).
- **Pliki z obsługą makr** (.docm, .xlsm, .pptm) również można otwierać i zapisywać. W systemach Windows, macOS i Linux makra VBA skoroszytu można uruchamiać, edytować i debugować po naciśnięciu **Włącz makra**; wcześniej żadne nie jest uruchamiane. Ta funkcja jest eksperymentalna. Makra w dokumentach i prezentacjach oraz wszystkie makra w przeglądarce i na telefonach są zachowywane bez zmian i nie są uruchamiane.

### Zgodność mierzona, a nie oceniana na oko

Zgodność wizualną weryfikujemy pomiarem. Dla każdej funkcji tworzymy dokumenty testowe i porównujemy piksel po pikselu plik PDF wygenerowany przez prawdziwe programy Word, Excel i PowerPoint z tym, co rysuje ibisOffice. Pliki zapisane przez ibisOffice sprawdzamy pod kątem otwierania w Office bez naprawy.

### Szybki ekran rysowany na GPU

Ekran jest rysowany na GPU (Metal w systemie macOS, DirectX w systemie Windows, Vulkan w systemie Linux, WebGPU w przeglądarce), dzięki czemu przewijanie, powiększanie i przełączanie arkuszy przebiegają płynnie. Interfejs zbudowano przy użyciu GPUI — platformy interfejsu użytkownika stworzonej dla wydajnego edytora Zed.

### Aplikacja klasyczna i przeglądarka

Ten sam kod w języku Rust działa jako natywna aplikacja oraz — jako WebAssembly — w przeglądarce.

## Mocne strony

- **Nowa implementacja, napisana od zera w języku Rust**: bez starszego kodu odziedziczonego po dawnych pakietach biurowych. Bezpieczna pod względem pamięci, równoległa i szybka.
- **Zgodność renderowania gwarantowana procesem**: ponad 70 000 testów nieustannie porównuje piksel po pikselu wynik ibisOffice z wynikiem Office.
- **Każda edycja jest „poleceniem”**: każda zmiana przechodzi przez polecenie, które przenosi wyłącznie identyfikatory i wartości końcowe. Jest ono jednostką cofania i ponawiania, a także jednostką wymienianą z serwerem podczas wspólnej edycji.
- **Wierność standardowi**: pliki są odczytywane i zapisywane zgodnie z międzynarodowym standardem Office Open XML (ECMA-376 / ISO/IEC 29500 / JIS X 4191). Wbudowane definicje, takie jak kontury kształtów, korzystają z oficjalnych, niezmienionych danych ECMA-376 rozpowszechnianych przez Ecma.
- **Natywna obsługa AI dzięki MCP**: `ibisOffice --mcp` (w systemie Windows `ibisOffice-mcp.exe`) uruchamia ibisOffice jako serwer MCP (Model Context Protocol) (zobacz [Using ibisOffice from an AI assistant](mcp.md), po angielsku). Asystent AI, taki jak Claude, może otwierać pliki programów Word, Excel i PowerPoint, odczytywać i edytować ich tekst, komórki, tabele i slajdy, cofać zmiany oraz zapisywać i eksportować pliki. Dostępne są tylko foldery, na które zezwolisz.
- **Tylko składniki bezpieczne do użytku komercyjnego**: każda biblioteka, od której zależymy, jest objęta licencją zezwalającą na użytek komercyjny, taką jak Apache-2.0, MIT lub BSD. Nie używamy bibliotek z licencjami copyleft (sprawdzane przy każdej zmianie za pomocą `cargo deny`).

## Motywacja

Udostępniamy ibisStorage — usługę przechowywania i udostępniania plików, podobną do Dysku Google. Musi ona wyświetlać podgląd plików Office i umożliwiać ich edycję online — szybko, wiernie i bez obciążania serwera. Dlatego tworzymy ibisOffice.

## Szybkość

Mniej znaczy szybciej. Liczby w nawiasach pokazują, ile razy dłużej niż ibisOffice trwało to w danym produkcie.

### Od otwarcia pliku do pierwszego ekranu

Przy uruchomionej już aplikacji: czas od polecenia otwarcia pliku do pełnego wyświetlenia pierwszej strony (w pptx pierwszego slajdu, w xlsx pierwszego ekranu pierwszego arkusza).

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Test szybkości otwierania: ibisOffice w porównaniu z Microsoft Office, LibreOffice i ONLYOFFICE" width="100%">
</p>

| Plik | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Prezentacja (.pptx)<br>31 slajdów, 35,9 MB | **0,59 s** | 2,16 s (3,7×) | 4,40 s (7,5×) | 4,75 s (8,1×) |
| Dokument (.docx)<br>140–154 strony w języku angielskim, 0,12 MB | **0,45 s** | 1,11 s (2,5×) | 1,70 s (3,8×) | 3,15 s (7,0×) |
| Arkusz kalkulacyjny (.xlsx)<br>22 arkusze, 29 wykresów, 589 000 formuł, 13,7 MB | **0,52 s** | 14,07 s (27,0×) | 6,82 s (13,1×) | 9,36 s (17,9×) |

Nagrywaliśmy okno aplikacji (do 60 klatek na sekundę) i na podstawie nagrania mierzyliśmy czas od żądania otwarcia do chwili, gdy obraz przestawał się zmieniać. Ostatnią klatkę sprawdzaliśmy wzrokowo.

### CSV z 1 000 000 wierszy: czas do pierwszego widoku

Przy uruchomionej już aplikacji: czas od polecenia otwarcia pliku CSV z 1 000 000 wierszy do wyświetlenia pierwszego ekranu gotowego do przeglądania, przewijania i powiększania.

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="Test szybkości pierwszego widoku pliku CSV z 1 000 000 wierszy: ibisOffice w porównaniu z Microsoft Excel, LibreOffice i ONLYOFFICE" width="100%">
</p>

| Plik | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Duży plik CSV (.csv)<br>1 048 576 wierszy, 20 kolumn, 116 MB<br>*(czas do pierwszego widoku)* | **0,78 s** | 11,30 s (14,5×) | 19,04 s (24,4×) | 137,3 s* (176,0×) |

\* ONLYOFFICE nie zdołał otworzyć pliku z 1 000 000 wierszy (przekroczono limit czasu po 5 minutach); wartość oszacowano jako 3,3-krotność jego czasu ładowania pliku z 300 000 wierszy (41,60 s).

### Konwersja do PDF

Czas od uruchomienia konwersji z wiersza polecenia do pełnego zapisania pliku PDF.

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="Test szybkości eksportu do PDF: ibisOffice w porównaniu z Microsoft Office, LibreOffice i ONLYOFFICE" width="100%">
</p>

| Plik | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Prezentacja (.pptx)<br>31 slajdów, 35,9 MB | **1,42 s** | 8,40 s (5,9×) | 32,26 s (22,8×) | 5,87 s (4,1×) |
| Dokument (.docx)<br>140–154 strony w języku angielskim, 0,12 MB | **0,69 s** | 12,49 s (18,1×) | 3,45 s (5,0×) | 4,19 s (6,1×) |
| Arkusz kalkulacyjny (.xlsx)<br>22 arkusze, 29 wykresów, 589 000 formuł, 13,7 MB | **7,26 s** | 42,94 s (5,9×) | 19,46 s (2,7×) | 24,89 s (3,4×) |

Metody konwersji: ibisOffice `ibisOffice --export pdf`; Microsoft Office: otwarcie i zapisanie jako PDF za pomocą AppleScript; LibreOffice `soffice --headless --convert-to pdf`; ONLYOFFICE: konwerter x2t dołączony do aplikacji.

### Warunki testu

- Środowisko: Apple M2 Pro, 16 GB pamięci, macOS 26.5.1. Wersje: ibisOffice 0.1.0 (kompilacja deweloperska), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0. Pomiary wykonano 29–30 września 2026 r.
- Każdy wynik pochodzi z pojedynczego przebiegu. Każdy przebieg rozpoczynano po zamknięciu wszystkich procesów aplikacji.
- Pliki utworzono z fikcyjnych danych oraz z publicznego dokumentu z usuniętymi metadanymi; są opublikowane w `test/benchmark/`.

## Zastosowania

### Aplikacja klasyczna (macOS, Windows, Linux)

- **Codzienne oprogramowanie biurowe**: twórz i edytuj dokumenty programów Word, Excel i PowerPoint i zapisuj je w tych samych formatach co Office.
- **Natychmiastowe sprawdzanie otrzymanych dokumentów**: otwieraj pliki z poczty e-mail lub czatu bez czekania i czytaj je dokładnie tak, jak zostały utworzone w Office. Duże skoroszyty i długie prezentacje również otwierają się szybko.
- **Eksport do PDF i obrazów**: eksportuj do PDF lub PNG z wiersza polecenia bez otwierania okna — gotowe do konwersji wsadowej i automatycznego przetwarzania na serwerach.

### Wersja internetowa (WebAssembly + WebGPU)

- **Używaj bez instalowania czegokolwiek**: wystarczy otworzyć ją w przeglądarce, aby przeglądać i edytować dokumenty na tym samym ekranie i z tym samym renderowaniem co w aplikacji klasycznej. Działa na komputerach, na których nie można instalować oprogramowania, oraz na komputerach współdzielonych.
- **Wbuduj przeglądanie i edycję dokumentów w systemy internetowe**: w systemach biznesowych, produktach SaaS i portalach przeglądaj i edytuj na miejscu załączone dokumenty programów Word, Excel i PowerPoint, wyglądające tak samo jak w Office.
- **Pracuj z dokumentami bez wysyłania ich na serwer**: renderowanie i edycja odbywają się w przeglądarce, więc po otwarciu pliku lokalnego jego zawartość nie jest wysyłana na żaden zewnętrzny serwer.

## Dodaj ibisOffice do swojego systemu internetowego

Najszybciej jest przez npm. Jedno polecenie dodaje wersję przeglądarkową do Twojego projektu:

```sh
npm install @ibisjp/ibis-office
```

Pakiet [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) zawiera edytor i moduł ładujący, który importuje Twoja strona. `npx ibis-office-copy public/ibisoffice` kopiuje edytor do folderu udostępnianego przez Twój serwer, a `npm update` pobiera kolejne wydanie. Bez npm użyj poniższego archiwum.

Wersja przeglądarkowa to zestaw plików statycznych. Pobierz [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) (wersja przeglądarkowa wydania [v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14)), sprawdź go za pomocą [jego sumy SHA-256](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256) i umieść na własnym serwerze internetowym. Twoja strona ładuje go w elemencie `iframe` i przekazuje ibisOffice kilka funkcji (wyświetlanie listy, otwieranie i zapisywanie plików); Twój system przechowuje pliki, logowanie i uprawnienia, a edytor działa w przeglądarce odwiedzającego.

Strona [Embedding the browser version](web-embedding.md) (po angielsku) opisuje pobieranie i sprawdzanie, minimalną konfigurację (gdzie umieścić pliki, ustawienia serwera, najmniejszą stronę otwierającą dokument) oraz wszystkie opcje, funkcje i zdarzenia.

## Kompilacja

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- W systemie Windows kompiluj poleceniem `cargo build --release -p ibis-office-app` (cały obszar roboczy zawiera skrzynkę przeznaczoną tylko dla systemu Linux); aplikacja to `target\release\ibisOffice.exe`.
- W systemie macOS `scripts/bundle-macos.sh --release` tworzy aplikację w `target/release/ibisOffice.app`.
- W systemie Linux `scripts/bundle-linux.sh --release` tworzy AppImage w `target/dist/ibisOffice-<version>-Linux.AppImage`, a `scripts/bundle-flatpak.sh --release` pakiet Flatpak w `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` (wymaga `flatpak-builder`).
- Wersję przeglądarkową skompiluj poleceniem `scripts/build-web.sh --release` i udostępnij folder `www/` (przeglądarki z obsługą WebGPU: Chrome, Edge, Safari 26 lub nowsza).

## Zaimplementowane funkcje

ibisOffice implementuje obszerny zestaw funkcji dla dokumentów programów Word (.docx), Excel (.xlsx) i PowerPoint (.pptx), ściśle zgodnych ze specyfikacją ECMA-376.

Pełną listę funkcji zaimplementowanych we wszystkich trzech formatach (ponad 1800 pozycji) znajdziesz tutaj (po angielsku):

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## Licencja

ibisOffice jest objęty **podwójną licencją: AGPL-3.0-only oraz licencją komercyjną**.

- **AGPL-3.0**: możesz bezpłatnie używać, modyfikować i rozpowszechniać oprogramowanie jako open source. Jeśli oferujesz zmodyfikowaną wersję jako usługę przez sieć, musisz również opublikować jej kod źródłowy na licencji AGPL-3.0. Zobacz [LICENSE](../LICENSE).
- **Licencja komercyjna**: jeśli wbudowujesz ibisOffice w produkt lub usługę, które nie mogą spełnić warunków AGPL-3.0 (opublikowania kodu źródłowego), skorzystaj z licencji komercyjnej. Zobacz [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md).

Wszystkie prawa autorskie do ibisOffice należą do ibis inc., co umożliwia oferowanie go na obu licencjach.

Używane przez nas składniki oraz informacje wymagane przez ich licencje są wymienione w pliku [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) (dla poszczególnych kompilacji: [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)). Nasze zmodyfikowane forki GPUI (Apache-2.0) są opublikowane jako [gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) i [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web).

## Współtworzenie

Zgłoszenia błędów, prośby i propozycje poprawek są mile widziane w Issues (obecnie nie przyjmujemy pull requestów). W przypadku zgłoszenia z kodem jednowierszowa odpowiedź akceptująca naszą [CLA](CLA.md) pozwala nam go wykorzystać; zobacz [CONTRIBUTING.md](CONTRIBUTING.md). Problemy z zabezpieczeniami zgłaszaj kanałami opisanymi w [SECURITY.md](SECURITY.md), a nie w Issues.

## Znaki towarowe

Microsoft, Microsoft Office, Microsoft 365, Word, Excel i PowerPoint są zastrzeżonymi znakami towarowymi lub znakami towarowymi firmy Microsoft Corporation w Stanach Zjednoczonych i innych krajach. LibreOffice jest zastrzeżonym znakiem towarowym lub znakiem towarowym The Document Foundation, a ONLYOFFICE — Ascensio System SIA. Wszystkie pozostałe nazwy firm i produktów są zastrzeżonymi znakami towarowymi lub znakami towarowymi ich właścicieli. ibisOffice nie jest powiązany z żadną z tych firm ani przez nie popierany lub sponsorowany.

Nazwa i logo ibisOffice są znakami towarowymi ibis inc. Zasady ich używania opisuje [TRADEMARK.md](TRADEMARK.md). Wszystko, co opiera się na ibisOffice, musi wyświetlać napis „Powered by ibisOffice”.

---

© ibis inc.
