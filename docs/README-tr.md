<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <b>Türkçe</b> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>Rust ve GPU ile geliştirilmiş, belgelerinizi Microsoft Office'in gösterdiği gibi birebir açan yeni nesil ofis paketi.</b><br>
  Word (.docx), Excel (.xlsx) ve PowerPoint (.pptx) — hızlı, doğru, her yerde.
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="ibisOffice içinde açılmış Word, Excel ve PowerPoint belgeleri" width="100%">
</p>

## ibisOffice nedir?

ibisOffice, Word, Excel ve PowerPoint belgelerini görüntülemek, düzenlemek ve kaydetmek için bir ofis paketidir. Tamamen Rust ile yazılmıştır ve her şeyi GPU üzerinde çizer. Aynı kod tabanı macOS, Windows ve Linux'ta masaüstü uygulaması olarak, ayrıca web tarayıcısında çalışır.

Amacımız basit: Microsoft Office'te hazırlanmış bir belge, ibisOffice'te açıldığında da aynı görünmelidir. Satır sonları, sayfa sonları, tablo kenarlıkları, hatta grafiklerdeki eksen işaretleri — her parçayı Office ile aynı sonucu verecek şekilde oluşturuyoruz.

## Başlarken

### Masaüstü uygulamasını indirin

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="Windows için indir" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64 bit)</small><br>
      <small>ARM64: aşağıdaki bağlantıya bakın</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="Mac için indir" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 veya üzeri (Apple silicon)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="Linux için indir" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**: `ibisOffice-0.8.14-Windows.zip` dosyasını indirip açın, ardından `ibisOffice` klasöründeki `ibisOffice.exe` dosyasını çalıştırın. Windows on ARM bilgisayarlarda (Snapdragon ve diğerleri) aynı şekilde [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip) dosyasını kullanın.
- **macOS**: `ibisOffice-0.8.14-macOS.zip` dosyasını indirip açın, ardından `ibisOffice.app` dosyasını Uygulamalar klasörünüze taşıyın.
- **Linux**: `ibisOffice-0.8.14-Linux.AppImage` dosyasını indirin, program olarak çalıştırılmasına izin verin (`chmod +x`) ve çift tıklayın. Başlıca masaüstü Linux dağıtımlarında çalışır (glibc 2.31 veya üzeri: Ubuntu, Debian, Fedora, Arch Linux vb.). Kurulum veya FUSE gerekmez.
  NixOS'ta [ibisOffice on NixOS](nixos.md) sayfasına bakın (yalnızca İngilizce).
- **Web sürümünü deneyin**: [playground](https://ibisjp.github.io/ibis-office/) adresini tarayıcınızda açın — kurulum gerekmez (WebGPU destekleyen bir tarayıcı gerekir). Örnek Word, Excel ve PowerPoint belgelerini açın ve hemen deneyin.
- **Değişiklik günlüğü**: sürüm notları ve son güncellemeler için [CHANGELOG.md](../CHANGELOG.md) dosyasına bakın.
- **Videoyu izleyin**: ibisOffice'in tanıtımı (YouTube).

  [![ibisOffice tanıtım videosu](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **Komut satırı arayüzü**: pencere açmadan toplu PDF/PNG dönüştürme, yazdırma ayarları ve performans ölçümü için [Komut Satırı Seçenekleri](cli-options.md) sayfasına bakın (yalnızca İngilizce).
- **MCP**: ibisOffice'i ChatGPT, Claude Code, Codex, Antigravity ve Visual Studio Code gibi yapay zekâ araçlarından yönetin. Kurulum için [MCP](mcp.md) sayfasına bakın (yalnızca İngilizce).
- **Web sürümünü gömme**: web sunucunuza koyun ve belgeleri sisteminizden açın; sayfanıza olay gönderen isteğe bağlı Kapat ve İndir düğmeleriyle birlikte kullanılabilir. Bkz. [Web sürümünü gömme](web-embedding.md) (yalnızca İngilizce).

## Hedefler

ibisOffice, dünya standartlarında açık kaynaklı bir ofis paketi olmayı hedefler.

- **Hız ve sağlamlık**: bellek açısından güvenli Rust kodu; büyük belgeleri hızla açar ve çökmez.
- **Microsoft Office ile aynı görünüm**: metin konumları, satır sonları, sayfa sonları, tablolar, grafikler ve şekiller Office'in çizdiği gibi çizilir.
- **Microsoft Office dosyaları olarak kalan dosyalar**: açın, kaydedin, ardından Office'te yeniden açın — içerikte ya da düzende hiçbir şey kaybolmaz.
- **Her işletim sistemi**: masaüstü uygulaması macOS, Windows ve Linux'ta aynı şekilde çalışır ve görünür.
- **Tarayıcıda yerel hız**: WebAssembly ve WebGPU sayesinde kurulum gerektirmez.
- **Gerçek zamanlı ortak çalışma**: sunucu sürümüyle birden fazla kişi aynı belgeyi aynı anda düzenleyebilir.

## Özellikler

### Üç biçim, tek uygulama

- **Belgeler (.docx)**: paragraflar ve stiller, madde imleri ve numaralandırma, tablolar, sütunlar, dikey metin, ruby ve Doğu Asya tipografisi, dipnotlar ve sonnotlar, üstbilgi ve altbilgi, alanlar (sayfa numaraları, içindekiler, dizinler, çapraz başvurular), denklemler (OMML, LaTeX, UnicodeMath), şekiller, görseller, grafikler, SmartArt, mürekkep açıklamaları, değişiklikleri izleme ve yorumlar, birleştirme (mail merge), içerik denetimleri, belge koruması ve biçim dönüştürme (.doc, .rtf, .odt, .html, .txt, .pdf).
- **Elektronik tablolar (.xlsx)**: 500'den fazla çalışma sayfası işlevi, dinamik diziler ve taşma, `LET` ve `LAMBDA`, yapılandırılmış ve 3B başvurular, koşullu biçimlendirme (veri çubukları, renk ölçekleri, simge kümeleri), sayı biçimleri (Japon dönemleri ve özel biçimler dahil), hücre içinde zengin metin ve sesli okunuş kılavuzları (furigana), otomatik filtre, çok sütunlu sıralama, tablolar, pivot tablolar ve pivot grafikler, dilimleyiciler ve zaman çizelgeleri, 2B/3B grafikler ve Office 2016 ve sonrasının grafikleri (Waterfall, Treemap, Sunburst, Histogram, Pareto, Box & Whisker, Funnel), mini grafikler, form denetimleri, mürekkep açıklamaları, veri doğrulama, Akıllı Doldurma, konsolidasyon, ara toplamlar, Ne-Olursa Analizi (Hedef Ara, Veri Tabloları, Senaryo Yöneticisi, Tahmin Sayfası, Çözücü), Power Query veri tabloları, iş parçacıklı yorumlar ve notlar, sayfa ve çalışma kitabı koruması ve biçim dönüştürme (.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf).
- **Sunumlar (.pptx)**: slayt ana sayfaları, yerleşimler, temalar ve varyantlar, özel slayt boyutları, bölümler, üstbilgi ve altbilgiler, konuşmacı notları ve dağıtım belgeleri; şekiller (ECMA-376'nın 187 önayarlı geometrisinin tamamı, birleştirme işlemleri, köşe noktası düzenleme, 3B döndürme, pah ve ekstrüzyon), WordArt ve metin efektleri, denklemler, tablolar, grafikler, SmartArt, resimler (şekle kırpma, sanatsal efektler, arka plan kaldırma), 3B modeller, video ve ses (kırpma, solma, yer imleri, kapalı altyazılar), mürekkep açıklamaları, eylem düğmeleri ve yakınlaştırma bağlantıları; animasyonlar (giriş, vurgu, çıkış, hareket yolları, tetikleyiciler, grafik ve SmartArt'ın adım adım oluşturulması), slayt geçişleri (Morph ve ses efektleri dahil), slayt gösterileri ve Sunum Görünümü (çift ekran, teleprompter, lazer ve kalem açıklamaları), özel gösteriler, prova ve kayıt önizlemesi, yorumlar, sunum karşılaştırma, erişilebilirlik denetleyicisi, parola ile şifreleme ve biçim dönüştürme/dışa aktarma (.ppt, .odp, .ppsx, .potx, .pdf, .png, animasyonlu .gif).
- **Makro içeren dosyalar** (.docm, .xlsm, .pptm) da açılır ve kaydedilir. Windows, macOS ve Linux'ta bir çalışma kitabının VBA makroları, **Makroları Etkinleştir** düğmesine bastıktan sonra çalıştırılabilir, düzenlenebilir ve hataları ayıklanabilir; ondan önce hiçbiri çalışmaz. Bu özellik deneyseldir. Belgelerdeki ve sunulardaki makrolar ile tarayıcıdaki ve telefonlardaki tüm makrolar olduğu gibi korunur ve çalıştırılmaz.

### Uyumluluk, göze değil ölçüme dayalı

Görsel uyumluluğu ölçerek doğruluyoruz. Her özellik için test belgeleri oluşturuyor ve gerçek Word, Excel ve PowerPoint'in ürettiği PDF ile ibisOffice'in çizdiğini piksel piksel karşılaştırıyoruz. ibisOffice'in kaydettiği dosyaların Office'te onarım istemeden açıldığı kontrol edilir.

### GPU üzerinde çizilen hızlı ekran

Ekran GPU üzerinde çizilir (macOS'ta Metal, Windows'ta DirectX, Linux'ta Vulkan, tarayıcıda WebGPU); bu sayede kaydırma, yakınlaştırma ve çalışma sayfası geçişleri akıcıdır. Arayüz, yüksek performanslı Zed editörü için geliştirilen UI çatısı GPUI ile oluşturulmuştur.

### Masaüstü ve tarayıcı

Aynı Rust kodu hem yerel uygulama olarak hem de WebAssembly olarak tarayıcının içinde çalışır.

## Güçlü yanlar

- **Rust ile sıfırdan yazılmış yeni bir uygulama**: eski ofis paketlerinden miras kalan kod yok. Bellek açısından güvenli, paralel ve hızlı.
- **İşlemle garanti edilen çizim uyumluluğu**: 70.000'den fazla test, ibisOffice'in çıktısını Office'in çıktısıyla sürekli olarak piksel piksel karşılaştırır.
- **Her düzenleme bir "komuttur"**: her değişiklik yalnızca kimlikleri ve son değerleri taşıyan bir komut üzerinden yapılır. Geri alma ve yineleme birimi budur; ortak düzenlemede sunucuyla alışverişe giren birim de budur.
- **Standarda sadık**: dosyalar Office Open XML için uluslararası standarda (ECMA-376 / ISO/IEC 29500 / JIS X 4191) uygun olarak okunur ve yazılır. Şekil çizgileri gibi yerleşik tanımlar, Ecma tarafından dağıtılan resmi ECMA-376 verilerini değiştirilmeden kullanır.
- **MCP ile yapay zekâ destekli**: `ibisOffice --mcp` (Windows'ta `ibisOffice-mcp.exe`) ibisOffice'i bir MCP (Model Context Protocol) sunucusu olarak çalıştırır (bkz. [ibisOffice'i bir yapay zekâ asistanından kullanma](mcp.md), yalnızca İngilizce). Claude gibi bir yapay zekâ asistanı Word, Excel ve PowerPoint dosyalarını açabilir, metinlerini, hücrelerini, tablolarını ve slaytlarını okuyup düzenleyebilir, düzenlemeleri geri alabilir ve dosyaları kaydedebilir ya da dışa aktarabilir. Yalnızca izin verdiğiniz klasörlere erişilebilir.
- **Yalnızca ticari kullanıma güvenli bileşenler**: bağımlı olduğumuz tüm kütüphaneler Apache-2.0, MIT veya BSD gibi ticari kullanıma izin veren lisanslara sahiptir. Copyleft kütüphaneler kullanılmaz (her değişiklikte `cargo deny` ile denetlenir).

## Motivasyon

Google Drive benzeri bir dosya depolama ve paylaşım hizmeti olan ibisStorage'ı sunuyoruz. Bu hizmetin Office dosyalarını çevrimiçi olarak önizlemesi ve düzenlemesi gerekiyor — hızlı, doğru ve sunucuya yük bindirmeden. Bu yüzden ibisOffice'i geliştiriyoruz.

## Hız

Küçük olan daha hızlıdır. Parantez içindeki rakamlar, her bir ürünün ibisOffice'e kıyasla kaç kat daha uzun sürdüğünü gösterir.

### Dosyayı açmaktan ilk ekrana kadar

Uygulama zaten çalışırken, dosyayı açma isteğinden ilk sayfanın (pptx için ilk slayt, xlsx için ilk çalışma sayfasının ilk ekranı) tamamen görüntülenmesine kadar geçen süre.

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Dosya | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Sunum (.pptx)<br>31 slayt, 35.9 MB | **0.59 sn** | 2.16 sn (3.7×) | 4.40 sn (7.5×) | 4.75 sn (8.1×) |
| Belge (.docx)<br>İngilizce 140–154 sayfa, 0.12 MB | **0.45 sn** | 1.11 sn (2.5×) | 1.70 sn (3.8×) | 3.15 sn (7.0×) |
| Elektronik tablo (.xlsx)<br>22 çalışma sayfası, 29 grafik, 589.000 formül, 13.7 MB | **0.52 sn** | 14.07 sn (27.0×) | 6.82 sn (13.1×) | 9.36 sn (17.9×) |

Uygulama penceresini kaydettik (saniyede en fazla 60 kare) ve açma isteğinden ekran değişmeyi bırakana kadar geçen süreyi videodan ölçtük. Son kare gözle kontrol edildi.

### 1.000.000 satırlık CSV: ilk görünüme kadar süre

Uygulama zaten çalışırken, 1.000.000 satırlık bir CSV dosyasını açma isteğinden ilk ekranın görüntülenip görüntüleme, kaydırma ve yakınlaştırma için etkileşimli hale gelmesine kadar geçen süre.

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Dosya | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Büyük CSV (.csv)<br>1.048.576 satır, 20 sütun, 116 MB<br>*(İlk görünüme kadar süre)* | **0.78 sn** | 11.30 sn (14.5×) | 19.04 sn (24.4×) | 137.3 sn* (176.0×) |

\* ONLYOFFICE 1.000.000 satırlık dosyayı açamadı (5 dakika sonra zaman aşımı); 300.000 satır yükleme süresinin (41.60 sn) 3,3 katı olarak tahmin edildi.

### PDF'e dönüştürme

Komut satırından dönüştürme başlatıldığı andan PDF'in tamamen yazıldığı ana kadar geçen süre.

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Dosya | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Sunum (.pptx)<br>31 slayt, 35.9 MB | **1.42 sn** | 8.40 sn (5.9×) | 32.26 sn (22.8×) | 5.87 sn (4.1×) |
| Belge (.docx)<br>İngilizce 140–154 sayfa, 0.12 MB | **0.69 sn** | 12.49 sn (18.1×) | 3.45 sn (5.0×) | 4.19 sn (6.1×) |
| Elektronik tablo (.xlsx)<br>22 çalışma sayfası, 29 grafik, 589.000 formül, 13.7 MB | **7.26 sn** | 42.94 sn (5.9×) | 19.46 sn (2.7×) | 24.89 sn (3.4×) |

Dönüştürme yöntemleri: ibisOffice `ibisOffice --export pdf` ile; Microsoft Office AppleScript üzerinden açılıp PDF olarak kaydedilerek; LibreOffice `soffice --headless --convert-to pdf` ile; ONLYOFFICE uygulamanın yanında gelen x2t dönüştürücüsüyle.

### Test koşulları

- Ortam: Apple M2 Pro, 16 GB bellek, macOS 26.5.1. Sürümler: ibisOffice 0.1.0 (geliştirme derlemesi), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0. 29–30 Eylül 2026 tarihlerinde ölçülmüştür.
- Her rakam tek bir çalıştırmanın sonucudur. Her çalıştırma, uygulamanın tüm süreçleri kapatılmış halde başlatıldı.
- Dosyalar kurgusal verilerden ve meta verileri kaldırılmış açık bir belgeden hazırlanmıştır ve `test/benchmark/` içinde yayımlanmaktadır.

## Kullanım alanları

### Masaüstü uygulaması (macOS, Windows, Linux)

- **Günlük ofis yazılımınız**: Word, Excel ve PowerPoint belgelerini oluşturun ve düzenleyin, Office ile aynı biçimlerde kaydedin.
- **Aldığınız belgeleri anında kontrol edin**: e-posta veya sohbetten gelen dosyaları beklemeden açın ve Office'te hazırlandığı gibi okuyun. Büyük çalışma kitapları ve uzun sunumlar da hızlı açılır.
- **PDF ve görsellere aktarın**: pencere açmadan komut satırından PDF veya PNG'ye aktarın — sunucularda toplu dönüştürme ve otomatik işlemler için hazır.

### Web sürümü (WebAssembly + WebGPU)

- **Hiçbir şey kurmadan kullanın**: masaüstü uygulamasıyla aynı ekran ve aynı çizimle belgeleri görüntülemek ve düzenlemek için tarayıcıda açmanız yeter. Yazılım kurulamayan bilgisayarlarda ve ortak kullanılan makinelerde de çalışır.
- **Belge görüntüleme ve düzenlemeyi web sistemlerinize ekleyin**: iş sistemlerinde, SaaS ürünlerinde ve portallarda, ekli Word, Excel ve PowerPoint belgelerini yerinde görüntüleyin ve düzenleyin; Office'te göründüğü gibi görünürler.
- **Belgeleri sunucuya göndermeden işleyin**: çizim ve düzenleme tarayıcının içinde gerçekleşir; bu yüzden yerel bir dosyayı açtığınızda içeriği hiçbir dış sunucuya gönderilmez.

## ibisOffice'i web sisteminize ekleyin

En hızlı yol npm'dir. Tek bir komutla tarayıcı sürümünü projenize eklersiniz:

```sh
npm install @ibisjp/ibis-office
```

[`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) paketi, düzenleyiciyi ve sayfanızın içe aktardığı yükleyiciyi içerir. `npx ibis-office-copy public/ibisoffice` düzenleyiciyi sunucunuzun sunduğu klasöre kopyalar, `npm update` ise bir sonraki sürümü alır. npm kullanmıyorsanız aşağıdaki arşivi kullanın.

Tarayıcı sürümü bir dizi statik dosyadır. [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) dosyasını indirin ([v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14) sürümünün tarayıcı sürümü), [SHA-256 değeriyle](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256) doğrulayın ve kendi web sunucunuza koyun. Sayfanız bunu bir `iframe` içinde yükler ve ibisOffice'e birkaç işlev (dosyaları listeleme, açma ve kaydetme) sağlar; dosyaları, oturum açmayı ve izinleri sisteminiz yönetir, düzenleyici ise ziyaretçinin tarayıcısında çalışır.

[Web sürümünü gömme](web-embedding.md) (yalnızca İngilizce) sayfasında indirme ve doğrulama, en küçük kurulum (dosyaların nereye konacağı, sunucu ayarları, bir belge açan en küçük sayfa) ile tüm seçenek, işlev ve olaylar anlatılmaktadır.

## Derleme

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- Windows'ta `cargo build --release -p ibis-office-app` ile derleyin (çalışma alanının tamamı yalnızca Linux'a özgü bir crate içerir); uygulama `target\release\ibisOffice.exe` konumundadır.
- macOS'ta `scripts/bundle-macos.sh --release` uygulamayı `target/release/ibisOffice.app` konumunda derler.
- Linux'ta `scripts/bundle-linux.sh --release` AppImage'ı `target/dist/ibisOffice-<version>-Linux.AppImage` konumunda, `scripts/bundle-flatpak.sh --release` Flatpak paketini `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` konumunda derler (`flatpak-builder` gerekir).
- Tarayıcı sürümü için `scripts/build-web.sh --release` ile derleyin ve `www/` klasörünü sunun (WebGPU destekli tarayıcılar: Chrome, Edge, Safari 26 veya üzeri).

## Uygulanan özellikler

ibisOffice, Word (.docx), Excel (.xlsx) ve PowerPoint (.pptx) belgeleri için ECMA-376 belirtimine tam uyumlu, kapsamlı bir özellik kümesi uygular.

Üç biçimin tamamı için uygulanan özelliklerin tam listesi (1.800'den fazla madde) için bkz.:

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## Lisans

ibisOffice, **AGPL-3.0-only ve ticari lisans ile çift lisanslıdır**.

- **AGPL-3.0**: açık kaynak olarak ücretsiz kullanabilir, değiştirebilir ve dağıtabilirsiniz. Değiştirilmiş bir sürümü ağ üzerinden hizmet olarak sunarsanız, kaynak kodunu da AGPL-3.0 altında yayımlamanız gerekir. Bkz. [LICENSE](../LICENSE).
- **Ticari lisans**: ibisOffice'i AGPL-3.0 koşullarını (kaynak kodun yayımlanması) karşılayamayan bir ürüne veya hizmete dahil ediyorsanız ticari lisansı kullanın. Bkz. [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md).

ibisOffice'in tüm telif hakları ibis inc.'e aittir; bu sayede iki lisans altında da sunulabilir.

Kullandığımız bileşenler ve lisanslarının gerektirdiği bildirimler [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) dosyasında listelenmiştir (her derleme için: [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)). Değiştirdiğimiz GPUI (Apache-2.0) çatalları [gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) ve [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web) olarak yayımlanmıştır.

## Katkıda bulunma

Issues bölümünde hata raporları, istekler ve önerilen düzeltmeler memnuniyetle karşılanır (şu anda pull request kabul etmiyoruz). Kod içeren bir issue için [CLA](CLA.md) metnimize tek satırlık bir yanıt vermeniz, kullanmamıza olanak tanır; bkz. [CONTRIBUTING.md](CONTRIBUTING.md) (yalnızca İngilizce). Güvenlik sorunlarını Issues yerine [SECURITY.md](SECURITY.md) içindeki kanallardan bildirin.

## Ticari markalar

Microsoft, Microsoft Office, Microsoft 365, Word, Excel ve PowerPoint, Microsoft Corporation'ın Amerika Birleşik Devletleri ve diğer ülkelerdeki tescilli ticari markaları veya ticari markalarıdır. LibreOffice, The Document Foundation'ın; ONLYOFFICE ise Ascensio System SIA'nın tescilli ticari markası veya ticari markasıdır. Diğer tüm şirket ve ürün adları, ilgili sahiplerinin tescilli ticari markaları veya ticari markalarıdır. ibisOffice bu şirketlerden hiçbiriyle bağlantılı değildir ve onlar tarafından onaylanmamış ya da desteklenmemektedir.

ibisOffice adı ve logosu ibis inc.'in ticari markalarıdır. Bunların nasıl kullanılacağı için [TRADEMARK.md](TRADEMARK.md) (yalnızca İngilizce) dosyasına bakın. ibisOffice temel alınarak yapılan her ürün "Powered by ibisOffice" ifadesini göstermelidir.

---

© ibis inc.
