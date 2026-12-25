# Office's theme fonts (Theme Fonts)

The 4 files `*.xml` here are Microsoft Office's theme fonts, copied without a change from an install of Microsoft 365 desktop
(Word, Excel and PowerPoint version 16.0, build 16.0.20625.20262, 64 bit, Click-to-Run), folder
`C:\Program Files\Microsoft Office\root\Document Themes 16\Theme Fonts\`, on 2026-12-23 (#491).

Each is one `a:fontScheme` (ECMA-376 Part 1, 20.1.4.1.18) with its heading (`a:majorFont`) and body (`a:minorFont`) fonts and the
face of each script (`a:font script="Hans"` and the others). ibisOffice reads them as they are (`crates/ibis-formats/src/theme_fonts.rs`);
no value is written into the Rust source. The presets of Theme Fonts take the face of the UI's East Asian script (Simplified and
Traditional Chinese, Korean) from the file of the preset:

| Preset | File |
|---|---|
| Office (Aptos), Calibri, Meiryo | Office 2013 - 2022.xml (Office has no file of Aptos or Meiryo; Word's Office theme gives the same faces) |
| Arial | Arial.xml |
| Times New Roman | Times New Roman-Arial.xml, its heading font for both (Office has no file of Times New Roman only) |
| Century Gothic | Century Gothic.xml |

The files: Arial.xml, Century Gothic.xml, Office 2013 - 2022.xml, Times New Roman-Arial.xml.

They are Microsoft's: the user allowed bundling the values and names of Office's theme fonts as the colour schemes are (2026-12-23,
#491; AGENTS.md, "依存のライセンス"). Nothing else of Office's themes (effects, the .thmx files) is in this folder.
