# Office's colour schemes (Theme Colors)

The 23 files `*.xml` here are Microsoft Office's colour schemes, copied without a change from an install of Microsoft 365 desktop
(Word, Excel and PowerPoint version 16.0, build 16.0.20625.20142, 64 bit, Click-to-Run), folder
`C:\Program Files\Microsoft Office\root\Document Themes 16\Theme Colors\`, on 2026-12-05 (#290).

Each is one `a:clrScheme` (ECMA-376 Part 1, 20.1.6.2) with Office's name of the scheme in `name` and its 12 colours. ibisOffice
reads them as they are (`crates/ibis-formats/src/theme_colors.rs`); no value is written into the Rust source. They are the
"Colors" list of Office's Design (Page Layout) tab, after "Office", which has no file: its colours are those of a new document of
the same Office (`THEME_365_COLOURS` in `crates/ibis-formats/src/new_file.rs`).

The files: Aspect.xml, Blue Green.xml, Blue II.xml, Blue Warm.xml, Blue.xml, Grayscale.xml, Green Yellow.xml, Green.xml,
Marquee.xml, Median.xml, Office 2007 - 2010.xml, Office 2013 - 2022.xml, Orange Red.xml, Orange.xml, Paper.xml, Red Orange.xml,
Red Violet.xml, Red.xml, Slipstream.xml, Violet II.xml, Violet.xml, Yellow Orange.xml, Yellow.xml.

They are Microsoft's: the user allowed bundling exactly these values and names (2026-12-05, #290, board d-290-theme-colors-source A;
AGENTS.md, "依存のライセンス"). Nothing else of Office's themes (fonts, effects, the .thmx files) is in this folder.
