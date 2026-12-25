<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <b>العربية</b> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<div dir="rtl">

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>حزمة المكتب من الجيل التالي، مبنية بلغة Rust وبمعالج الرسوميات GPU، تفتح مستنداتك تمامًا كما تعرضها Microsoft Office.</b><br>
  Word (.docx) وExcel (.xlsx) وPowerPoint (.pptx) — سريعة ودقيقة وفي كل مكان.
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="مستندات Word وExcel وPowerPoint مفتوحة في ibisOffice" width="100%">
</p>

## ما هو ibisOffice؟

ibisOffice حزمة مكتبية لعرض مستندات Word وExcel وPowerPoint وتحريرها وحفظها. كُتبت بالكامل بلغة Rust، وتُرسم كل عناصرها على معالج الرسوميات GPU. تعمل قاعدة الشيفرة الواحدة نفسها كتطبيق سطح مكتب على macOS وWindows وLinux، وكذلك في متصفح الويب.

هدفنا بسيط: المستند الذي أُنشئ في Microsoft Office يجب أن يبدو كما هو عند فتحه في ibisOffice. فواصل الأسطر وفواصل الصفحات وحدود الجداول وحتى علامات التدريج في المخططات، نبني كل جزء منها ليعطي النتيجة نفسها التي يعطيها Office.

## البدء

### تنزيل تطبيق سطح المكتب

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="تنزيل لنظام Windows" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64 بت)</small><br>
      <small>ARM64: انظر الرابط أدناه</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="تنزيل لنظام Mac" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 أو أحدث (شرائح Apple silicon)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="تنزيل لنظام Linux" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**: نزّل `ibisOffice-0.8.14-Windows.zip` وفك ضغطه، ثم شغّل `ibisOffice.exe` الموجود في المجلد `ibisOffice`. على حاسوب Windows بمعالج ARM (Snapdragon وغيره)، استخدم بالطريقة نفسها [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip).
- **macOS**: نزّل `ibisOffice-0.8.14-macOS.zip` وفك ضغطه، ثم انقل `ibisOffice.app` إلى مجلد التطبيقات Applications.
- **Linux**: نزّل `ibisOffice-0.8.14-Linux.AppImage`، واسمح له بالتشغيل كبرنامج (`chmod +x`)، ثم انقر نقرًا مزدوجًا. يعمل على توزيعات Linux المكتبية الرئيسية (glibc 2.31 أو أحدث: Ubuntu وDebian وFedora وArch Linux وغيرها). لا يحتاج إلى تثبيت أو إلى FUSE.
  على NixOS، انظر [ibisOffice على NixOS](nixos.md) (بالإنجليزية فقط).
- **جرّب نسخة الويب**: افتح [الملعب التجريبي](https://ibisjp.github.io/ibis-office/) في متصفحك — دون تثبيت (يلزم متصفح يدعم WebGPU). افتح مستندات Word وExcel وPowerPoint النموذجية وجرّبها فورًا.
- **سجل التغييرات**: راجع [CHANGELOG.md](../CHANGELOG.md) للاطلاع على ملاحظات الإصدارات والتحديثات الأخيرة.
- **شاهد الفيديو**: مقدمة عن ibisOffice (YouTube).

  [![فيديو تقديم ibisOffice](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **واجهة سطر الأوامر**: للتحويل الدفعي بدون واجهة إلى PDF/PNG، وإعدادات الطباعة، وقياس الأداء، انظر [خيارات سطر الأوامر](cli-options.md) (بالإنجليزية فقط).
- **MCP**: تحكّم في ibisOffice من أدوات الذكاء الاصطناعي مثل ChatGPT وClaude Code وCodex وAntigravity وVisual Studio Code. للإعداد، انظر [MCP](mcp.md) (بالإنجليزية فقط).
- **تضمين نسخة المتصفح**: ضعها على خادم الويب الخاص بك وافتح المستندات من نظامك، مع أزرار اختيارية للإغلاق والتنزيل ترسل حدثًا إلى صفحتك؛ انظر [تضمين نسخة المتصفح](web-embedding.md) (بالإنجليزية فقط).

## الأهداف

يهدف ibisOffice إلى أن تكون حزمة مكتبية مفتوحة المصدر من الطراز العالمي.

- **السرعة والمتانة**: شيفرة Rust آمنة للذاكرة تفتح المستندات الكبيرة بسرعة ولا تتعطل.
- **تبدو كما في Microsoft Office**: مواضع النص وفواصل الأسطر والصفحات والجداول والمخططات والأشكال مرسومة تمامًا كما يرسمها Office.
- **ملفات تبقى ملفات Microsoft Office**: افتحها واحفظها، ثم أعد فتحها في Office — دون أن يضيع شيء من المحتوى أو التخطيط.
- **أي نظام تشغيل**: يعمل تطبيق سطح المكتب ويبدو بالشكل نفسه على macOS وWindows وLinux.
- **سرعة أصلية في المتصفح**: باستخدام WebAssembly وWebGPU، دون الحاجة إلى تثبيت.
- **تعاون فوري**: مع نسخة الخادم، يحرر عدة أشخاص المستند نفسه في الوقت نفسه.

## الميزات

### ثلاث صيغ في تطبيق واحد

- **المستندات (.docx)**: الفقرات والأنماط، والنقاط والترقيم، والجداول، والأعمدة، والنص العمودي، والحاشية الجانبية (ruby) والطباعة الشرق آسيوية، والحواشي والهوامش الختامية، والرؤوس والتذييلات، والحقول (أرقام الصفحات، وجداول المحتويات، والفهارس، والمراجع المتقاطعة)، والمعادلات (OMML وLaTeX وUnicodeMath)، والأشكال، والصور، والمخططات، وSmartArt، وتعليقات الحبر، وتتبع التغييرات والتعليقات، والمراسلات الجماعية، وعناصر التحكم في المحتوى، وحماية المستند، وتحويل الصيغ (.doc وrtf وodt وhtml وtxt وpdf).
- **الجداول الحسابية (.xlsx)**: أكثر من 500 دالة لورقة العمل، والمصفوفات الديناميكية والانسكاب (spilling)، وLET وLAMBDA، والمراجع المهيكلة والثلاثية الأبعاد، والتنسيق الشرطي (أشرطة البيانات، ومقاييس الألوان، ومجموعات الأيقونات)، وتنسيقات الأرقام (بما في ذلك التقويم الياباني والتنسيقات المخصصة)، والنص المنسق والتعليقات الصوتية (furigana) داخل الخلايا، والتصفية التلقائية، والفرز بعدة أعمدة، والجداول، والجداول المحورية (PivotTable) والمخططات المحورية (PivotChart)، وأدوات التقطيع (slicers) والجداول الزمنية، والمخططات ثنائية وثلاثية الأبعاد ومخططات Office 2016 فما بعد (Waterfall وTreemap وSunburst وHistogram وPareto وBox & Whisker وFunnel)، والمخططات المصغّرة (sparklines)، وعناصر تحكم النماذج، وتعليقات الحبر، والتحقق من صحة البيانات، والتعبئة السريعة (Flash Fill)، والدمج، والمجاميع الفرعية، وتحليل ماذا-لو (Goal Seek وجداول البيانات وScenario Manager وForecast Sheet وSolver)، وجداول بيانات Power Query، والتعليقات المترابطة والملاحظات، وحماية الورقة والمصنف، وتحويل الصيغ (.xls وods وcsv وtsv وtxt وhtml وdif وslk وpdf).
- **العروض التقديمية (.pptx)**: القوالب الرئيسية للشرائح، والتخطيطات، والسمات والمتغيرات، وأحجام الشرائح المخصصة، والأقسام، والرؤوس والتذييلات، وملاحظات المتحدث والمطبوعات؛ الأشكال (الأشكال الهندسية المحددة الـ 187 في ECMA-376 كلها، وعمليات الدمج المنطقية، وتحرير الرؤوس، والتدوير ثلاثي الأبعاد، والحواف المشطوفة والبثق)، وWordArt وتأثيرات النص، والمعادلات، والجداول، والمخططات، وSmartArt، والصور (القص إلى شكل، والتأثيرات الفنية، وإزالة الخلفية)، والنماذج ثلاثية الأبعاد، والفيديو والصوت (القص، والتلاشي، والإشارات المرجعية، والتسميات التوضيحية المغلقة)، وتعليقات الحبر، وأزرار الإجراءات وروابط التكبير؛ والحركات (الدخول، والتأكيد، والخروج، ومسارات الحركة، والمحفزات، وخطوات بناء المخططات وSmartArt)، وانتقالات الشرائح (بما في ذلك Morph والمؤثرات الصوتية)، وعروض الشرائح وعرض المقدّم (العرض على شاشتين، وشاشة الإلقاء، والإشارة بالليزر والقلم)، والعروض المخصصة، ومعاينة التدريب والتسجيل، والتعليقات، ومقارنة العروض، وأداة فحص إمكانية الوصول، والتشفير بكلمة مرور، وتحويل الصيغ وتصديرها (.ppt وodp وppsx وpotx وpdf وpng وgif متحرك).
- **الملفات التي تحتوي على ماكرو** (‏.docm وxlsm وpptm) تُفتح وتُحفظ أيضًا. على Windows وmacOS وLinux يمكن تشغيل وحدات ماكرو VBA في المصنف وتحريرها وتصحيح أخطائها بعد الضغط على **تمكين وحدات الماكرو**، ولا يعمل أي منها قبل ذلك. هذه الميزة تجريبية. أما وحدات الماكرو في المستندات والعروض التقديمية، وجميع وحدات الماكرو في المتصفح وعلى الهواتف، فتُحفظ كما هي ولا تُشغَّل.

### التوافق مُقاس، لا مُقدَّر بالعين

نتحقق من التوافق البصري بالقياس. لكل ميزة ننشئ مستندات اختبار ونقارن بالبكسل بين ملف PDF الذي تنتجه برامج Word وExcel وPowerPoint الحقيقية وبين ما يرسمه ibisOffice. ونتحقق من أن الملفات التي يحفظها ibisOffice تُفتح في Office دون إصلاح.

### شاشة سريعة مرسومة على معالج الرسوميات

تُرسم الشاشة على معالج الرسوميات GPU (Metal على macOS، وDirectX على Windows، وVulkan على Linux، وWebGPU في المتصفح)، لذلك تكون التمرير والتكبير والتنقل بين الأوراق سلسة. والواجهة مبنية باستخدام GPUI، وهي إطار واجهة أُنشئ لمحرر Zed عالي الأداء.

### سطح المكتب والمتصفح

تعمل شيفرة Rust نفسها كتطبيق أصلي، وكـ WebAssembly داخل المتصفح.

## المزايا

- **تنفيذ جديد مكتوب من الصفر بلغة Rust**: لا توجد شيفرة قديمة موروثة من حزم المكاتب القديمة. آمن للذاكرة، ومتوازٍ، وسريع.
- **توافق العرض مضمون بالإجراءات**: أكثر من 70,000 اختبار تقارن باستمرار مخرجات ibisOffice بمخرجات Office بالبكسل.
- **كل تحرير هو "أمر"**: كل تغيير يمرّ عبر أمر لا يحمل إلا المعرّفات والقيم النهائية. وهو وحدة التراجع وإعادة التنفيذ، وأيضًا الوحدة التي تتبادلها مع الخادم في التحرير التعاوني.
- **وفيّ للمعيار**: تُقرأ الملفات وتُكتب وفق المعيار الدولي لـ Office Open XML (ECMA-376 / ISO/IEC 29500 / JIS X 4191). وتستخدم التعريفات المدمجة، مثل مخططات الأشكال، بيانات ECMA-376 الرسمية التي توزعها Ecma دون أي تعديل.
- **أصيل في الذكاء الاصطناعي، مع MCP**: يشغّل الأمر `ibisOffice --mcp` (على Windows، ‏`ibisOffice-mcp.exe`) ibisOffice كخادم MCP (Model Context Protocol) (انظر [استخدام ibisOffice من مساعد ذكاء اصطناعي](mcp.md) (بالإنجليزية فقط)). يستطيع مساعد ذكاء اصطناعي مثل Claude أن يفتح ملفات Word وExcel وPowerPoint، ويقرأ نصوصها وخلاياها وجداولها وشرائحها ويحررها، ويتراجع عن التحرير، ويحفظها أو يصدّرها. ولا يمكن الوصول إلا إلى المجلدات التي تسمح بها.
- **مكونات آمنة للاستخدام التجاري فقط**: كل مكتبة نعتمد عليها مرخصة بترخيص يسمح بالاستخدام التجاري، مثل Apache-2.0 أو MIT أو BSD. لا تُستخدم مكتبات copyleft (يُفحص ذلك مع كل تغيير باستخدام `cargo deny`).

## الدافع

نقدّم ibisStorage، وهي خدمة تخزين الملفات ومشاركتها على غرار Google Drive. وهي تحتاج إلى معاينة الملفات المكتبية وتحريرها عبر الإنترنت — بسرعة ودقة، ودون إثقال الخادم. لهذا نبني ibisOffice.

## السرعة

الأصغر أسرع. تُظهر الأرقام بين الأقواس عدد المرات التي استغرق فيها كل منتج وقتًا أطول من ibisOffice.

### من فتح الملف حتى أول شاشة

والتطبيق يعمل بالفعل، هو الوقت من طلب فتح الملف حتى يُعرض بالكامل أول صفحة (أول شريحة في pptx، وأول شاشة من الورقة الأولى في xlsx).

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| الملف | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| عرض تقديمي (.pptx)<br>31 شريحة، 35.9 MB | **0.59 ثانية** | 2.16 ثانية (3.7×) | 4.40 ثانية (7.5×) | 4.75 ثانية (8.1×) |
| مستند (.docx)<br>140–154 صفحة بالإنجليزية، 0.12 MB | **0.45 ثانية** | 1.11 ثانية (2.5×) | 1.70 ثانية (3.8×) | 3.15 ثانية (7.0×) |
| جدول حسابي (.xlsx)<br>22 ورقة، 29 مخططًا، 589,000 صيغة، 13.7 MB | **0.52 ثانية** | 14.07 ثانية (27.0×) | 6.82 ثانية (13.1×) | 9.36 ثانية (17.9×) |

سجّلنا نافذة التطبيق (حتى 60 إطارًا في الثانية) وقسنا من الفيديو الزمن من طلب الفتح حتى توقفت الشاشة عن التغير. وتم التحقق من الإطار الأخير بالعين.

### ملف CSV بمليون صف: زمن العرض الأول

والتطبيق يعمل بالفعل، هو الوقت من طلب فتح ملف CSV بمليون صف حتى يُعرض الشاشة الأولى ويصبح قابلًا للعرض والتمرير والتكبير.

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| الملف | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| ملف CSV كبير (.csv)<br>1,048,576 صفًا، 20 عمودًا، 116 MB<br>*(زمن العرض الأول)* | **0.78 ثانية** | 11.30 ثانية (14.5×) | 19.04 ثانية (24.4×) | 137.3 ثانية* (176.0×) |

\* لم تتمكن ONLYOFFICE من فتح الملف ذي المليون صف (انتهت المهلة بعد 5 دقائق)؛ والرقم مقدَّر بثلاثة أضعاف وثلاثة أعشار من زمن تحميل ملفها ذي 300,000 صف (41.60 ثانية).

### التحويل إلى PDF

الوقت من بدء التحويل من سطر الأوامر حتى يُكتب ملف PDF بالكامل.

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| الملف | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| عرض تقديمي (.pptx)<br>31 شريحة، 35.9 MB | **1.42 ثانية** | 8.40 ثانية (5.9×) | 32.26 ثانية (22.8×) | 5.87 ثانية (4.1×) |
| مستند (.docx)<br>140–154 صفحة بالإنجليزية، 0.12 MB | **0.69 ثانية** | 12.49 ثانية (18.1×) | 3.45 ثانية (5.0×) | 4.19 ثانية (6.1×) |
| جدول حسابي (.xlsx)<br>22 ورقة، 29 مخططًا، 589,000 صيغة، 13.7 MB | **7.26 ثانية** | 42.94 ثانية (5.9×) | 19.46 ثانية (2.7×) | 24.89 ثانية (3.4×) |

طرق التحويل: ibisOffice باستخدام `ibisOffice --export pdf`؛ وMicrosoft Office بفتح الملف وحفظه كـ PDF عبر AppleScript؛ وLibreOffice باستخدام `soffice --headless --convert-to pdf`؛ وONLYOFFICE باستخدام محوّل x2t المرفق بالتطبيق.

### شروط الاختبار

- البيئة: Apple M2 Pro، بذاكرة 16 GB، ونظام macOS 26.5.1. الإصدارات: ibisOffice 0.1.0 (نسخة تطوير)، وMicrosoft Office 16.113.2، وLibreOffice 26.8.0.3، وONLYOFFICE 9.4.0. أُجري القياس في 29–30 سبتمبر 2026.
- كل رقم نتيجة تشغيل واحد. وبدأ كل تشغيل بعد إغلاق جميع عمليات التطبيق.
- الملفات مُنشأة من بيانات وهمية ومن مستند عام أُزيلت بياناته الوصفية، وهي منشورة في `test/benchmark/`.

## حالات الاستخدام

### تطبيق سطح المكتب (macOS وWindows وLinux)

- **برنامج المكتب اليومي**: أنشئ المستندات وجداول البيانات والعروض التقديمية لـ Word وExcel وPowerPoint وحرّرها، واحفظها بالصيغ نفسها التي يستخدمها Office.
- **افحص ما تستلمه فورًا**: افتح الملفات الواردة من البريد الإلكتروني أو المحادثات دون انتظار، واقرأها تمامًا كما أُنشئت في Office. وتُفتح المصنفات الكبيرة والعروض الطويلة بسرعة أيضًا.
- **التصدير إلى PDF والصور**: صدّر إلى PDF أو PNG من سطر الأوامر دون فتح أي نافذة — جاهز للتحويل الدفعي والمعالجة الآلية على الخوادم.

### نسخة الويب (WebAssembly + WebGPU)

- **استخدمها دون تثبيت أي شيء**: افتحها في المتصفح لعرض المستندات وتحريرها بالشاشة نفسها والعرض نفسه كتطبيق سطح المكتب. تعمل على أجهزة لا يمكن تثبيت البرامج عليها وعلى الأجهزة المشتركة.
- **ادمج عرض المستندات وتحريرها في الأنظمة الإلكترونية**: داخل الأنظمة التجارية ومنتجات SaaS والبوابات، اعرض وحرّر مستندات Word وExcel وPowerPoint المرفقة في مكانها، وتبدو تمامًا كما في Office.
- **تعامل مع المستندات دون إرسالها إلى خادم**: يتم العرض والتحرير داخل المتصفح، لذلك عند فتح ملف محلي لا يُرسل محتواه إلى أي خادم خارجي.

## أضف ibisOffice إلى نظامك الإلكتروني

أسرع طريقة هي npm. أمر واحد يضع نسخة المتصفح في مشروعك:

```sh
npm install @ibisjp/ibis-office
```

تحتوي الحزمة [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) على المحرر والمحمِّل الذي تستورده صفحتك. يقوم `npx ibis-office-copy public/ibisoffice` بنسخ المحرر إلى المجلد الذي يقدمه خادمك، ويحصل `npm update` على الإصدار التالي. وإن لم تستخدم npm، فاستخدم الأرشيف أدناه.

نسخة المتصفح مجموعة من الملفات الثابتة. نزّل [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) (نسخة المتصفح من [v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14))، وتحقق منه بواسطة [SHA-256 الخاص به](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256)، وضعه على خادم الويب الخاص بك. تحمّله صفحتك في `iframe` وتمنح ibisOffice عددًا من الدوال (عرض الملفات وفتحها وحفظها)؛ ويحتفظ نظامك بالملفات وتسجيل الدخول والصلاحيات، ويعمل المحرر في متصفح الزائر.

يحتوي [تضمين نسخة المتصفح](web-embedding.md) على التنزيل والتحقق، والإعداد الأدنى (أين تضع الملفات، وإعدادات الخادم، وأصغر صفحة تفتح مستندًا)، وكل الخيارات والدوال والأحداث (بالإنجليزية فقط).

## البناء

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- على Windows، ابنِ باستخدام `cargo build --release -p ibis-office-app` (تتضمن مساحة العمل كاملةً حزمة خاصة بـ Linux فقط)؛ والتطبيق هو `target\release\ibisOffice.exe`.
- على macOS، يبني `scripts/bundle-macos.sh --release` التطبيق في `target/release/ibisOffice.app`.
- على Linux، يبني `scripts/bundle-linux.sh --release` ملف AppImage في `target/dist/ibisOffice-<version>-Linux.AppImage`، ويبني `scripts/bundle-flatpak.sh --release` حزمة Flatpak في `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` (يتطلب `flatpak-builder`).
- لنسخة المتصفح، ابنِ باستخدام `scripts/build-web.sh --release` وقدّم `www/` (المتصفحات التي تدعم WebGPU: Chrome وEdge وSafari 26 أو أحدث).

## الميزات المنفذة

ينفّذ ibisOffice مجموعة شاملة من الميزات لمستندات Word (.docx) وExcel (.xlsx) وPowerPoint (.pptx)، متوافقة تمامًا مع مواصفة ECMA-376.

للاطلاع على القائمة الكاملة للميزات المنفذة في الصيغ الثلاث (أكثر من 1,800 بند)، انظر (بالإنجليزية فقط):

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## الترخيص

ibisOffice مرخصة **بترخيص مزدوج: AGPL-3.0-only وترخيص تجاري**.

- **AGPL-3.0**: مجاني للاستخدام والتعديل والتوزيع كبرنامج مفتوح المصدر. إذا قدّمت نسخة معدّلة كخدمة عبر الشبكة، فيجب عليك أيضًا نشر شيفرتها المصدرية بموجب AGPL-3.0. انظر [LICENSE](../LICENSE).
- **الترخيص التجاري**: إذا دمجت ibisOffice في منتج أو خدمة لا تستطيع الالتزام بشروط AGPL-3.0 (نشر الشيفرة المصدرية)، فاستخدم الترخيص التجاري. انظر [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md).

جميع حقوق النشر في ibisOffice تملكها ibis inc.، وهذا ما يتيح تقديمها بالترخيصين معًا.

المكونات التي نستخدمها والإشعارات التي تشترطها تراخيصها مدرجة في [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) (لكل نسخة بناء: [www/license.md](../www/license.md)، و[crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md)، و[crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)). تُنشر تفرعاتنا المعدَّلة من GPUI (Apache-2.0) باسم [gpui-pre](https://github.com/ibisjp/gpui-pre) و[gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos) و[gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows) و[gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux) و[gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) و[gpui-pre-web](https://github.com/ibisjp/gpui-pre-web).

## المساهمة

نرحّب بتقارير الأخطاء والطلبات واقتراحات الإصلاح في Issues (لا نقبل طلبات Pull Request في الوقت الحالي). بالنسبة إلى Issue يتضمن شيفرة، يكفي رد من سطر واحد على [CLA](CLA.md) الخاصة بنا لنتمكن من استخدامه؛ انظر [CONTRIBUTING.md](CONTRIBUTING.md) (بالإنجليزية فقط). يرجى الإبلاغ عن مشكلات الأمان عبر القنوات الواردة في [SECURITY.md](SECURITY.md)، لا في Issues.

## العلامات التجارية

Microsoft وMicrosoft Office وMicrosoft 365 وWord وExcel وPowerPoint علامات تجارية مسجلة أو علامات تجارية لشركة Microsoft Corporation في الولايات المتحدة ودول أخرى. LibreOffice علامة تجارية مسجلة أو علامة تجارية لمؤسسة The Document Foundation، وONLYOFFICE لشركة Ascensio System SIA. جميع أسماء الشركات والمنتجات الأخرى علامات تجارية مسجلة أو علامات تجارية تعود لمالكيها. ibisOffice غير تابعة لأي من هذه الشركات ولا تحظى بتأييدها أو رعايتها.

اسم ibisOffice وشعارها علامتان تجاريتان لشركة ibis inc. انظر [TRADEMARK.md](TRADEMARK.md) (بالإنجليزية فقط) لمعرفة كيفية استخدامهما. وأي شيء مبني على ibisOffice يجب أن يعرض عبارة "Powered by ibisOffice".

---

© ibis inc.

</div>
