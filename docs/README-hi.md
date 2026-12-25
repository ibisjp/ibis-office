<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <b>हिन्दी</b> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>अगली पीढ़ी का ऑफ़िस सुइट, जो Rust और GPU से बना है और आपके दस्तावेज़ों को ठीक वैसे ही खोलता है जैसे Microsoft Office उन्हें दिखाता है।</b><br>
  Word (.docx), Excel (.xlsx) और PowerPoint (.pptx) — तेज़, सटीक, हर जगह।
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="ibisOffice में खुले Word, Excel और PowerPoint दस्तावेज़" width="100%">
</p>

## ibisOffice क्या है?

ibisOffice Word, Excel और PowerPoint दस्तावेज़ों को देखने, संपादित करने और सहेजने के लिए एक ऑफ़िस सुइट है। यह पूरी तरह Rust में लिखा गया है और सब कुछ GPU पर बनाता है। एक ही कोडबेस macOS, Windows और Linux पर डेस्कटॉप ऐप के रूप में चलता है, और वेब ब्राउज़र में भी।

हमारा लक्ष्य सरल है: Microsoft Office में बना दस्तावेज़ ibisOffice में खोलने पर भी वैसा ही दिखना चाहिए। लाइन ब्रेक, पेज ब्रेक, टेबल की बॉर्डर, यहाँ तक कि चार्ट के टिक मार्क भी — हम हर हिस्सा ऐसे बनाते हैं कि परिणाम Office जैसा ही हो।

## शुरू करें

### डेस्कटॉप ऐप डाउनलोड करें

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="Windows के लिए डाउनलोड" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64-बिट)</small><br>
      <small>ARM64: नीचे दिया गया लिंक देखें</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="Mac के लिए डाउनलोड" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 या उसके बाद (Apple silicon)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="Linux के लिए डाउनलोड" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**: `ibisOffice-0.8.14-Windows.zip` डाउनलोड करके अनज़िप करें, फिर `ibisOffice` फ़ोल्डर में `ibisOffice.exe` चलाएँ। Windows on ARM वाले PC (Snapdragon और अन्य) पर उसी तरीके से [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip) का उपयोग करें।
- **macOS**: `ibisOffice-0.8.14-macOS.zip` डाउनलोड करके अनज़िप करें, फिर `ibisOffice.app` को अपने Applications फ़ोल्डर में ले जाएँ।
- **Linux**: `ibisOffice-0.8.14-Linux.AppImage` डाउनलोड करें, उसे प्रोग्राम के रूप में चलने की अनुमति दें (`chmod +x`), और डबल-क्लिक करें। प्रमुख डेस्कटॉप Linux वितरणों पर चलता है (glibc 2.31 या बाद का: Ubuntu, Debian, Fedora, Arch Linux आदि)। किसी इंस्टॉलेशन या FUSE की ज़रूरत नहीं है।
  NixOS पर, [ibisOffice on NixOS](nixos.md) देखें (केवल अंग्रेज़ी में)।
- **वेब संस्करण आज़माएँ**: ब्राउज़र में [playground](https://ibisjp.github.io/ibis-office/) खोलें — कोई इंस्टॉलेशन नहीं (WebGPU वाला ब्राउज़र चाहिए)। नमूना Word, Excel और PowerPoint दस्तावेज़ खोलें और तुरंत आज़माएँ।
- **Changelog**: रिलीज़ नोट्स और हाल के अपडेट के लिए [CHANGELOG.md](../CHANGELOG.md) देखें।
- **वीडियो देखें**: ibisOffice का परिचय (YouTube)।

  [![ibisOffice परिचय वीडियो](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **कमांड-लाइन इंटरफ़ेस**: बैच में हेडलेस PDF/PNG रूपांतरण, प्रिंट सेटिंग और प्रदर्शन बेंचमार्किंग के लिए, [Command-Line Options](cli-options.md) देखें (केवल अंग्रेज़ी में)।
- **MCP**: ChatGPT, Claude Code, Codex, Antigravity और Visual Studio Code जैसे AI टूल से ibisOffice को नियंत्रित करें। सेटअप के लिए [MCP](mcp.md) देखें (केवल अंग्रेज़ी में)।
- **वेब संस्करण को एम्बेड करना**: इसे अपने वेब सर्वर पर रखें और अपने सिस्टम से दस्तावेज़ खोलें, वैकल्पिक Close और Download बटन के साथ जो आपके पेज को इवेंट भेजते हैं; देखें [Embedding the browser version](web-embedding.md) (केवल अंग्रेज़ी में)।

## लक्ष्य

ibisOffice एक विश्व-स्तरीय ओपन-सोर्स ऑफ़िस सुइट बनना चाहता है।

- **गति और मज़बूती**: मेमोरी-सुरक्षित Rust कोड जो बड़े दस्तावेज़ तेज़ी से खोलता है और क्रैश नहीं होता।
- **Microsoft Office जैसा ही दिखे**: टेक्स्ट की स्थिति, लाइन ब्रेक, पेज ब्रेक, टेबल, चार्ट और आकृतियाँ ठीक वैसे ही बनाई जाती हैं जैसे Office बनाता है।
- **फ़ाइलें Microsoft Office की फ़ाइलें ही रहें**: खोलें और सहेजें, फिर Office में दोबारा खोलें — सामग्री या लेआउट में कुछ नहीं खोता।
- **कोई भी OS**: डेस्कटॉप ऐप macOS, Windows और Linux पर एक जैसा काम करता है और एक जैसा दिखता है।
- **ब्राउज़र में नेटिव गति**: WebAssembly और WebGPU के साथ, किसी इंस्टॉलेशन की ज़रूरत नहीं।
- **रियल-टाइम सहयोग**: सर्वर संस्करण के साथ कई लोग एक ही दस्तावेज़ को एक साथ संपादित कर सकते हैं।

## विशेषताएँ

### तीन फ़ॉर्मेट, एक ऐप

- **दस्तावेज़ (.docx)**: अनुच्छेद और स्टाइल, बुलेट और नंबरिंग, टेबल, कॉलम, वर्टिकल टेक्स्ट, रूबी और पूर्वी एशियाई टाइपोग्राफ़ी, फ़ुटनोट और एंडनोट, हेडर और फ़ुटर, फ़ील्ड (पेज नंबर, विषय-सूचियाँ, इंडेक्स, क्रॉस-रेफ़रेंस), समीकरण (OMML, LaTeX, UnicodeMath), आकृतियाँ, इमेज, चार्ट, SmartArt, इंक एनोटेशन, ट्रैक चेंजेस और कमेंट, मेल मर्ज, कंटेंट कंट्रोल, दस्तावेज़ सुरक्षा, और फ़ॉर्मेट रूपांतरण (.doc, .rtf, .odt, .html, .txt, .pdf)।
- **स्प्रेडशीट (.xlsx)**: 500 से अधिक वर्कशीट फ़ंक्शन, डायनामिक ऐरे और स्पिलिंग, `LET` और `LAMBDA`, स्ट्रक्चर्ड और 3D रेफ़रेंस, कंडीशनल फ़ॉर्मेटिंग (डेटा बार, कलर स्केल, आइकन सेट), नंबर फ़ॉर्मेट (जापानी युग और कस्टम फ़ॉर्मेट सहित), सेल के भीतर रिच टेक्स्ट और फ़्यूरिगाना, AutoFilter, मल्टी-कॉलम सॉर्ट, टेबल, PivotTable और PivotChart, स्लाइसर और टाइमलाइन, 2D/3D और Office 2016+ चार्ट (Waterfall, Treemap, Sunburst, Histogram, Pareto, Box & Whisker, Funnel), स्पार्कलाइन, फ़ॉर्म कंट्रोल, इंक एनोटेशन, डेटा वैलिडेशन, Flash Fill, कंसोलिडेशन, सबटोटल, What-If Analysis (Goal Seek, Data Tables, Scenario Manager, Forecast Sheet, Solver), Power Query डेटा टेबल, थ्रेडेड कमेंट और नोट्स, शीट और वर्कबुक सुरक्षा, और फ़ॉर्मेट रूपांतरण (.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf)।
- **प्रेज़ेंटेशन (.pptx)**: स्लाइड मास्टर, लेआउट, थीम और वेरिएंट, कस्टम स्लाइड आकार, सेक्शन, हेडर और फ़ुटर, स्पीकर नोट्स और हैंडआउट; आकृतियाँ (ECMA-376 की सभी 187 प्रीसेट ज्यामितियाँ, बूलियन मर्ज ऑपरेशन, वर्टेक्स एडिटिंग, 3D रोटेशन, बेवल और एक्सट्रूज़न), WordArt और टेक्स्ट इफ़ेक्ट, समीकरण, टेबल, चार्ट, SmartArt, चित्र (आकृति में क्रॉप, आर्टिस्टिक इफ़ेक्ट, बैकग्राउंड हटाना), 3D मॉडल, वीडियो और ऑडियो (ट्रिम, फ़ेड, बुकमार्क, क्लोज़्ड कैप्शन), इंक एनोटेशन, एक्शन बटन और ज़ूम लिंक; एनिमेशन (एंट्रेंस, एम्फ़सिस, एग्ज़िट, मोशन पाथ, ट्रिगर, चार्ट/SmartArt बिल्ड स्टेप), स्लाइड ट्रांज़िशन (Morph और साउंड इफ़ेक्ट सहित), स्लाइड शो और प्रेज़ेंटर व्यू (डुअल-डिस्प्ले, टेलीप्रॉम्पटर, लेज़र और पेन एनोटेशन), कस्टम शो, रिहर्सल और रिकॉर्डिंग प्रीव्यू, कमेंट, प्रेज़ेंटेशन तुलना, एक्सेसिबिलिटी चेकर, पासवर्ड एन्क्रिप्शन, और फ़ॉर्मेट रूपांतरण/एक्सपोर्ट (.ppt, .odp, .ppsx, .potx, .pdf, .png, एनिमेटेड .gif)।
- **मैक्रो-सक्षम फ़ाइलें** (.docm, .xlsm, .pptm) भी खुलती और सहेजी जाती हैं। Windows, macOS और Linux पर **मैक्रो सक्षम करें** दबाने के बाद कार्यपुस्तिका के VBA मैक्रो चलाए, संपादित और डीबग किए जा सकते हैं; उससे पहले कोई मैक्रो नहीं चलता। यह सुविधा प्रायोगिक है। दस्तावेज़ों और प्रस्तुतियों के मैक्रो, और ब्राउज़र तथा फ़ोन पर सभी मैक्रो, जैसे हैं वैसे ही रखे जाते हैं और नहीं चलते।

### संगतता, नापी हुई — अंदाज़े से नहीं

हम दृश्य संगतता को माप से सत्यापित करते हैं। हर फ़ीचर के लिए हम परीक्षण दस्तावेज़ बनाते हैं और असली Word, Excel और PowerPoint द्वारा बनाए PDF की तुलना ibisOffice द्वारा बनाई गई छवि से पिक्सेल-दर-पिक्सेल करते हैं। ibisOffice द्वारा सहेजी गई फ़ाइलों की जाँच की जाती है कि वे Office में बिना मरम्मत के खुलें।

### GPU पर बनी तेज़ स्क्रीन

स्क्रीन GPU पर बनती है (macOS पर Metal, Windows पर DirectX, Linux पर Vulkan, ब्राउज़र में WebGPU), इसलिए स्क्रॉलिंग, ज़ूम और शीट बदलना सहज रहता है। UI GPUI से बना है, वह UI फ़्रेमवर्क जो उच्च-प्रदर्शन वाले Zed एडिटर के लिए बनाया गया था।

### डेस्कटॉप और ब्राउज़र

वही Rust कोड नेटिव ऐप के रूप में चलता है और WebAssembly के रूप में ब्राउज़र के भीतर भी।

## खूबियाँ

- **Rust में शुरू से लिखा नया कार्यान्वयन**: पुराने ऑफ़िस सुइट्स से विरासत में मिला कोई लेगेसी कोड नहीं। मेमोरी-सुरक्षित, समानांतर और तेज़।
- **रेंडरिंग संगतता, प्रक्रिया द्वारा सुनिश्चित**: 70,000 से अधिक परीक्षण लगातार ibisOffice के आउटपुट की तुलना Office के आउटपुट से पिक्सेल-दर-पिक्सेल करते हैं।
- **हर संपादन एक "कमांड" है**: हर बदलाव एक ऐसी कमांड से होकर जाता है जिसमें केवल ID और अंतिम मान होते हैं। यही पूर्ववत/पुनः करने की इकाई है, और सहयोगी संपादन में सर्वर के साथ आदान-प्रदान की भी इकाई।
- **मानक के प्रति निष्ठा**: फ़ाइलें Office Open XML के अंतरराष्ट्रीय मानक (ECMA-376 / ISO/IEC 29500 / JIS X 4191) के अनुसार पढ़ी और लिखी जाती हैं। आकृति की रूपरेखा जैसी अंतर्निर्मित परिभाषाएँ Ecma द्वारा वितरित आधिकारिक ECMA-376 डेटा का उपयोग करती हैं, बिना किसी संशोधन के।
- **AI-नेटिव, MCP के साथ**: `ibisOffice --mcp` (Windows पर `ibisOffice-mcp.exe`) ibisOffice को MCP (Model Context Protocol) सर्वर के रूप में चलाता है (देखें [Using ibisOffice from an AI assistant](mcp.md), केवल अंग्रेज़ी में)। Claude जैसा AI सहायक Word, Excel और PowerPoint फ़ाइलें खोल सकता है, उनका टेक्स्ट, सेल, टेबल और स्लाइड पढ़ और संपादित कर सकता है, संपादन पूर्ववत कर सकता है, और उन्हें सहेज या एक्सपोर्ट कर सकता है। केवल वे फ़ोल्डर पहुँच में आते हैं जिन्हें आप अनुमति देते हैं।
- **केवल व्यावसायिक उपयोग के लिए सुरक्षित घटक**: हम जिन सभी लाइब्रेरी पर निर्भर हैं, वे ऐसे लाइसेंस के तहत हैं जो व्यावसायिक उपयोग की अनुमति देते हैं, जैसे Apache-2.0, MIT या BSD। कोई copyleft लाइब्रेरी उपयोग नहीं की जाती (हर बदलाव पर `cargo deny` से जाँचा जाता है)।

## प्रेरणा

हम ibisStorage प्रदान करते हैं, Google Drive जैसी फ़ाइल स्टोरेज और साझाकरण सेवा। इसे Office फ़ाइलों का ऑनलाइन पूर्वावलोकन और संपादन करना होता है — तेज़ी से, सटीक रूप से, और सर्वर पर बोझ डाले बिना। इसी कारण हम ibisOffice बना रहे हैं।

## गति

छोटा मतलब तेज़। कोष्ठकों में दिए अंक बताते हैं कि हर उत्पाद ने ibisOffice से कितने गुना अधिक समय लिया।

### फ़ाइल खोलने से पहली स्क्रीन तक

ऐप पहले से चल रहा हो, तब फ़ाइल खोलने का अनुरोध देने से लेकर पहला पेज (pptx के लिए पहली स्लाइड, xlsx के लिए पहली शीट की पहली स्क्रीन) पूरी तरह दिखने तक का समय।

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| फ़ाइल | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| प्रेज़ेंटेशन (.pptx)<br>31 स्लाइड, 35.9 MB | **0.59 सेकंड** | 2.16 सेकंड (3.7×) | 4.40 सेकंड (7.5×) | 4.75 सेकंड (8.1×) |
| दस्तावेज़ (.docx)<br>अंग्रेज़ी में 140–154 पेज, 0.12 MB | **0.45 सेकंड** | 1.11 सेकंड (2.5×) | 1.70 सेकंड (3.8×) | 3.15 सेकंड (7.0×) |
| स्प्रेडशीट (.xlsx)<br>22 शीट, 29 चार्ट, 589,000 फ़ॉर्मूले, 13.7 MB | **0.52 सेकंड** | 14.07 सेकंड (27.0×) | 6.82 सेकंड (13.1×) | 9.36 सेकंड (17.9×) |

हमने ऐप की विंडो रिकॉर्ड की (अधिकतम 60 फ़्रेम प्रति सेकंड) और वीडियो से वह समय मापा जो खोलने के अनुरोध से लेकर स्क्रीन के बदलना बंद होने तक लगा। अंतिम फ़्रेम की जाँच आँख से की गई।

### 1,000,000 पंक्तियों वाली CSV: पहले दृश्य तक का समय

ऐप पहले से चल रहा हो, तब 1,000,000 पंक्तियों वाली CSV फ़ाइल खोलने का अनुरोध देने से लेकर पहली स्क्रीन दिखने और देखने, स्क्रॉल करने और ज़ूम करने के लिए तैयार होने तक का समय।

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| फ़ाइल | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| बड़ी CSV (.csv)<br>1,048,576 पंक्तियाँ, 20 कॉलम, 116 MB<br>*(पहले दृश्य तक का समय)* | **0.78 सेकंड** | 11.30 सेकंड (14.5×) | 19.04 सेकंड (24.4×) | 137.3 सेकंड* (176.0×) |

\* ONLYOFFICE 1,000,000 पंक्तियों वाली फ़ाइल नहीं खोल सका (5 मिनट बाद टाइमआउट); इसका अनुमान उसके 300,000 पंक्तियों के लोड समय (41.60 सेकंड) के 3.3 गुना से लगाया गया है।

### PDF में बदलना

कमांड-लाइन रूपांतरण शुरू करने से लेकर PDF पूरी तरह लिखे जाने तक का समय।

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| फ़ाइल | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| प्रेज़ेंटेशन (.pptx)<br>31 स्लाइड, 35.9 MB | **1.42 सेकंड** | 8.40 सेकंड (5.9×) | 32.26 सेकंड (22.8×) | 5.87 सेकंड (4.1×) |
| दस्तावेज़ (.docx)<br>अंग्रेज़ी में 140–154 पेज, 0.12 MB | **0.69 सेकंड** | 12.49 सेकंड (18.1×) | 3.45 सेकंड (5.0×) | 4.19 सेकंड (6.1×) |
| स्प्रेडशीट (.xlsx)<br>22 शीट, 29 चार्ट, 589,000 फ़ॉर्मूले, 13.7 MB | **7.26 सेकंड** | 42.94 सेकंड (5.9×) | 19.46 सेकंड (2.7×) | 24.89 सेकंड (3.4×) |

रूपांतरण के तरीके: ibisOffice `ibisOffice --export pdf` से; Microsoft Office AppleScript के जरिए खोलकर PDF के रूप में सहेजकर; LibreOffice `soffice --headless --convert-to pdf` से; ONLYOFFICE ऐप के साथ आने वाले x2t कन्वर्टर से।

### परीक्षण की शर्तें

- वातावरण: Apple M2 Pro, 16 GB मेमोरी, macOS 26.5.1। संस्करण: ibisOffice 0.1.0 (डेवलपमेंट बिल्ड), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0। माप 29–30 सितंबर 2026 को लिए गए।
- हर आँकड़ा एक ही रन का है। हर रन ऐप की सभी प्रक्रियाएँ बंद करके शुरू हुआ।
- फ़ाइलें काल्पनिक डेटा से और एक सार्वजनिक दस्तावेज़ से बनाई गई हैं जिसका मेटाडेटा हटाया गया है, और `test/benchmark/` में प्रकाशित हैं।

## उपयोग के मामले

### डेस्कटॉप ऐप (macOS, Windows, Linux)

- **आपका रोज़मर्रा का ऑफ़िस सॉफ़्टवेयर**: Word, Excel और PowerPoint दस्तावेज़ बनाएँ और संपादित करें, और उन्हें Office जैसे ही फ़ॉर्मेट में सहेजें।
- **आपको मिले दस्तावेज़ तुरंत जाँचें**: ईमेल या चैट से आई फ़ाइलें बिना इंतज़ार खोलें, और उन्हें ठीक वैसे पढ़ें जैसे Office में बनाई गई थीं। बड़ी वर्कबुक और लंबी प्रेज़ेंटेशन भी जल्दी खुलती हैं।
- **PDF और इमेज में एक्सपोर्ट**: बिना विंडो खोले कमांड लाइन से PDF या PNG में एक्सपोर्ट करें — सर्वर पर बैच रूपांतरण और स्वचालित प्रसंस्करण के लिए तैयार।

### वेब संस्करण (WebAssembly + WebGPU)

- **बिना कुछ इंस्टॉल किए उपयोग करें**: ब्राउज़र में खोलें और वही स्क्रीन और वही रेंडरिंग पाएँ जो डेस्कटॉप ऐप में है, दस्तावेज़ देखने और संपादित करने के लिए। उन कंप्यूटरों पर काम करता है जहाँ सॉफ़्टवेयर इंस्टॉल नहीं किया जा सकता, और साझा मशीनों पर भी।
- **वेब सिस्टम में दस्तावेज़ देखना और संपादन जोड़ें**: व्यावसायिक सिस्टम, SaaS उत्पादों और पोर्टलों के भीतर, संलग्न Word, Excel और PowerPoint दस्तावेज़ वहीं देखें और संपादित करें, बिल्कुल Office जैसे दिखते हुए।
- **दस्तावेज़ सर्वर पर भेजे बिना संभालें**: रेंडरिंग और संपादन ब्राउज़र के भीतर होते हैं, इसलिए स्थानीय फ़ाइल खोलने पर उसकी सामग्री किसी बाहरी सर्वर पर नहीं भेजी जाती।

## अपने वेब सिस्टम में ibisOffice जोड़ें

सबसे तेज़ तरीका npm है। एक कमांड ब्राउज़र वाला संस्करण आपके प्रोजेक्ट में डाल देता है:

```sh
npm install @ibisjp/ibis-office
```

पैकेज [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) में एडिटर और वह लोडर है जिसे आपका पेज इम्पोर्ट करता है। `npx ibis-office-copy public/ibisoffice` एडिटर को उस फ़ोल्डर में कॉपी करता है जिसे आपका सर्वर सर्व करता है, और `npm update` अगला रिलीज़ लाता है। npm के बिना, नीचे दिया आर्काइव इस्तेमाल करें।

ब्राउज़र संस्करण स्टैटिक फ़ाइलों का समूह है। [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) डाउनलोड करें ([v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14) का ब्राउज़र संस्करण), उसे [उसके SHA-256](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256) से जाँचें, और अपने वेब सर्वर पर रखें। आपका पेज उसे `iframe` में लोड करता है और ibisOffice को कुछ फ़ंक्शन देता है (फ़ाइलों की सूची, खोलना और सहेजना); फ़ाइलें, साइन-इन और अनुमतियाँ आपके सिस्टम के पास रहती हैं, और एडिटर विज़िटर के ब्राउज़र में चलता है।

[Embedding the browser version](web-embedding.md) में डाउनलोड और जाँच, न्यूनतम सेटअप (फ़ाइलें कहाँ रखें, सर्वर सेटिंग, वह सबसे छोटा पेज जो दस्तावेज़ खोलता है) और हर विकल्प, फ़ंक्शन और इवेंट दिए गए हैं (केवल अंग्रेज़ी में)।

## बिल्ड करना

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- Windows पर `cargo build --release -p ibis-office-app` से बिल्ड करें (पूरे वर्कस्पेस में एक केवल-Linux crate है); ऐप `target\release\ibisOffice.exe` है।
- macOS पर `scripts/bundle-macos.sh --release` ऐप को `target/release/ibisOffice.app` में बनाता है।
- Linux पर `scripts/bundle-linux.sh --release` AppImage को `target/dist/ibisOffice-<version>-Linux.AppImage` में बनाता है, और `scripts/bundle-flatpak.sh --release` Flatpak बंडल को `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` में बनाता है (`flatpak-builder` की ज़रूरत है)।
- ब्राउज़र संस्करण के लिए `scripts/build-web.sh --release` से बिल्ड करें और `www/` सर्व करें (WebGPU वाले ब्राउज़र: Chrome, Edge, Safari 26 या बाद का)।

## लागू की गई विशेषताएँ

ibisOffice Word (.docx), Excel (.xlsx) और PowerPoint (.pptx) दस्तावेज़ों के लिए विशेषताओं का व्यापक सेट लागू करता है, जो ECMA-376 विनिर्देश का पूरी तरह पालन करता है।

तीनों फ़ॉर्मेट में लागू की गई विशेषताओं की पूरी सूची (1,800 से अधिक आइटम) के लिए देखें (केवल अंग्रेज़ी में):

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## लाइसेंस

ibisOffice **AGPL-3.0-only और वाणिज्यिक लाइसेंस के दोहरे लाइसेंस** के तहत है।

- **AGPL-3.0**: ओपन सोर्स के रूप में मुफ़्त में उपयोग, संशोधन और वितरण। यदि आप संशोधित संस्करण को नेटवर्क पर सेवा के रूप में देते हैं, तो उसका सोर्स भी AGPL-3.0 के तहत प्रकाशित करना होगा। देखें [LICENSE](../LICENSE)।
- **वाणिज्यिक लाइसेंस**: यदि आप ibisOffice को ऐसे उत्पाद या सेवा में शामिल करते हैं जो AGPL-3.0 की शर्तें (सोर्स प्रकाशित करना) पूरी नहीं कर सकती, तो कृपया वाणिज्यिक लाइसेंस का उपयोग करें। देखें [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md)।

ibisOffice के सभी कॉपीराइट ibis inc. के पास हैं, और इसी कारण इसे दोनों लाइसेंसों के तहत दिया जा सकता है।

हम जिन घटकों का उपयोग करते हैं और उनके लाइसेंसों द्वारा आवश्यक सूचनाएँ [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) में सूचीबद्ध हैं (हर बिल्ड के लिए: [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md))। GPUI (Apache-2.0) के हमारे संशोधित फ़ोर्क [gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) और [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web) के रूप में प्रकाशित हैं।

## योगदान

Issues में बग रिपोर्ट, अनुरोध और प्रस्तावित सुधार स्वागत योग्य हैं (हम फ़िलहाल Pull Requests स्वीकार नहीं करते)। कोड वाले Issue के लिए, हमारे [CLA](CLA.md) पर एक पंक्ति का उत्तर देने से हम उसका उपयोग कर सकते हैं; देखें [CONTRIBUTING.md](CONTRIBUTING.md) (केवल अंग्रेज़ी में)। सुरक्षा समस्याएँ [SECURITY.md](SECURITY.md) में दिए चैनलों से रिपोर्ट करें, Issues में नहीं।

## ट्रेडमार्क

Microsoft, Microsoft Office, Microsoft 365, Word, Excel और PowerPoint, Microsoft Corporation के संयुक्त राज्य अमेरिका और अन्य देशों में पंजीकृत ट्रेडमार्क या ट्रेडमार्क हैं। LibreOffice, The Document Foundation का पंजीकृत ट्रेडमार्क या ट्रेडमार्क है, और ONLYOFFICE, Ascensio System SIA का। अन्य सभी कंपनियों और उत्पादों के नाम अपने-अपने स्वामियों के पंजीकृत ट्रेडमार्क या ट्रेडमार्क हैं। ibisOffice इनमें से किसी भी कंपनी से संबद्ध नहीं है, न ही उनके द्वारा अनुमोदित या प्रायोजित है।

ibisOffice का नाम और लोगो ibis inc. के ट्रेडमार्क हैं। उनके उपयोग का तरीका देखें [TRADEMARK.md](TRADEMARK.md) (केवल अंग्रेज़ी में)। ibisOffice पर आधारित किसी भी चीज़ पर "Powered by ibisOffice" प्रदर्शित होना चाहिए।

---

© ibis inc.
