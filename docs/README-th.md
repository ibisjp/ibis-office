<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <b>ภาษาไทย</b> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>ชุดโปรแกรมสำนักงานรุ่นถัดไป สร้างด้วย Rust และ GPU ที่เปิดเอกสารของคุณได้ตรงตามที่ Microsoft Office แสดงผล</b><br>
  Word (.docx), Excel (.xlsx) และ PowerPoint (.pptx) — รวดเร็ว แม่นยำ ใช้ได้ทุกที่
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="เอกสาร Word, Excel และ PowerPoint ที่เปิดใน ibisOffice" width="100%">
</p>

## ibisOffice คืออะไร?

ibisOffice คือชุดโปรแกรมสำนักงานสำหรับดู แก้ไข และบันทึกเอกสาร Word, Excel และ PowerPoint เขียนด้วย Rust ทั้งหมด และวาดทุกส่วนด้วย GPU ซอร์สโค้ดชุดเดียวกันทำงานเป็นแอปบนเดสก์ท็อปได้ทั้งบน macOS, Windows และ Linux และยังทำงานบนเว็บเบราว์เซอร์ได้ด้วย

เป้าหมายของเราเรียบง่าย: เอกสารที่สร้างใน Microsoft Office ควรดูเหมือนเดิมเมื่อเปิดใน ibisOffice การขึ้นบรรทัดใหม่ การขึ้นหน้าใหม่ เส้นขอบตาราง หรือแม้แต่เครื่องหมายบอกค่าบนแกนของแผนภูมิ เราสร้างทุกส่วนให้ได้ผลลัพธ์เหมือนกับ Office

## เริ่มต้นใช้งาน

### ดาวน์โหลดแอปบนเดสก์ท็อป

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="ดาวน์โหลดสำหรับ Windows" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64 บิต)</small><br>
      <small>ARM64: ดูลิงก์ด้านล่าง</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="ดาวน์โหลดสำหรับ Mac" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 ขึ้นไป (Apple silicon)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="ดาวน์โหลดสำหรับ Linux" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**: ดาวน์โหลดแล้วแตกไฟล์ `ibisOffice-0.8.14-Windows.zip` จากนั้นเรียกใช้ `ibisOffice.exe` ในโฟลเดอร์ `ibisOffice` บนพีซี Windows on ARM (Snapdragon และอื่น ๆ) ให้ใช้ [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip) ด้วยวิธีเดียวกัน
- **macOS**: ดาวน์โหลดแล้วแตกไฟล์ `ibisOffice-0.8.14-macOS.zip` จากนั้นย้าย `ibisOffice.app` ไปยังโฟลเดอร์ Applications
- **Linux**: ดาวน์โหลด `ibisOffice-0.8.14-Linux.AppImage` อนุญาตให้ไฟล์นี้ทำงานเป็นโปรแกรม (`chmod +x`) แล้วดับเบิลคลิก ใช้งานได้บนดิสโทรหลักของ Linux สำหรับเดสก์ท็อป (glibc 2.31 ขึ้นไป: Ubuntu, Debian, Fedora, Arch Linux ฯลฯ) ไม่ต้องติดตั้งหรือใช้ FUSE
  บน NixOS ดู [ibisOffice on NixOS](nixos.md) (มีเฉพาะภาษาอังกฤษ)
- **ลองใช้เวอร์ชันเว็บ**: เปิด [playground](https://ibisjp.github.io/ibis-office/) ในเบราว์เซอร์ของคุณ ไม่ต้องติดตั้ง (ต้องใช้เบราว์เซอร์ที่รองรับ WebGPU) เปิดเอกสารตัวอย่าง Word, Excel และ PowerPoint แล้วลองใช้ได้ทันที
- **Changelog**: ดูบันทึกการเปิดตัวและการอัปเดตล่าสุดได้ที่ [CHANGELOG.md](../CHANGELOG.md)
- **ชมวิดีโอ**: แนะนำ ibisOffice (YouTube)

  [![วิดีโอแนะนำ ibisOffice](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **อินเทอร์เฟซคำสั่ง (Command-line)**: สำหรับการแปลงเป็น PDF/PNG แบบไม่มีหน้าจอเป็นชุด การตั้งค่าการพิมพ์ และการวัดประสิทธิภาพ ดู [Command-Line Options](cli-options.md) (มีเฉพาะภาษาอังกฤษ)
- **MCP**: ควบคุม ibisOffice จากเครื่องมือ AI เช่น ChatGPT, Claude Code, Codex, Antigravity และ Visual Studio Code สำหรับการตั้งค่า ดู [MCP](mcp.md) (มีเฉพาะภาษาอังกฤษ)
- **ฝังเวอร์ชันเบราว์เซอร์**: วางไว้บนเว็บเซิร์ฟเวอร์ของคุณเองและเปิดเอกสารจากระบบของคุณ พร้อมปุ่ม Close และ Download แบบเลือกใส่ได้ที่ส่งเหตุการณ์ให้หน้าของคุณ ดู [Embedding the browser version](web-embedding.md) (มีเฉพาะภาษาอังกฤษ)

## เป้าหมาย

ibisOffice มุ่งหวังที่จะเป็นชุดโปรแกรมสำนักงานโอเพนซอร์สระดับโลก

- **ความเร็วและความทนทาน**: โค้ด Rust ที่ปลอดภัยด้านหน่วยความจำ เปิดเอกสารขนาดใหญ่ได้รวดเร็วและไม่ค้าง
- **หน้าตาเหมือน Microsoft Office**: ตำแหน่งข้อความ การขึ้นบรรทัดใหม่ การขึ้นหน้าใหม่ ตาราง แผนภูมิ และรูปร่าง ถูกวาดเหมือนที่ Office วาด
- **ไฟล์ยังคงเป็นไฟล์ Microsoft Office**: เปิดและบันทึก แล้วเปิดใหม่ใน Office ได้ โดยไม่สูญเสียเนื้อหาหรือเค้าโครง
- **ทุกระบบปฏิบัติการ**: แอปบนเดสก์ท็อปทำงานและมีหน้าตาเหมือนกันบน macOS, Windows และ Linux
- **ความเร็วระดับเนทีฟในเบราว์เซอร์**: ด้วย WebAssembly และ WebGPU ไม่ต้องติดตั้งอะไร
- **การทำงานร่วมกันแบบเรียลไทม์**: เมื่อใช้เวอร์ชันเซิร์ฟเวอร์ หลายคนแก้ไขเอกสารเดียวกันพร้อมกันได้

## ฟีเจอร์

### สามรูปแบบ แอปเดียว

- **เอกสาร (.docx)**: ย่อหน้าและสไตล์ สัญลักษณ์และการกำหนดหมายเลข ตาราง คอลัมน์ ข้อความแนวตั้ง ruby และการพิมพ์แบบเอเชียตะวันออก เชิงอรรถและอรรถาธิบายท้ายเรื่อง หัวกระดาษและท้ายกระดาษ ฟิลด์ (หมายเลขหน้า สารบัญ ดัชนี การอ้างอิงข้าม) สมการ (OMML, LaTeX, UnicodeMath) รูปร่าง รูปภาพ แผนภูมิ SmartArt คำอธิบายด้วยหมึก การติดตามการเปลี่ยนแปลงและความคิดเห็น การผสานจดหมาย การควบคุมเนื้อหา การป้องกันเอกสาร และการแปลงรูปแบบ (.doc, .rtf, .odt, .html, .txt, .pdf)
- **สเปรดชีต (.xlsx)**: ฟังก์ชันของเวิร์กชีตมากกว่า 500 รายการ อาร์เรย์แบบไดนามิกและการขยายผลลัพธ์ (spilling) `LET` และ `LAMBDA` การอ้างอิงแบบมีโครงสร้างและแบบสามมิติ การจัดรูปแบบตามเงื่อนไข (แถบข้อมูล สเกลสี ชุดไอคอน) รูปแบบตัวเลข (รวมถึงปีรัชสมัยของญี่ปุ่นและรูปแบบกำหนดเอง) ข้อความแบบมีการจัดรูปแบบและคำกำกับเสียง (furigana) ภายในเซลล์ ตัวกรองอัตโนมัติ การเรียงลำดับหลายคอลัมน์ ตาราง PivotTable และ PivotChart ตัวแบ่งส่วน (slicers) และไทม์ไลน์ แผนภูมิ 2 มิติและ 3 มิติ รวมถึงแผนภูมิของ Office 2016 ขึ้นไป (Waterfall, Treemap, Sunburst, Histogram, Pareto, Box & Whisker, Funnel) สปาร์กไลน์ ตัวควบคุมฟอร์ม คำอธิบายด้วยหมึก การตรวจสอบความถูกต้องของข้อมูล Flash Fill การรวมข้อมูล ผลรวมย่อย What-If Analysis (Goal Seek, Data Tables, Scenario Manager, Forecast Sheet, Solver) ตารางข้อมูล Power Query ความคิดเห็นแบบเธรดและบันทึก การป้องกันชีตและสมุดงาน และการแปลงรูปแบบ (.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf)
- **งานนำเสนอ (.pptx)**: สไลด์มาสเตอร์ เลย์เอาต์ ธีมและรูปแบบย่อย ขนาดสไลด์กำหนดเอง ส่วน (sections) หัวกระดาษและท้ายกระดาษ บันทึกผู้บรรยายและเอกสารแจก; รูปร่าง (รูปทรงเรขาคณิตแบบ preset ทั้ง 187 รูปตาม ECMA-376 การรวมแบบบูลีน การแก้ไขจุดยอด การหมุน 3 มิติ การเฉียงขอบและการดันรูป) WordArt และเอฟเฟกต์ข้อความ สมการ ตาราง แผนภูมิ SmartArt รูปภาพ (ครอบตัดให้เป็นรูปร่าง เอฟเฟกต์ศิลปะ การลบพื้นหลัง) โมเดล 3 มิติ วิดีโอและเสียง (ตัด เฟด บุ๊กมาร์ก คำบรรยายปิด) คำอธิบายด้วยหมึก ปุ่มการกระทำและลิงก์ซูม; แอนิเมชัน (เข้า เน้น ออก เส้นทางการเคลื่อนที่ ทริกเกอร์ ขั้นตอนการสร้างแผนภูมิ/SmartArt) การเปลี่ยนสไลด์ (รวมถึง Morph และเอฟเฟกต์เสียง) การนำเสนอและมุมมองผู้นำเสนอ (จอแสดงผลคู่ เครื่องช่วยอ่าน การชี้เลเซอร์และการวาดปากกา) การนำเสนอแบบกำหนดเอง ตัวอย่างการซ้อมและการบันทึก ความคิดเห็น การเปรียบเทียบงานนำเสนอ ตัวตรวจสอบการเข้าถึง การเข้ารหัสด้วยรหัสผ่าน และการแปลงรูปแบบ/ส่งออก (.ppt, .odp, .ppsx, .potx, .pdf, .png, .gif เคลื่อนไหว)
- **ไฟล์ที่รองรับมาโคร** (.docm, .xlsm, .pptm) ก็เปิดและบันทึกได้เช่นกัน บน Windows, macOS และ Linux คุณเรียกใช้ แก้ไข และดีบักมาโคร VBA ของสมุดงานได้หลังจากกด **เปิดใช้งานมาโคร** ก่อนหน้านั้นจะไม่มีมาโครใดทำงาน ฟีเจอร์นี้อยู่ในขั้นทดลอง ส่วนมาโครในเอกสารและงานนำเสนอ รวมถึงมาโครทั้งหมดในเบราว์เซอร์และบนโทรศัพท์ จะคงไว้ตามเดิมและไม่ถูกเรียกใช้

### ความเข้ากันได้ที่วัดผลได้ ไม่ใช่แค่ดูด้วยตา

เราตรวจสอบความเข้ากันได้ทางภาพด้วยการวัดผล สำหรับแต่ละฟีเจอร์ เราสร้างเอกสารทดสอบและเปรียบเทียบทีละพิกเซลระหว่าง PDF ที่ Word, Excel และ PowerPoint ตัวจริงสร้างขึ้น กับสิ่งที่ ibisOffice วาด ไฟล์ที่บันทึกด้วย ibisOffice จะถูกตรวจสอบว่าเปิดใน Office ได้โดยไม่ต้องซ่อมแซม

### หน้าจอที่รวดเร็ว วาดด้วย GPU

หน้าจอถูกวาดด้วย GPU (Metal บน macOS, DirectX บน Windows, Vulkan บน Linux, WebGPU ในเบราว์เซอร์) จึงเลื่อน ซูม และสลับชีตได้อย่างราบรื่น ส่วนติดต่อผู้ใช้สร้างด้วย GPUI ซึ่งเป็นเฟรมเวิร์ก UI ที่พัฒนาขึ้นสำหรับโปรแกรมแก้ไขโค้ด Zed ที่มีประสิทธิภาพสูง

### เดสก์ท็อปและเบราว์เซอร์

โค้ด Rust ชุดเดียวกันทำงานเป็นแอปเนทีฟ และเป็น WebAssembly ภายในเบราว์เซอร์

## จุดเด่น

- **การพัฒนาใหม่ที่เขียนขึ้นจากศูนย์ด้วย Rust**: ไม่มีโค้ดเดิมที่สืบทอดมาจากชุดโปรแกรมสำนักงานรุ่นก่อน ปลอดภัยด้านหน่วยความจำ ทำงานขนานได้ และรวดเร็ว
- **ความเข้ากันได้ของการเรนเดอร์ที่รับประกันด้วยกระบวนการ**: การทดสอบมากกว่า 70,000 รายการเปรียบเทียบผลลัพธ์ของ ibisOffice กับ Office อย่างต่อเนื่องทีละพิกเซล
- **ทุกการแก้ไขคือ "คำสั่ง"**: ทุกการเปลี่ยนแปลงผ่านคำสั่งที่มีเพียง ID และค่าสุดท้าย คำสั่งนี้เป็นหน่วยของการเลิกทำและทำซ้ำ และยังเป็นหน่วยที่แลกเปลี่ยนกับเซิร์ฟเวอร์ในการแก้ไขร่วมกันด้วย
- **ยึดตามมาตรฐาน**: อ่านและเขียนไฟล์ตามมาตรฐานสากล Office Open XML (ECMA-376 / ISO/IEC 29500 / JIS X 4191) คำนิยามในตัวอย่างเส้นขอบรูปร่างใช้ข้อมูล ECMA-376 อย่างเป็นทางการที่ Ecma เผยแพร่ โดยไม่มีการแก้ไข
- **เป็น AI โดยกำเนิด พร้อม MCP**: `ibisOffice --mcp` (บน Windows คือ `ibisOffice-mcp.exe`) ทำให้ ibisOffice ทำงานเป็นเซิร์ฟเวอร์ MCP (Model Context Protocol) (ดู [Using ibisOffice from an AI assistant](mcp.md) มีเฉพาะภาษาอังกฤษ) ผู้ช่วย AI เช่น Claude สามารถเปิดไฟล์ Word, Excel และ PowerPoint อ่านและแก้ไขข้อความ เซลล์ ตาราง และสไลด์ เลิกทำการแก้ไข และบันทึกหรือส่งออกไฟล์ได้ เข้าถึงได้เฉพาะโฟลเดอร์ที่คุณอนุญาตเท่านั้น
- **เฉพาะส่วนประกอบที่ใช้เชิงพาณิชย์ได้อย่างปลอดภัย**: ไลบรารีทุกตัวที่เราพึ่งพาอยู่ภายใต้สัญญาอนุญาตที่อนุญาตให้ใช้เชิงพาณิชย์ เช่น Apache-2.0, MIT หรือ BSD ไม่มีการใช้ไลบรารี copyleft (ตรวจทุกการเปลี่ยนแปลงด้วย `cargo deny`)

## แรงบันดาลใจ

เราให้บริการ ibisStorage ซึ่งเป็นบริการจัดเก็บและแชร์ไฟล์คล้าย Google Drive บริการนี้ต้องแสดงตัวอย่างและแก้ไขไฟล์ Office ออนไลน์ได้ — รวดเร็ว แม่นยำ และไม่สร้างภาระให้เซิร์ฟเวอร์ นี่คือเหตุผลที่เราพัฒนา ibisOffice

## ความเร็ว

ตัวเลขยิ่งน้อยยิ่งเร็ว ตัวเลขในวงเล็บแสดงว่าแต่ละผลิตภัณฑ์ใช้เวลานานกว่า ibisOffice กี่เท่า

### ตั้งแต่เปิดไฟล์จนถึงหน้าจอแรก

เมื่อแอปเปิดอยู่แล้ว คือช่วงเวลาตั้งแต่สั่งให้เปิดไฟล์จนถึงการแสดงหน้าแรกครบถ้วน (สไลด์แรกสำหรับ pptx หน้าจอแรกของชีตแรกสำหรับ xlsx)

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| ไฟล์ | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| งานนำเสนอ (.pptx)<br>31 สไลด์, 35.9 MB | **0.59 วินาที** | 2.16 วินาที (3.7×) | 4.40 วินาที (7.5×) | 4.75 วินาที (8.1×) |
| เอกสาร (.docx)<br>140–154 หน้าภาษาอังกฤษ, 0.12 MB | **0.45 วินาที** | 1.11 วินาที (2.5×) | 1.70 วินาที (3.8×) | 3.15 วินาที (7.0×) |
| สเปรดชีต (.xlsx)<br>22 ชีต, 29 แผนภูมิ, 589,000 สูตร, 13.7 MB | **0.52 วินาที** | 14.07 วินาที (27.0×) | 6.82 วินาที (13.1×) | 9.36 วินาที (17.9×) |

เราบันทึกหน้าต่างแอป (สูงสุด 60 เฟรมต่อวินาที) และวัดจากวิดีโอว่าใช้เวลาตั้งแต่ขอให้เปิดไฟล์จนหน้าจอหยุดเปลี่ยนแปลงนานเท่าใด เฟรมสุดท้ายตรวจสอบด้วยตา

### CSV 1,000,000 แถว: เวลาถึงการแสดงผลครั้งแรก

เมื่อแอปเปิดอยู่แล้ว คือช่วงเวลาตั้งแต่สั่งให้เปิดไฟล์ CSV ขนาด 1,000,000 แถวจนถึงการแสดงหน้าจอแรกและสามารถดู เลื่อน และซูมได้

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| ไฟล์ | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| CSV ขนาดใหญ่ (.csv)<br>1,048,576 แถว, 20 คอลัมน์, 116 MB<br>*(เวลาถึงการแสดงผลครั้งแรก)* | **0.78 วินาที** | 11.30 วินาที (14.5×) | 19.04 วินาที (24.4×) | 137.3 วินาที* (176.0×) |

\* ONLYOFFICE ไม่สามารถเปิดไฟล์ 1,000,000 แถวได้ (หมดเวลาหลัง 5 นาที); ค่านี้ประมาณจาก 3.3 เท่าของเวลาโหลดไฟล์ 300,000 แถว (41.60 วินาที)

### แปลงเป็น PDF

เวลาตั้งแต่เริ่มการแปลงด้วยคำสั่งจนถึงการเขียน PDF เสร็จสมบูรณ์

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| ไฟล์ | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| งานนำเสนอ (.pptx)<br>31 สไลด์, 35.9 MB | **1.42 วินาที** | 8.40 วินาที (5.9×) | 32.26 วินาที (22.8×) | 5.87 วินาที (4.1×) |
| เอกสาร (.docx)<br>140–154 หน้าภาษาอังกฤษ, 0.12 MB | **0.69 วินาที** | 12.49 วินาที (18.1×) | 3.45 วินาที (5.0×) | 4.19 วินาที (6.1×) |
| สเปรดชีต (.xlsx)<br>22 ชีต, 29 แผนภูมิ, 589,000 สูตร, 13.7 MB | **7.26 วินาที** | 42.94 วินาที (5.9×) | 19.46 วินาที (2.7×) | 24.89 วินาที (3.4×) |

วิธีการแปลง: ibisOffice ใช้ `ibisOffice --export pdf`; Microsoft Office เปิดแล้วบันทึกเป็น PDF ผ่าน AppleScript; LibreOffice ใช้ `soffice --headless --convert-to pdf`; ONLYOFFICE ใช้ตัวแปลง x2t ที่มาพร้อมแอป

### เงื่อนไขการทดสอบ

- สภาพแวดล้อม: Apple M2 Pro หน่วยความจำ 16 GB macOS 26.5.1 เวอร์ชัน: ibisOffice 0.1.0 (บิลด์สำหรับพัฒนา), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0 วัดผลในวันที่ 29–30 กันยายน 2026
- ทุกตัวเลขเป็นผลจากการรันเพียงครั้งเดียว ทุกครั้งที่รันเริ่มโดยปิดโปรเซสทั้งหมดของแอปก่อน
- ไฟล์สร้างจากข้อมูลสมมติและจากเอกสารสาธารณะที่ลบข้อมูลเมตาออกแล้ว และเผยแพร่ไว้ใน `test/benchmark/`

## กรณีการใช้งาน

### แอปบนเดสก์ท็อป (macOS, Windows, Linux)

- **โปรแกรมสำนักงานประจำวันของคุณ**: สร้างและแก้ไขเอกสาร Word, Excel และ PowerPoint และบันทึกด้วยรูปแบบเดียวกับ Office
- **ตรวจสอบเอกสารที่ได้รับได้ทันที**: เปิดไฟล์จากอีเมลหรือแชทโดยไม่ต้องรอ และอ่านได้ตรงตามที่สร้างใน Office สมุดงานขนาดใหญ่และงานนำเสนอยาวก็เปิดได้รวดเร็วเช่นกัน
- **ส่งออกเป็น PDF และรูปภาพ**: ส่งออกเป็น PDF หรือ PNG จากบรรทัดคำสั่งโดยไม่ต้องเปิดหน้าต่าง พร้อมสำหรับการแปลงเป็นชุดและการประมวลผลอัตโนมัติบนเซิร์ฟเวอร์

### เวอร์ชันเว็บ (WebAssembly + WebGPU)

- **ใช้งานได้โดยไม่ต้องติดตั้งอะไร**: เพียงเปิดในเบราว์เซอร์เพื่อดูและแก้ไขเอกสาร ด้วยหน้าจอและการเรนเดอร์เดียวกับแอปบนเดสก์ท็อป ใช้ได้กับพีซีที่ไม่สามารถติดตั้งซอฟต์แวร์ได้ และเครื่องที่ใช้ร่วมกัน
- **ฝังการดูและแก้ไขเอกสารในระบบเว็บ**: ภายในระบบธุรกิจ ผลิตภัณฑ์ SaaS และพอร์ทัล ดูและแก้ไขเอกสาร Word, Excel และ PowerPoint ที่แนบมาได้ทันที โดยหน้าตาเหมือนใน Office
- **จัดการเอกสารโดยไม่ต้องส่งไปยังเซิร์ฟเวอร์**: การเรนเดอร์และการแก้ไขเกิดขึ้นภายในเบราว์เซอร์ ดังนั้นเมื่อเปิดไฟล์ในเครื่อง เนื้อหาจะไม่ถูกส่งไปยังเซิร์ฟเวอร์ภายนอกใด ๆ

## เพิ่ม ibisOffice ลงในระบบเว็บของคุณ

วิธีที่เร็วที่สุดคือ npm คำสั่งเดียวจะนำเวอร์ชันเบราว์เซอร์เข้าสู่โปรเจกต์ของคุณ:

```sh
npm install @ibisjp/ibis-office
```

แพ็กเกจ [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) มีตัวแก้ไขและตัวโหลดที่หน้าเว็บของคุณนำเข้าใช้ `npx ibis-office-copy public/ibisoffice` คัดลอกตัวแก้ไขไปยังโฟลเดอร์ที่เซิร์ฟเวอร์ของคุณให้บริการ และ `npm update` จะดึงรุ่นถัดไปมาให้ หากไม่ใช้ npm ให้ใช้ไฟล์บีบอัดด้านล่าง

เวอร์ชันเบราว์เซอร์คือชุดไฟล์แบบสแตติก ดาวน์โหลด [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) (เวอร์ชันเบราว์เซอร์ของ [v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14)) ตรวจสอบด้วย [SHA-256](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256) แล้ววางบนเว็บเซิร์ฟเวอร์ของคุณ หน้าเว็บของคุณโหลดไฟล์นี้ใน `iframe` และมอบฟังก์ชันบางอย่างให้ ibisOffice (แสดงรายการ เปิด และบันทึกไฟล์) ระบบของคุณยังคงดูแลไฟล์ การลงชื่อเข้าใช้ และสิทธิ์การเข้าถึง ส่วนตัวแก้ไขทำงานในเบราว์เซอร์ของผู้เข้าชม

[Embedding the browser version](web-embedding.md) มีขั้นตอนดาวน์โหลดและตรวจสอบ การตั้งค่าขั้นต่ำ (วางไฟล์ที่ไหน การตั้งค่าเซิร์ฟเวอร์ หน้าเว็บที่เล็กที่สุดที่เปิดเอกสารได้) และทุกตัวเลือก ฟังก์ชัน และเหตุการณ์ (มีเฉพาะภาษาอังกฤษ)

## การสร้าง (Build)

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- บน Windows ให้สร้างด้วย `cargo build --release -p ibis-office-app` (ทั้ง workspace มี crate ที่ใช้ได้เฉพาะ Linux อยู่ด้วย) แอปอยู่ที่ `target\release\ibisOffice.exe`
- บน macOS `scripts/bundle-macos.sh --release` สร้างแอปที่ `target/release/ibisOffice.app`
- บน Linux `scripts/bundle-linux.sh --release` สร้าง AppImage ที่ `target/dist/ibisOffice-<version>-Linux.AppImage` และ `scripts/bundle-flatpak.sh --release` สร้างแพ็กเกจ Flatpak ที่ `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` (ต้องใช้ `flatpak-builder`)
- สำหรับเวอร์ชันเบราว์เซอร์ ให้สร้างด้วย `scripts/build-web.sh --release` แล้วให้บริการ `www/` (เบราว์เซอร์ที่รองรับ WebGPU: Chrome, Edge, Safari 26 ขึ้นไป)

## ฟีเจอร์ที่ใช้งานได้

ibisOffice มีชุดฟีเจอร์ครบถ้วนสำหรับเอกสาร Word (.docx), Excel (.xlsx) และ PowerPoint (.pptx) โดยเป็นไปตามข้อกำหนด ECMA-376 อย่างเคร่งครัด

สำหรับรายการฟีเจอร์ที่ใช้งานได้ครบทั้งสามรูปแบบ (มากกว่า 1,800 รายการ) โปรดดู (มีเฉพาะภาษาอังกฤษ):

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## ใบอนุญาต

ibisOffice **ออกใบอนุญาตแบบคู่ภายใต้ AGPL-3.0-only และใบอนุญาตเชิงพาณิชย์**

- **AGPL-3.0**: ใช้ แก้ไข และเผยแพร่ได้ฟรีในฐานะซอฟต์แวร์โอเพนซอร์ส หากคุณให้บริการเวอร์ชันที่แก้ไขแล้วผ่านเครือข่ายเป็นบริการ คุณต้องเผยแพร่ซอร์สโค้ดนั้นภายใต้ AGPL-3.0 ด้วย ดู [LICENSE](../LICENSE)
- **ใบอนุญาตเชิงพาณิชย์**: หากคุณนำ ibisOffice ไปรวมในผลิตภัณฑ์หรือบริการที่ไม่สามารถปฏิบัติตามเงื่อนไข AGPL-3.0 (การเผยแพร่ซอร์สโค้ด) โปรดใช้ใบอนุญาตเชิงพาณิชย์ ดู [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md)

ลิขสิทธิ์ทั้งหมดของ ibisOffice เป็นของ ibis inc. ซึ่งเป็นเหตุผลที่ทำให้เสนอได้ภายใต้ใบอนุญาตทั้งสองแบบ

ส่วนประกอบที่เราใช้และประกาศที่ใบอนุญาตของส่วนประกอบเหล่านั้นกำหนดให้ต้องแสดงอยู่ใน [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) (สำหรับแต่ละการสร้าง: [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)) ฟอร์กที่เราแก้ไขของ GPUI (Apache-2.0) เผยแพร่เป็น [gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) และ [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web)

## การร่วมพัฒนา

ยินดีรับรายงานข้อบกพร่อง คำขอ และข้อเสนอการแก้ไขใน Issues (ขณะนี้เรายังไม่รับ Pull Request) สำหรับ Issue ที่มีโค้ด การตอบ [CLA](CLA.md) ของเราด้วยหนึ่งบรรทัดจะทำให้เราใช้งานได้ ดู [CONTRIBUTING.md](CONTRIBUTING.md) (มีเฉพาะภาษาอังกฤษ) กรุณารายงานปัญหาด้านความปลอดภัยผ่านช่องทางใน [SECURITY.md](SECURITY.md) ไม่ใช่ใน Issues

## เครื่องหมายการค้า

Microsoft, Microsoft Office, Microsoft 365, Word, Excel และ PowerPoint เป็นเครื่องหมายการค้าจดทะเบียนหรือเครื่องหมายการค้าของ Microsoft Corporation ในสหรัฐอเมริกาและประเทศอื่น ๆ LibreOffice เป็นเครื่องหมายการค้าจดทะเบียนหรือเครื่องหมายการค้าของ The Document Foundation และ ONLYOFFICE ของ Ascensio System SIA ชื่อบริษัทและผลิตภัณฑ์อื่น ๆ ทั้งหมดเป็นเครื่องหมายการค้าจดทะเบียนหรือเครื่องหมายการค้าของเจ้าของแต่ละราย ibisOffice ไม่มีความเกี่ยวข้อง ไม่ได้รับการรับรอง และไม่ได้รับการสนับสนุนจากบริษัทเหล่านี้

ชื่อและโลโก้ ibisOffice เป็นเครื่องหมายการค้าของ ibis inc. ดูวิธีการใช้ได้ที่ [TRADEMARK.md](TRADEMARK.md) (มีเฉพาะภาษาอังกฤษ) สิ่งใดก็ตามที่อิงกับ ibisOffice ต้องแสดงข้อความ "Powered by ibisOffice"

---

© ibis inc.
