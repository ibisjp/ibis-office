<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <b>Tiếng Việt</b> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>Bộ ứng dụng văn phòng thế hệ mới, được xây dựng bằng Rust và GPU, mở tài liệu của bạn đúng như Microsoft Office hiển thị.</b><br>
  Word (.docx), Excel (.xlsx) và PowerPoint (.pptx) — nhanh, chính xác, dùng được ở mọi nơi.
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="Tài liệu Word, Excel và PowerPoint được mở trong ibisOffice" width="100%">
</p>

## ibisOffice là gì?

ibisOffice là bộ ứng dụng văn phòng để xem, chỉnh sửa và lưu tài liệu Word, Excel và PowerPoint. Toàn bộ được viết bằng Rust và mọi thứ đều được vẽ trên GPU. Cùng một mã nguồn chạy được dưới dạng ứng dụng máy tính trên macOS, Windows và Linux, và cả trên trình duyệt web.

Mục tiêu của chúng tôi rất đơn giản: một tài liệu được tạo trong Microsoft Office phải trông giống hệt khi bạn mở nó trong ibisOffice. Ngắt dòng, ngắt trang, đường viền bảng, thậm chí cả vạch chia trục của biểu đồ — chúng tôi xây dựng từng phần để cho ra kết quả giống với Office.

## Bắt đầu

### Tải ứng dụng máy tính

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="Tải về cho Windows" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64-bit)</small><br>
      <small>ARM64: xem liên kết bên dưới</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="Tải về cho Mac" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 trở lên (Apple silicon)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="Tải về cho Linux" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**: tải và giải nén `ibisOffice-0.8.14-Windows.zip`, sau đó chạy `ibisOffice.exe` trong thư mục `ibisOffice`. Trên máy tính Windows on ARM (Snapdragon và các loại khác), hãy dùng tương tự với [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip).
- **macOS**: tải và giải nén `ibisOffice-0.8.14-macOS.zip`, sau đó chuyển `ibisOffice.app` vào thư mục Applications.
- **Linux**: tải `ibisOffice-0.8.14-Linux.AppImage`, cho phép chạy như một chương trình (`chmod +x`) rồi nhấp đúp. Chạy được trên các bản phân phối Linux máy tính phổ biến (glibc 2.31 trở lên: Ubuntu, Debian, Fedora, Arch Linux, v.v.). Không cần cài đặt hay FUSE.
  Trên NixOS, xem [ibisOffice on NixOS](nixos.md) (chỉ có tiếng Anh).
- **Dùng thử phiên bản web**: mở [playground](https://ibisjp.github.io/ibis-office/) trong trình duyệt — không cần cài đặt (trình duyệt có hỗ trợ WebGPU). Mở các tài liệu mẫu Word, Excel và PowerPoint và dùng thử ngay.
- **Nhật ký thay đổi**: xem [CHANGELOG.md](../CHANGELOG.md) để biết ghi chú phát hành và các cập nhật gần đây.
- **Xem video**: giới thiệu về ibisOffice (YouTube).

  [![Video giới thiệu ibisOffice](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **Giao diện dòng lệnh**: để chuyển đổi hàng loạt sang PDF/PNG không cần cửa sổ, thiết lập in và đo hiệu năng, xem [Tùy chọn dòng lệnh](cli-options.md) (chỉ có tiếng Anh).
- **MCP**: điều khiển ibisOffice từ các công cụ AI như ChatGPT, Claude Code, Codex, Antigravity và Visual Studio Code. Về cách thiết lập, xem [MCP](mcp.md) (chỉ có tiếng Anh).
- **Nhúng phiên bản web**: đặt phiên bản này trên máy chủ web của riêng bạn và mở tài liệu từ hệ thống của bạn, với các nút Đóng và Tải xuống tùy chọn để gửi sự kiện tới trang của bạn; xem [Nhúng phiên bản web](web-embedding.md) (chỉ có tiếng Anh).

## Mục tiêu

ibisOffice hướng tới trở thành bộ ứng dụng văn phòng mã nguồn mở đẳng cấp thế giới.

- **Tốc độ và độ ổn định**: mã Rust an toàn bộ nhớ, mở nhanh các tài liệu lớn và không bị treo.
- **Trông giống Microsoft Office**: vị trí văn bản, ngắt dòng, ngắt trang, bảng, biểu đồ và hình vẽ được vẽ đúng như Office vẽ.
- **Tệp vẫn là tệp Microsoft Office**: mở và lưu, rồi mở lại trong Office — không mất gì trong nội dung hay bố cục.
- **Mọi hệ điều hành**: ứng dụng máy tính hoạt động và có giao diện giống nhau trên macOS, Windows và Linux.
- **Tốc độ gốc trên trình duyệt**: nhờ WebAssembly và WebGPU, không cần cài đặt.
- **Cộng tác thời gian thực**: với phiên bản máy chủ, nhiều người có thể cùng chỉnh sửa một tài liệu cùng lúc.

## Tính năng

### Ba định dạng, một ứng dụng

- **Tài liệu (.docx)**: đoạn văn và kiểu, danh sách dấu đầu dòng và đánh số, bảng, cột, văn bản dọc, ruby và kiểu chữ Đông Á, chú thích cuối trang và cuối tài liệu, tiêu đề đầu và chân trang, trường (số trang, mục lục, bảng chỉ mục, tham chiếu chéo), công thức (OMML, LaTeX, UnicodeMath), hình dạng, hình ảnh, biểu đồ, SmartArt, chú thích bằng bút mực, theo dõi thay đổi và nhận xét, trộn thư, điều khiển nội dung, bảo vệ tài liệu, và chuyển đổi định dạng (.doc, .rtf, .odt, .html, .txt, .pdf).
- **Bảng tính (.xlsx)**: hơn 500 hàm bảng tính, mảng động và tràn kết quả, `LET` và `LAMBDA`, tham chiếu có cấu trúc và tham chiếu 3D, định dạng có điều kiện (thanh dữ liệu, thang màu, bộ biểu tượng), định dạng số (bao gồm niên hiệu Nhật Bản và định dạng tùy chỉnh), văn bản định dạng và chú âm (furigana) trong ô, AutoFilter, sắp xếp nhiều cột, bảng, PivotTable và PivotChart, bộ lọc nhanh (slicer) và dòng thời gian, biểu đồ 2D/3D và biểu đồ từ Office 2016 trở lên (Waterfall, Treemap, Sunburst, Histogram, Pareto, Box & Whisker, Funnel), sparkline, điều khiển biểu mẫu, chú thích bằng bút mực, xác thực dữ liệu, Flash Fill, hợp nhất, tổng phụ, phân tích What-If (Goal Seek, Data Table, Scenario Manager, Forecast Sheet, Solver), bảng dữ liệu Power Query, nhận xét theo chuỗi và ghi chú, bảo vệ trang tính và sổ làm việc, và chuyển đổi định dạng (.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf).
- **Bài trình bày (.pptx)**: slide master, bố cục, chủ đề và biến thể, kích thước slide tùy chỉnh, phần, tiêu đề đầu và chân trang, ghi chú người thuyết trình và tài liệu phát tay; hình dạng (cả 187 hình học xác định sẵn của ECMA-376, thao tác gộp logic, chỉnh sửa đỉnh, xoay 3D, vát cạnh và đùn), WordArt và hiệu ứng văn bản, công thức, bảng, biểu đồ, SmartArt, hình ảnh (cắt theo hình, hiệu ứng nghệ thuật, xóa nền), mô hình 3D, video và âm thanh (cắt, mờ dần, dấu trang, phụ đề chú thích), chú thích bằng bút mực, nút hành động và liên kết thu phóng; hoạt ảnh (xuất hiện, nhấn mạnh, biến mất, đường chuyển động, trình kích hoạt, các bước xây dựng biểu đồ và SmartArt), chuyển đổi slide (bao gồm Morph và hiệu ứng âm thanh), trình chiếu và Chế độ trình bày (hai màn hình, máy nhắc chữ, bút laser và chú thích bằng bút), trình chiếu tùy chỉnh, xem trước diễn tập và ghi hình, nhận xét, so sánh bài trình bày, trình kiểm tra khả năng truy cập, mã hóa bằng mật khẩu, và chuyển đổi/xuất định dạng (.ppt, .odp, .ppsx, .potx, .pdf, .png, .gif động).
- **Tệp có macro** (.docm, .xlsm, .pptm) cũng được mở và lưu. Trên Windows, macOS và Linux, macro VBA của sổ làm việc có thể được chạy, chỉnh sửa và gỡ lỗi sau khi bạn nhấn **Bật macro**; trước đó không macro nào được chạy. Tính năng này đang ở giai đoạn thử nghiệm. Macro trong tài liệu và bản trình bày, cùng mọi macro trong trình duyệt và trên điện thoại, được giữ nguyên và không được chạy.

### Tương thích được đo lường, không phải ước lượng bằng mắt

Chúng tôi kiểm chứng khả năng tương thích hình ảnh bằng cách đo lường. Với mỗi tính năng, chúng tôi tạo tài liệu thử nghiệm và so sánh từng điểm ảnh giữa PDF do Word, Excel và PowerPoint thực tế tạo ra với những gì ibisOffice vẽ. Các tệp do ibisOffice lưu được kiểm tra để mở trong Office mà không cần sửa chữa.

### Màn hình nhanh, được vẽ trên GPU

Màn hình được vẽ trên GPU (Metal trên macOS, DirectX trên Windows, Vulkan trên Linux, WebGPU trên trình duyệt), nên cuộn, thu phóng và chuyển trang tính đều mượt. Giao diện được xây dựng bằng GPUI, khung giao diện được tạo ra cho trình soạn thảo hiệu năng cao Zed.

### Máy tính và trình duyệt

Cùng một mã Rust chạy được dưới dạng ứng dụng gốc và, dưới dạng WebAssembly, bên trong trình duyệt.

## Điểm mạnh

- **Một cài đặt mới, viết lại từ đầu bằng Rust**: không kế thừa mã cũ từ các bộ ứng dụng văn phòng đời trước. An toàn bộ nhớ, xử lý song song và nhanh.
- **Tương thích hiển thị, được bảo đảm bằng quy trình**: hơn 70.000 bài kiểm thử liên tục so sánh kết quả của ibisOffice với Office, từng điểm ảnh một.
- **Mỗi chỉnh sửa là một "lệnh"**: mọi thay đổi đều đi qua một lệnh chỉ mang ID và giá trị cuối cùng. Đó là đơn vị của hoàn tác và làm lại, cũng là đơn vị trao đổi với máy chủ khi chỉnh sửa cộng tác.
- **Trung thành với tiêu chuẩn**: tệp được đọc và ghi theo tiêu chuẩn quốc tế về Office Open XML (ECMA-376 / ISO/IEC 29500 / JIS X 4191). Các định nghĩa tích hợp sẵn, như đường viền hình dạng, dùng dữ liệu ECMA-376 chính thức do Ecma phát hành, không chỉnh sửa.
- **Thân thiện với AI, qua MCP**: `ibisOffice --mcp` (trên Windows là `ibisOffice-mcp.exe`) chạy ibisOffice như một máy chủ MCP (Model Context Protocol) (xem [Dùng ibisOffice từ trợ lý AI](mcp.md), chỉ có tiếng Anh). Một trợ lý AI như Claude có thể mở tệp Word, Excel và PowerPoint, đọc và chỉnh sửa văn bản, ô, bảng và slide, hoàn tác chỉnh sửa, rồi lưu hoặc xuất tệp. Chỉ những thư mục bạn cho phép mới được truy cập.
- **Chỉ dùng các thành phần an toàn cho thương mại**: mọi thư viện chúng tôi phụ thuộc đều theo giấy phép cho phép sử dụng thương mại, như Apache-2.0, MIT hay BSD. Không dùng thư viện copyleft (được kiểm tra ở mọi thay đổi bằng `cargo deny`).

## Lý do phát triển

Chúng tôi cung cấp ibisStorage, một dịch vụ lưu trữ và chia sẻ tệp như Google Drive. Dịch vụ này cần xem trước và chỉnh sửa tệp Office trực tuyến — nhanh, chính xác và không gây tải cho máy chủ. Đó là lý do chúng tôi xây dựng ibisOffice.

## Tốc độ

Càng nhỏ càng nhanh. Con số trong ngoặc cho biết mỗi sản phẩm mất gấp bao nhiêu lần so với ibisOffice.

### Từ lúc mở tệp đến màn hình đầu tiên

Khi ứng dụng đã chạy, khoảng thời gian từ lúc yêu cầu mở tệp đến khi trang đầu tiên (slide đầu tiên với pptx, màn hình đầu tiên của trang tính đầu tiên với xlsx) hiển thị đầy đủ.

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Tệp | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Bài trình bày (.pptx)<br>31 slide, 35.9 MB | **0.59 s** | 2.16 s (3.7×) | 4.40 s (7.5×) | 4.75 s (8.1×) |
| Tài liệu (.docx)<br>140–154 trang tiếng Anh, 0.12 MB | **0.45 s** | 1.11 s (2.5×) | 1.70 s (3.8×) | 3.15 s (7.0×) |
| Bảng tính (.xlsx)<br>22 trang tính, 29 biểu đồ, 589.000 công thức, 13.7 MB | **0.52 s** | 14.07 s (27.0×) | 6.82 s (13.1×) | 9.36 s (17.9×) |

Chúng tôi ghi lại cửa sổ ứng dụng (tối đa 60 khung hình mỗi giây) và đo từ video khoảng thời gian từ lúc yêu cầu mở đến khi màn hình ngừng thay đổi. Khung hình cuối được kiểm tra bằng mắt.

### CSV 1.000.000 dòng: thời gian đến lần xem đầu tiên

Khi ứng dụng đã chạy, khoảng thời gian từ lúc yêu cầu mở tệp CSV 1.000.000 dòng đến khi màn hình đầu tiên hiển thị và có thể xem, cuộn và thu phóng.

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Tệp | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| CSV lớn (.csv)<br>1.048.576 dòng, 20 cột, 116 MB<br>*(Thời gian đến lần xem đầu tiên)* | **0.78 s** | 11.30 s (14.5×) | 19.04 s (24.4×) | 137.3 s* (176.0×) |

\* ONLYOFFICE không mở được tệp 1.000.000 dòng (hết thời gian chờ sau 5 phút); ước tính bằng 3,3 lần thời gian tải 300.000 dòng (41.60 s).

### Chuyển đổi sang PDF

Thời gian từ khi bắt đầu chuyển đổi bằng dòng lệnh đến khi PDF được ghi xong hoàn toàn.

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| Tệp | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| Bài trình bày (.pptx)<br>31 slide, 35.9 MB | **1.42 s** | 8.40 s (5.9×) | 32.26 s (22.8×) | 5.87 s (4.1×) |
| Tài liệu (.docx)<br>140–154 trang tiếng Anh, 0.12 MB | **0.69 s** | 12.49 s (18.1×) | 3.45 s (5.0×) | 4.19 s (6.1×) |
| Bảng tính (.xlsx)<br>22 trang tính, 29 biểu đồ, 589.000 công thức, 13.7 MB | **7.26 s** | 42.94 s (5.9×) | 19.46 s (2.7×) | 24.89 s (3.4×) |

Phương pháp chuyển đổi: ibisOffice dùng `ibisOffice --export pdf`; Microsoft Office: mở và lưu thành PDF qua AppleScript; LibreOffice dùng `soffice --headless --convert-to pdf`; ONLYOFFICE: bộ chuyển đổi x2t đi kèm ứng dụng.

### Điều kiện đo

- Môi trường: Apple M2 Pro, 16 GB bộ nhớ, macOS 26.5.1. Phiên bản: ibisOffice 0.1.0 (bản phát triển), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0. Đo vào ngày 29–30 tháng 9 năm 2026.
- Mỗi con số là kết quả của một lần chạy. Mọi lần chạy đều bắt đầu khi toàn bộ tiến trình của ứng dụng đã được thoát.
- Các tệp được tạo từ dữ liệu hư cấu và từ một tài liệu công khai đã xóa siêu dữ liệu, và được công bố trong `test/benchmark/`.

## Trường hợp sử dụng

### Ứng dụng máy tính (macOS, Windows, Linux)

- **Phần mềm văn phòng hằng ngày của bạn**: tạo và chỉnh sửa tài liệu Word, Excel và PowerPoint, rồi lưu chúng với cùng định dạng như Office.
- **Kiểm tra tài liệu nhận được ngay lập tức**: mở tệp từ email hoặc chat mà không phải chờ, và đọc đúng như khi được tạo trong Office. Các sổ tính lớn và bài trình bày dài cũng mở nhanh.
- **Xuất ra PDF và hình ảnh**: xuất sang PDF hoặc PNG từ dòng lệnh mà không cần mở cửa sổ — phù hợp cho chuyển đổi hàng loạt và xử lý tự động trên máy chủ.

### Phiên bản web (WebAssembly + WebGPU)

- **Dùng mà không cần cài đặt gì**: chỉ cần mở trên trình duyệt để xem và chỉnh sửa tài liệu với cùng màn hình và cùng cách hiển thị như ứng dụng máy tính. Hoạt động trên các máy không được cài phần mềm và trên máy dùng chung.
- **Tích hợp xem và chỉnh sửa tài liệu vào hệ thống web**: trong các hệ thống doanh nghiệp, sản phẩm SaaS và cổng thông tin, bạn có thể xem và chỉnh sửa ngay các tài liệu Word, Excel và PowerPoint đính kèm, trông y như trong Office.
- **Xử lý tài liệu mà không gửi lên máy chủ**: việc hiển thị và chỉnh sửa diễn ra bên trong trình duyệt, nên khi mở tệp cục bộ, nội dung của tệp không được gửi tới bất kỳ máy chủ bên ngoài nào.

## Thêm ibisOffice vào hệ thống web của bạn

Cách nhanh nhất là dùng npm. Một lệnh đưa phiên bản trình duyệt vào dự án của bạn:

```sh
npm install @ibisjp/ibis-office
```

Gói [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) chứa trình soạn thảo và bộ nạp mà trang của bạn nhập vào. `npx ibis-office-copy public/ibisoffice` sao chép trình soạn thảo vào thư mục mà máy chủ của bạn phục vụ, và `npm update` lấy bản phát hành tiếp theo. Nếu không dùng npm, hãy dùng tệp nén bên dưới.

Phiên bản trình duyệt là một tập hợp các tệp tĩnh. Tải [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) (phiên bản trình duyệt của [v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14)), kiểm tra bằng [SHA-256](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256) và đặt lên máy chủ web của riêng bạn. Trang của bạn tải nó trong một `iframe` và cung cấp cho ibisOffice một vài hàm (liệt kê, mở và lưu tệp); hệ thống của bạn giữ tệp, đăng nhập và quyền truy cập, còn trình soạn thảo chạy trong trình duyệt của người truy cập.

[Nhúng phiên bản web](web-embedding.md) (chỉ có tiếng Anh) có phần tải về và kiểm tra, thiết lập tối thiểu (đặt tệp ở đâu, cấu hình máy chủ, trang nhỏ nhất mở được tài liệu) và mọi tùy chọn, hàm và sự kiện.

## Xây dựng

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- Trên Windows, xây dựng bằng `cargo build --release -p ibis-office-app` (toàn bộ workspace có một crate chỉ dành cho Linux); ứng dụng nằm tại `target\release\ibisOffice.exe`.
- Trên macOS, `scripts/bundle-macos.sh --release` xây dựng ứng dụng tại `target/release/ibisOffice.app`.
- Trên Linux, `scripts/bundle-linux.sh --release` xây dựng AppImage tại `target/dist/ibisOffice-<version>-Linux.AppImage`, và `scripts/bundle-flatpak.sh --release` xây dựng gói Flatpak tại `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` (cần `flatpak-builder`).
- Với phiên bản trình duyệt, xây dựng bằng `scripts/build-web.sh --release` và phục vụ thư mục `www/` (trình duyệt có WebGPU: Chrome, Edge, Safari 26 trở lên).

## Tính năng đã triển khai

ibisOffice triển khai một bộ tính năng toàn diện cho tài liệu Word (.docx), Excel (.xlsx) và PowerPoint (.pptx), tuân thủ nghiêm ngặt đặc tả ECMA-376.

Để xem danh sách đầy đủ các tính năng đã triển khai cho cả ba định dạng (hơn 1.800 mục), xem:

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## Giấy phép

ibisOffice được **cấp phép kép theo AGPL-3.0-only và giấy phép thương mại**.

- **AGPL-3.0**: miễn phí sử dụng, sửa đổi và phân phối như phần mềm mã nguồn mở. Nếu bạn cung cấp phiên bản đã sửa đổi như một dịch vụ qua mạng, bạn cũng phải công bố mã nguồn của nó theo AGPL-3.0. Xem [LICENSE](../LICENSE).
- **Giấy phép thương mại**: nếu bạn tích hợp ibisOffice vào một sản phẩm hoặc dịch vụ không thể đáp ứng các điều khoản AGPL-3.0 (công bố mã nguồn), hãy dùng giấy phép thương mại. Xem [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md).

Mọi bản quyền của ibisOffice thuộc về ibis inc., điều này cho phép cung cấp phần mềm theo cả hai giấy phép.

Các thành phần chúng tôi sử dụng và thông báo mà giấy phép của chúng yêu cầu được liệt kê trong [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) (cho từng bản dựng: [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)). Các nhánh GPUI đã chỉnh sửa của chúng tôi (Apache-2.0) được công bố dưới tên [gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) và [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web).

## Đóng góp

Chào đón báo cáo lỗi, yêu cầu và đề xuất sửa lỗi trong Issues (hiện tại chúng tôi chưa nhận pull request). Với issue có liên quan đến mã nguồn, chỉ cần trả lời một dòng cho [CLA](CLA.md) của chúng tôi là chúng tôi có thể sử dụng; xem [CONTRIBUTING.md](CONTRIBUTING.md) (chỉ có tiếng Anh). Vui lòng báo cáo sự cố bảo mật qua các kênh trong [SECURITY.md](SECURITY.md), không đăng trong Issues.

## Nhãn hiệu

Microsoft, Microsoft Office, Microsoft 365, Word, Excel và PowerPoint là nhãn hiệu đã đăng ký hoặc nhãn hiệu của Microsoft Corporation tại Hoa Kỳ và các quốc gia khác. LibreOffice là nhãn hiệu đã đăng ký hoặc nhãn hiệu của The Document Foundation, và ONLYOFFICE của Ascensio System SIA. Mọi tên công ty và sản phẩm khác là nhãn hiệu đã đăng ký hoặc nhãn hiệu của chủ sở hữu tương ứng. ibisOffice không liên kết với, không được các công ty này chứng thực hay tài trợ.

Tên và logo ibisOffice là nhãn hiệu của ibis inc. Xem [TRADEMARK.md](TRADEMARK.md) (chỉ có tiếng Anh) để biết cách sử dụng. Mọi sản phẩm dựa trên ibisOffice phải hiển thị dòng "Powered by ibisOffice".

---

© ibis inc.
