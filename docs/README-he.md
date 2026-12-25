<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <b>עברית</b> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <a href="README-ko.md">한국어</a></p>

<div dir="rtl">

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>חבילת המשרד מהדור הבא, שנבנתה עם Rust ו-GPU, ופותחת את המסמכים שלכם בדיוק כפי שמיקרוסופט אופיס מציג אותם.</b><br>
  Word (.docx), Excel (.xlsx) ו-PowerPoint (.pptx) — מהיר, מדויק, בכל מקום.
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="מסמכי Word, Excel ו-PowerPoint הפתוחים ב-ibisOffice" width="100%">
</p>

## מהו ibisOffice?

ibisOffice היא חבילת משרד לצפייה, עריכה ושמירה של מסמכי Word, Excel ו-PowerPoint. היא נכתבה כולה ב-Rust, וכל התוכן מצויר על ה-GPU. אותו בסיס קוד יחיד פועל כאפליקציית שולחן עבודה ב-macOS, ב-Windows וב-Linux, וגם בדפדפן האינטרנט.

המטרה שלנו פשוטה: מסמך שנוצר ב-Microsoft Office צריך להיראות אותו דבר כשפותחים אותו ב-ibisOffice. מעברי שורה, מעברי עמוד, מסגרות טבלאות ואפילו סימוני הציר בתרשימים — כל חלק נבנה כך שיניב את אותה תוצאה כמו ב-Office.

## התחלה מהירה

### הורדת אפליקציית שולחן העבודה

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="הורדה ל-Windows" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64 סיביות)</small><br>
      <small>ARM64: ראו את הקישור למטה</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="הורדה ל-Mac" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 ומעלה (שבבי Apple silicon)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="הורדה ל-Linux" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**: הורידו ופתחו את `ibisOffice-0.8.14-Windows.zip`, ואז הריצו את `ibisOffice.exe` שבתיקייה `ibisOffice`. במחשב Windows על ARM (Snapdragon ואחרים), השתמשו באותה דרך עם [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip).
- **macOS**: הורידו ופתחו את `ibisOffice-0.8.14-macOS.zip`, ואז העבירו את `ibisOffice.app` לתיקיית היישומים (Applications).
- **Linux**: הורידו את `ibisOffice-0.8.14-Linux.AppImage`, אפשרו לו לרוץ כתוכנית (`chmod +x`), ולחצו עליו פעמיים. פועל בהפצות Linux מרכזיות לשולחן העבודה (glibc 2.31 ומעלה: Ubuntu, Debian, Fedora, Arch Linux ועוד). אין צורך בהתקנה או ב-FUSE.
  ב-NixOS, ראו [ibisOffice על NixOS](nixos.md) (באנגלית בלבד).
- **נסו את הגרסה לדפדפן**: פתחו את [המגרש לניסוי](https://ibisjp.github.io/ibis-office/) בדפדפן שלכם — ללא התקנה (נדרש דפדפן עם WebGPU). פתחו את מסמכי הדוגמה של Word, Excel ו-PowerPoint ונסו מיד.
- **יומן השינויים**: הערות השחרור והעדכונים האחרונים נמצאים ב-[CHANGELOG.md](../CHANGELOG.md).
- **צפו בסרטון**: הצגה של ibisOffice (YouTube).

  [![סרטון הצגת ibisOffice](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **ממשק שורת הפקודה**: להמרה ללא מסך לקבצי PDF/PNG בקבוצות, הגדרות הדפסה ומדידת ביצועים, ראו [אפשרויות שורת הפקודה](cli-options.md) (באנגלית בלבד).
- **MCP**: שליטה ב-ibisOffice מכלי בינה מלאכותית כמו ChatGPT, Claude Code, Codex, Antigravity ו-Visual Studio Code. להגדרה, ראו [MCP](mcp.md) (באנגלית בלבד).
- **הטמעת הגרסה לדפדפן**: הציבו אותה בשרת האינטרנט שלכם ופתחו מסמכים מהמערכת שלכם, עם כפתורי „סגירה“ ו-„הורדה“ אופציונליים ששולחים אירוע לדף שלכם; ראו [הטמעת הגרסה לדפדפן](web-embedding.md) (באנגלית בלבד).

## מטרות

ibisOffice שואפת להיות חבילת משרד קוד פתוח ברמה עולמית.

- **מהירות ועמידות**: קוד Rust בטוח מבחינת זיכרון, שפותח מסמכים גדולים במהירות ואינו קורס.
- **נראה בדיוק כמו Microsoft Office**: מיקומי טקסט, מעברי שורה, מעברי עמוד, טבלאות, תרשימים וצורות מצוירים בדיוק כפי ש-Office מציר אותם.
- **קבצים שנשארים קבצי Microsoft Office**: פותחים ושומרים, ואז פותחים מחדש ב-Office — שום דבר מהתוכן או מהפריסה לא אובד.
- **כל מערכת הפעלה**: אפליקציית שולחן העבודה עובדת ונראית אותו דבר ב-macOS, ב-Windows וב-Linux.
- **מהירות מקורית בדפדפן**: בעזרת WebAssembly ו-WebGPU, ללא צורך בהתקנה.
- **עריכה משותפת בזמן אמת**: בגרסת השרת, כמה אנשים עורכים את אותו מסמך באותו זמן.

## תכונות

### שלושה פורמטים, אפליקציה אחת

- **מסמכים (.docx)**: פסקאות וסגנונות, תבליטים ומספור, טבלאות, עמודות, טקסט אנכי, הערות צד (ruby) וטיפוגרפיה מזרח-אסייתית, הערות שוליים והערות סיום, כותרות עליונות ותחתונות, שדות (מספרי עמודים, תוכן עניינים, מפתחות והפניות צולבות), משוואות (OMML, LaTeX, UnicodeMath), צורות, תמונות, תרשימים, SmartArt, הערות דיו, מעקב שינויים והערות, מיזוג דואר, בקרי תוכן, הגנה על מסמכים, והמרת פורמטים (.doc, .rtf, .odt, .html, .txt, .pdf).
- **גיליונות חישוב (.xlsx)**: יותר מ-500 פונקציות גיליון, מערכים דינמיים והתפשטות, `LET` ו-`LAMBDA`, הפניות מובנות ותלת-ממדיות, עיצוב מותנה (פסי נתונים, סולמות צבע, קבוצות סמלים), פורמטים של מספרים (כולל שנים יפניות ופורמטים מותאמים אישית), טקסט עשיר והערות הגייה (furigana) בתוך תאים, סינון אוטומטי, מיון לפי כמה עמודות, טבלאות, טבלאות ציר (PivotTable) ותרשימי ציר (PivotChart), חותכנים (slicers) וציר זמן, תרשימים דו-ממדיים ותלת-ממדיים ותרשימים מ-Office 2016 ואילך (Waterfall, Treemap, Sunburst, Histogram, Pareto, Box & Whisker, Funnel), גרפי מיני (sparklines), פקדי טופס, הערות דיו, אימות נתונים, Flash Fill, איחוד, סיכומי ביניים, ניתוח מה-אם (Goal Seek, טבלאות נתונים, מנהל תרחישים, גיליון תחזית, Solver), טבלאות נתונים של Power Query, הערות והערות בשרשור, הגנה על גיליון ועל חוברת, והמרת פורמטים (.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf).
- **מצגות (.pptx)**: מאסטרים של שקפים, פריסות, ערכות נושא וגרסאות, גדלי שקפים מותאמים אישית, מקטעים, כותרות עליונות ותחתונות, הערות דובר וחוברות הדפסה; צורות (כל 187 הגיאומטריות המוגדרות מראש של ECMA-376, פעולות איחוד בוליאניות, עריכת קודקודים, סיבוב תלת-ממדי, שיפוע והבלטה), WordArt ואפקטי טקסט, משוואות, טבלאות, תרשימים, SmartArt, תמונות (חיתוך לצורה, אפקטים אמנותיים, הסרת רקע), מודלים תלת-ממדיים, וידאו ושמע (חיתוך, דהייה, סימניות, כתוביות סגורות), הערות דיו, כפתורי פעולה וקישורי זום; אנימציות (כניסה, הדגשה, יציאה, נתיבי תנועה, טריגרים, שלבי בנייה של תרשימים ו-SmartArt), מעברי שקפים (כולל Morph ואפקטי צליל), הקרנת מצגות ותצוגת מגיש (תצוגה כפולה, טלפרומפטר, לייזר וסימון בעט), הקרנות מותאמות אישית, תצוגה מקדימה של חזרה והקלטה, הערות, השוואת מצגות, בודק נגישות, הצפנה בסיסמה, והמרה/ייצוא של פורמטים (.ppt, .odp, .ppsx, .potx, .pdf, .png, ‏.gif מונפש).
- **קבצים עם מאקרואים** (.docm, .xlsm, .pptm) נפתחים ונשמרים גם הם. ב-Windows, ב-macOS וב-Linux אפשר להריץ, לערוך ולנפות באגים במאקרואים של VBA בחוברת עבודה לאחר לחיצה על **הפעל פקודות מאקרו**; לפני כן אף אחד מהם אינו רץ. תכונה זו ניסיונית. מאקרואים במסמכים ובמצגות, וכל המאקרואים בדפדפן ובטלפונים, נשמרים כפי שהם ואינם מופעלים.

### תאימות, נמדדת — לא נבדקת בעין

אנחנו מאמתים את התאימות החזותית בעזרת מדידה. לכל תכונה אנחנו בונים מסמכי בדיקה ומשווים פיקסל אחר פיקסל בין ה-PDF שמפיקים Word, Excel ו-PowerPoint האמיתיים לבין מה ש-ibisOffice מצייר. קבצים שנשמרו ב-ibisOffice נבדקים כדי לוודא שהם נפתחים ב-Office בלי תיקון.

### מסך מהיר, מצויר על ה-GPU

המסך מצויר על ה-GPU (Metal ב-macOS, DirectX ב-Windows, Vulkan ב-Linux, WebGPU בדפדפן), ולכן גלילה, הגדלה והחלפת גיליונות הן חלקות. הממשק נבנה עם GPUI, מסגרת ממשק שנוצרה עבור עורך הקוד בעל הביצועים הגבוהים Zed.

### שולחן עבודה ודפדפן

אותו קוד Rust פועל כאפליקציה מקורית, וכ-WebAssembly בתוך הדפדפן.

## יתרונות

- **מימוש חדש שנכתב מאפס ב-Rust**: בלי קוד מדור קודם שירש מחבילות משרד ישנות. בטוח מבחינת זיכרון, מקבילי ומהיר.
- **תאימות עיבוד מובטחת בתהליך**: יותר מ-70,000 בדיקות משוות ללא הפסקה את הפלט של ibisOffice לזה של Office, פיקסל אחר פיקסל.
- **כל עריכה היא „פקודה“**: כל שינוי עובר דרך פקודה שנושאת רק מזהים וערכים סופיים. זו יחידת הביטול והשחזור, וגם היחידה שמוחלפת עם השרת בעריכה משותפת.
- **נאמן לתקן**: הקבצים נקראים ונכתבים לפי התקן הבינלאומי של Office Open XML (ECMA-376 / ISO/IEC 29500 / JIS X 4191). הגדרות מובנות כמו מתארי צורות משתמשות בנתוני ECMA-376 הרשמיים שמפיץ Ecma, ללא שינוי.
- **מותאם ל-AI, עם MCP**: ‏`ibisOffice --mcp` (ב-Windows, ‏`ibisOffice-mcp.exe`) מפעיל את ibisOffice כשרת MCP (Model Context Protocol) (ראו [שימוש ב-ibisOffice מתוך עוזר AI](mcp.md), באנגלית בלבד). עוזר AI כמו Claude יכול לפתוח קבצים של Word, Excel ו-PowerPoint, לקרוא ולערוך את הטקסט, התאים, הטבלאות והשקפים שבהם, לבטל עריכות, ולשמור או לייצא אותם. ניתן לגשת רק לתיקיות שאישרתם.
- **רק רכיבים שבטוח להשתמש בהם מסחרית**: כל ספרייה שאנחנו מסתמכים עליה נמצאת תחת רישיון המתיר שימוש מסחרי, כמו Apache-2.0, MIT או BSD. לא נעשה שימוש בספריות copyleft (נבדק בכל שינוי בעזרת `cargo deny`).

## מניע

אנחנו מספקים את ibisStorage, שירות אחסון ושיתוף קבצים בדומה ל-Google Drive. הוא צריך לתצוגה מקדימה ולעריכה של קבצי Office באינטרנט — מהר, במדויק, ובלי להעמיס על השרת. לכן אנחנו בונים את ibisOffice.

## מהירות

קטן יותר פירושו מהיר יותר. המספרים בסוגריים מראים פי כמה זמן לקח לכל מוצר יותר מאשר ל-ibisOffice.

### מפתיחת קובץ ועד התצוגה הראשונה

כשהאפליקציה כבר פועלת, הזמן מרגע שמבקשים ממנה לפתוח את הקובץ ועד שהעמוד הראשון (השקף הראשון ב-pptx, המסך הראשון של הגיליון הראשון ב-xlsx) מוצג במלואו.

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| קובץ | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| מצגת (.pptx)<br>31 שקפים, 35.9 MB | **0.59 שנ׳** | 2.16 שנ׳ (3.7×) | 4.40 שנ׳ (7.5×) | 4.75 שנ׳ (8.1×) |
| מסמך (.docx)<br>140–154 עמודים באנגלית, 0.12 MB | **0.45 שנ׳** | 1.11 שנ׳ (2.5×) | 1.70 שנ׳ (3.8×) | 3.15 שנ׳ (7.0×) |
| גיליון חישוב (.xlsx)<br>22 גיליונות, 29 תרשימים, 589,000 נוסחאות, 13.7 MB | **0.52 שנ׳** | 14.07 שנ׳ (27.0×) | 6.82 שנ׳ (13.1×) | 9.36 שנ׳ (17.9×) |

הקלטנו את חלון האפליקציה (עד 60 פריימים בשנייה) ומדדנו מן הסרטון את הזמן מבקשת הפתיחה ועד שהמסך מפסיק להשתנות. הפריים האחרון נבדק בעין.

### CSV של 1,000,000 שורות: זמן עד התצוגה הראשונה

כשהאפליקציה כבר פועלת, הזמן מרגע שמבקשים ממנה לפתוח קובץ CSV של 1,000,000 שורות ועד שהמסך הראשון מוצג ואפשר לצפות בו, לגלול ולהגדיל.

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| קובץ | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| CSV גדול (.csv)<br>1,048,576 שורות, 20 עמודות, 116 MB<br>*(זמן עד התצוגה הראשונה)* | **0.78 שנ׳** | 11.30 שנ׳ (14.5×) | 19.04 שנ׳ (24.4×) | 137.3 שנ׳* (176.0×) |

\* ONLYOFFICE לא הצליחה לפתוח את הקובץ של 1,000,000 השורות (פג זמן לאחר 5 דקות); הערך מוערך לפי פי 3.3 מזמן הטעינה של קובץ 300,000 השורות שלה (41.60 שנ׳).

### המרה ל-PDF

הזמן מרגע התחלת ההמרה משורת הפקודה ועד שקובץ ה-PDF נכתב במלואו.

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| קובץ | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| מצגת (.pptx)<br>31 שקפים, 35.9 MB | **1.42 שנ׳** | 8.40 שנ׳ (5.9×) | 32.26 שנ׳ (22.8×) | 5.87 שנ׳ (4.1×) |
| מסמך (.docx)<br>140–154 עמודים באנגלית, 0.12 MB | **0.69 שנ׳** | 12.49 שנ׳ (18.1×) | 3.45 שנ׳ (5.0×) | 4.19 שנ׳ (6.1×) |
| גיליון חישוב (.xlsx)<br>22 גיליונות, 29 תרשימים, 589,000 נוסחאות, 13.7 MB | **7.26 שנ׳** | 42.94 שנ׳ (5.9×) | 19.46 שנ׳ (2.7×) | 24.89 שנ׳ (3.4×) |

שיטות ההמרה: ibisOffice עם `ibisOffice --export pdf`; Microsoft Office נפתח ונשמר כ-PDF דרך AppleScript; LibreOffice עם `soffice --headless --convert-to pdf`; ONLYOFFICE עם ממיר x2t הכלול באפליקציה.

### תנאי הבדיקה

- סביבה: Apple M2 Pro, 16 GB זיכרון, macOS 26.5.1. גרסאות: ibisOffice 0.1.0 (גרסת פיתוח), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0. המדידות בוצעו ב-29–30 בספטמבר 2026.
- כל מספר הוא תוצאה של הרצה אחת. בכל הרצה כל התהליכים של האפליקציה היו סגורים מראש.
- הקבצים נוצרו מנתונים בדויים ומתוך מסמך ציבורי שמטא-הנתונים שלו הוסרו, והם מפורסמים ב-`test/benchmark/`.

## מקרי שימוש

### אפליקציית שולחן עבודה (macOS, Windows, Linux)

- **תוכנת המשרד היומיומית שלכם**: יוצרים ועורכים מסמכי Word, Excel ו-PowerPoint ושומרים אותם באותם פורמטים כמו Office.
- **בודקים מיד מסמכים שקיבלתם**: פותחים קבצים מדואר אלקטרוני או מצ׳אט בלי לחכות, וקוראים אותם בדיוק כפי שנוצרו ב-Office. גם חוברות עבודה גדולות ומצגות ארוכות נפתחות מהר.
- **ייצוא ל-PDF ולתמונות**: מייצאים ל-PDF או ל-PNG משורת הפקודה בלי לפתוח חלון — מוכן להמרה בקבוצות ולעיבוד אוטומטי בשרתים.

### הגרסה לרשת (WebAssembly + WebGPU)

- **שימוש בלי להתקין כלום**: פשוט פותחים בדפדפן כדי לצפות בערוך מסמכים עם אותו מסך ואותו עיבוד כמו באפליקציית שולחן העבודה. עובד במחשבים שבהם אי אפשר להתקין תוכנה ובמחשבים משותפים.
- **הטמעת צפייה ועריכה של מסמכים במערכות רשת**: בתוך מערכות עסקיות, מוצרי SaaS ופורטלים, צופים ועורכים ישירות במסמכי Word, Excel ו-PowerPoint מצורפים, והם נראים בדיוק כמו ב-Office.
- **טיפול במסמכים בלי לשלוח אותם לשרת**: העיבוד והעריכה מתבצעים בתוך הדפדפן, ולכן כשפותחים קובץ מקומי, תוכנו אינו נשלח לשום שרת חיצוני.

## הוספת ibisOffice למערכת הרשת שלכם

הדרך המהירה ביותר היא npm. פקודה אחת מכניסה את הגרסה לדפדפן לתוך הפרויקט שלכם:

```sh
npm install @ibisjp/ibis-office
```

החבילה [`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) כוללת את העורך ואת הטוען שהדף שלכם מייבא. ‏`npx ibis-office-copy public/ibisoffice` מעתיק את העורך לתיקייה שהשרת שלכם מגיש, ו-`npm update` מביא את הגרסה הבאה. בלי npm, השתמשו בארכיון שלמטה.

הגרסה לדפדפן היא קבוצת קבצים סטטיים. הורידו את [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip) (הגרסה לדפדפן של [v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14)), בדקו אותו עם [ה-SHA-256 שלו](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256), והציבו אותו בשרת האינטרנט שלכם. הדף שלכם טוען אותו ב-`iframe` ומעניק ל-ibisOffice כמה פונקציות (רשימת קבצים, פתיחה ושמירה); המערכת שלכם שומרת על הקבצים, על ההתחברות ועל ההרשאות, והעורך פועל בדפדפן של המבקר.

[הטמעת הגרסה לדפדפן](web-embedding.md) כוללת את ההורדה והבדיקה, ההגדרה המינימלית (איפה למקם את הקבצים, הגדרות השרת, הדף הקטן ביותר שפותח מסמך) וכל האפשרויות, הפונקציות והאירועים (באנגלית בלבד).

## בנייה

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- ב-Windows, בנו עם `cargo build --release -p ibis-office-app` (כל סביבת העבודה כוללת crate שרק ל-Linux); האפליקציה היא `target\release\ibisOffice.exe`.
- ב-macOS, ‏`scripts/bundle-macos.sh --release` בונה את האפליקציה ב-`target/release/ibisOffice.app`.
- ב-Linux, ‏`scripts/bundle-linux.sh --release` בונה AppImage ב-`target/dist/ibisOffice-<version>-Linux.AppImage`, ו-`scripts/bundle-flatpak.sh --release` בונה חבילת Flatpak ב-`target/dist/ibisOffice-<version>-Linux-<arch>.flatpak` (נדרש `flatpak-builder`).
- לגרסה לדפדפן, בנו עם `scripts/build-web.sh --release` והגישו את `www/` (דפדפנים עם WebGPU: Chrome, Edge, Safari 26 ומעלה).

## תכונות שמומשו

ibisOffice מממשת מערך מקיף של תכונות למסמכי Word (.docx), Excel (.xlsx) ו-PowerPoint (.pptx), בהתאמה מלאה למפרט ECMA-376.

לרשימה המלאה של התכונות שמומשו בשלושת הפורמטים (למעלה מ-1,800 פריטים), ראו (באנגלית בלבד):

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## רישיון

ibisOffice מורשית ברישיון **כפול: AGPL-3.0-only ורישיון מסחרי**.

- **AGPL-3.0**: חופשי לשימוש, שינוי והפצה כתוכנה בקוד פתוח. אם אתם מציעים גרסה שעברה שינוי כשירות דרך הרשת, עליכם לפרסם גם את הקוד שלה תחת AGPL-3.0. ראו [LICENSE](../LICENSE).
- **רישיון מסחרי**: אם אתם משלבים את ibisOffice במוצר או בשירות שאינו יכול לעמוד בתנאי AGPL-3.0 (פרסום הקוד), השתמשו ברישיון המסחרי. ראו [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md).

כל זכויות היוצרים על ibisOffice שייכות ל-ibis inc., וזה מה שמאפשר להציע אותה תחת שני הרישיונות.

הרכיבים שאנחנו משתמשים בהם וההודעות שהרישיונות שלהם דורשים מפורטים ב-[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) (לכל בנייה: [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)). הענפים המשונים שלנו של GPUI (Apache-2.0) מפורסמים כ-[gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu) ו-[gpui-pre-web](https://github.com/ibisjp/gpui-pre-web).

## תרומה לפרויקט

דיווחי באגים, בקשות והצעות לתיקון מתקבלים בברוכים הבאים ב-Issues (כרגע איננו מקבלים Pull Requests). ל-Issue שכולל קוד, מספיקה תשובה של שורה אחת ל-[CLA](CLA.md) שלנו כדי שנוכל להשתמש בו; ראו [CONTRIBUTING.md](CONTRIBUTING.md) (באנגלית בלבד). בעיות אבטחה נא לדווח דרך הערוצים שב-[SECURITY.md](SECURITY.md), ולא ב-Issues.

## סימני מסחר

Microsoft, Microsoft Office, Microsoft 365, Word, Excel ו-PowerPoint הם סימנים רשומים או סימני מסחר של Microsoft Corporation בארצות הברית ובמדינות אחרות. LibreOffice הוא סימן רשום או סימן מסחר של The Document Foundation, ו-ONLYOFFICE הוא של Ascensio System SIA. כל שמות החברות והמוצרים האחרים הם סימנים רשומים או סימני מסחר של בעליהם. ibisOffice אינה קשורה לאף אחת מהחברות האלה, ואינה מאושרת על ידיהן או בחסותן.

השם והלוגו של ibisOffice הם סימני מסחר של ibis inc. לאופן השימוש בהם, ראו [TRADEMARK.md](TRADEMARK.md) (באנגלית בלבד). כל דבר המבוסס על ibisOffice חייב להציג את הכיתוב „Powered by ibisOffice“.

---

© ibis inc.

</div>
