# Changelog

All notable changes to ibisOffice are recorded in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.8.14] - 2026-12-25

The large changes of this version:

- **Experimental: VBA macros of workbooks** can run on Windows, macOS and Linux, once you enable them, with a recorder, an editor and a step debugger. Many operations are not supported yet, and results can differ from Microsoft Excel's: try macros on a copy of an important workbook (#252).
- **Workbooks are safer to change and save**: formulas, charts, tables and pivot tables follow rows, columns, cells and sheets that are inserted, deleted, moved or sorted, and many files that Microsoft Excel could not open afterwards are right now.
- **What you change in text boxes and shapes is saved** in documents and sheets, and what you delete is no longer left inside the saved file.
- **Documents are laid out closer to Microsoft Word** (#400, #164), and Ichitaro documents (.jtd) much closer to Ichitaro.
- **Markdown source beside the preview**: both sides can be edited, and Obsidian callouts are read and saved (#286).
- **100 % zoom is the size of Microsoft Office's** on Windows, Linux and the Web (#431), and zooming keeps your place (#470).
- **Your region and language**: currency, decimal and thousands separators follow the region (#467, #477), and Chinese and Korean text has its own typefaces (#491).
- **Marp decks** have more layouts, charts, motion and equations (#394).

### Added

#### All apps

- Theme Fonts: in the Chinese and Korean user interface the presets give the typefaces that Microsoft Office's own theme fonts name for that language (#491).
- Digital signatures: the time stamp (RFC 3161) of a signed file is checked and reported, and on Linux the system's certificates decide whether a signer is trusted (#232).
- DICOM: the dialog loads a profile from a JSON file (#246).
- Settings > General > "Window size at startup": the start window can also open at the size it was closed at (#424).
- Help > About lists the licenses of the typefaces and dictionaries that were downloaded (#257), and has a link to the privacy policy.

#### Documents (.docx)

- Double-click between two pages in the print layout to hide or show the white space between them, as in Microsoft Word (#468).
- Dark Mode (Page) has a setting: off, follow the appearance of the device, or always. The View menu changes it for one document (#471).
- Markdown and Marp files: View > Show Markdown Source shows the Markdown source on the left and the preview on the right, and either can be edited.
- Markdown: Obsidian callouts (`> [!note]`, foldable with `+` and `-`) are read and saved, and a document can define kinds of blocks of its own at its top (#286).
- Markdown: SVG code blocks are drawn as pictures, and the diagram blocks of Marp decks are drawn in documents too (#394).
- Export a document as HL7 FHIR (JSON), from File > Export (#246).
- Ichitaro documents (.jtd) show their footnotes, vector drawings, columns in a paragraph, shading, underline styles and the colours of table rules.
- Drawing canvases show and save every shape, picture and group in them. Before, only the first picture or group was shown.
- Paragraph numbers of the form 001, 002, … are shown and saved.

#### Spreadsheets (.xlsx)

- Experimental: VBA macros of a workbook can run in ibisOffice on Windows, macOS and Linux. Many operations are not supported yet, and results can differ from Microsoft Excel's. A macro stops with error 1004 when it changes, hides or shows a hidden sheet, inserts or deletes part of a row or column, sorts, replaces or fills cells that contain formulas, sets an array formula, or changes tables, charts, shapes, AutoFilter, PivotTables, page setup or threaded comments; the changes of that run are not applied, unless the macro handles the error itself (`On Error`). The sheet shown on the screen does not change when a macro activates another one. Try macros on a copy of an important workbook. Opening a workbook runs none; they run after you press Enable Macros on the warning bar. The View menu has Macros…, Record Macro and a Visual Basic Editor with a step debugger, and macros are saved in .xlsm files. A macro cannot start other programs. It reads and writes files only in the folder of its workbook, but can read text files such as .csv from any folder with `Workbooks.Open`; it cannot open other workbooks yet. The Web version, phones and tablets, documents and presentations run no macros (#252; thanks to Yuusuke9228).
- Experimental, Windows: VBScript and other programs that call COM by name (`IDispatch`) can make, open, change and save workbooks, as `ibisOffice.Application`. The usual way of writing it in PowerShell (`$app.Workbooks`) does not work yet. Run `bin\ibis-office-com.exe --register` once first (#252).
- Find and Replace: Ctrl+J puts a line break in the search and replace fields, to find and replace breaks inside cells, as in Microsoft Excel (#458).
- Data > Get Data gives the codes of a Japanese medical receipt (RECEIPTC.UKE) their names from a master in CSV or TSV, and Review > Check Medical Data Quality… finds dates written in Japanese eras and names written with variant characters (#246).

#### Presentations (.pptx)

- Paste Special > Picture puts cells copied from a spreadsheet on the slide as a sharp vector picture; the normal paste still makes a table (#480).
- Marp decks (#394): matrix, layers, funnel and vertical layouts; Before/After, steps and SWOT found by their headings; a veil over a background picture so that the text can be read; bullets that appear one by one and morph; native charts from a data block or a table; column widths of tables by their text; and equations between `$` and `$$` that can be edited and are written back as TeX.

#### Web version

- A page that embeds ibisOffice can run its commands: list and run commands, make and open files, read and write ranges, insert charts, pictures and slides, and export.

#### Android

- PDF is made inside the app, and About shows the licenses of the bundled parts.

### Changed

#### All apps

- File tabs shrink to their icons when many files are open, as in Chrome, and scroll only when even the icons have no room.
- A narrow window on the desktop keeps the menu bar and the toolbar at the top; phones have them at the bottom as before. When there is no room, the status bar puts away the zoom slider first, then - and + (#459).
- Drawing and copying shapes with the keys follows Microsoft Office on all three screens: Shift keeps a line level, upright or at 45 degrees and a new shape square, an end of a line can be dragged past the other end, and Ctrl (Option on a Mac) while dragging makes a copy and shows where it goes (#478).
- The list of files to recover has the newest at the top, with the time in your time zone.
- The ? button of the start window is gone until there is a help to open.
- A file set to Always Open Read-Only opens with a bar that says so, and cannot be edited until you press Edit (the Web version too, #460).
- Windows, Linux and the Web: 100 % zoom is 96 pixels to an inch, as in Microsoft Office (#431).
- Zooming no longer moves the caret, and keeps the place you are working at in view (#470).
- Windows, macOS and Linux: pictures on the internet in a mail or in Markdown are read without a proxy. On a network that is reached only through one, they are not shown.

#### Documents (.docx)

- The commands for styles in the toolbar's style list are together under Style Menu at its top.
- With several ranges selected, typed text, Enter and Backspace act on the range selected last, as in Microsoft Word. Delete, Cut and Paste act on all of them.
- An index is no longer built again each time a document opens: one corrected by hand stays as it was saved. Update it to build it again; an update also takes the entries in text boxes, footnotes and endnotes, and leaves a locked index alone.
- PDF export from the command line (`--export pdf`) leaves out comments and the marks of tracked changes; `--print-markup` puts them in (#400).
- Ctrl+Shift+= is superscript, as in Microsoft Word.
- The button and the menu command that open the file in Microsoft Word open it in Ichitaro, and say so, while an Ichitaro document is open.

#### Spreadsheets (.xlsx)

- A new workbook in Japanese starts in 11 pt, with rows of 18.75 pt and columns of 72 pixels, as in Microsoft Excel. It was 12 pt. Files you open keep their look.
- Data > Sort… opens the sort pane, and the commands that sort at once say so in their names. It sorted in ascending order without a question. The pane is also in View > Sidebar.
- A sort takes the rows and the heading that Microsoft Excel takes, asks when only part of a table is selected, and says why when it cannot sort.
- Currency formats follow your region, not always the yen: the toolbar, the format pane, pivot tables, `DOLLAR` and the built-in formats of a file (#477).
- Numbers in cells, the status bar and chart labels have the decimal and thousands separators of your region, Indian grouping too. The saved file is the same everywhere (#467).
- Regular expressions in `REGEXTEST`, `REGEXEXTRACT`, `REGEXREPLACE`, `XLOOKUP` and `XMATCH` are read as Microsoft Excel reads them, with recursion, conditions and backtracking verbs; the last two tell capital and small letters apart (#494).
- The filter pane has no OK and Cancel while live update is on; Enter, Esc or a click outside closes it.
- Undo and Redo while you type in a cell step through what was typed, as in Microsoft Excel. They undid the last change of the sheet.

#### Android, iPhone and iPad

- Android: the app targets Android 16 (SDK 36).
- Android: the AI Assistant, the download of typefaces and verifiable credentials are not in the app for now.
- Android: the clock and the battery stay in sight; only a slide show takes the whole screen.
- The apps no longer look for a newer version themselves.

### Fixed

- All apps: a change of the settings, the recent files or another list the app keeps is no longer lost when another program holds the file for a moment.
- All apps: files with a chart whose categories have several levels can be saved after an edit.
- All apps: a picture cut to an ellipse, a rounded rectangle or a freeform shape keeps its shape when it is pasted or duplicated and saved. With a rounded video style, Microsoft PowerPoint and Microsoft Excel could not open the file.
- All apps: the text of a password or key field is not given to an input method that asks for it.
- All apps: the report of a digital signature names the certificate that made the signature, also when the file holds several (#232).
- All apps: back in ibisOffice with Alt+Tab, the menu bar is no longer lit, and the keys go to the document (#466).
- All apps: a button that lies over a hidden scrollbar can be pressed.
- All apps: with the touch setting, the window's own buttons stay inside a narrow window.
- All apps: an update that cannot write to the app's folder says that the permission is missing, and a check for updates that fails leaves its reason in `updater.log` (#501).
- All apps: the check of where a picture in a mail or in Markdown is read from is stricter.
- All apps: the menu search shows a command once, with its name first.
- All apps: pictures, slides, sheets, charts, comments and footnotes you delete are taken out of the saved file. They stayed inside it, where other programs could read them.
- All apps: saving while a file changed by another program is being read again no longer writes the old contents over the new ones.
- All apps: Chinese and Korean files and user interfaces use the theme's typeface for their language, not Yu Gothic, and Customize Fonts opens the dialog for fonts (#491).
- All apps: freeform shapes keep their form, yellow handles and connection points when they are pasted into another file.
- All apps: a copied picture with transparency is put on the clipboard with its transparency, not on a white background (#493).
- All apps: pictures wider or higher than 16384 pixels are shown, made smaller. Before, they were refused.
- All apps: photos from phones go in turned the right way, however they are inserted.
- All apps: files that use UTF-16 or less common ways of writing XML inside open with all their settings (#499).
- All apps: when an exported file could not be handed to you, a message says so.
- Web: pictures no longer go missing from an exported PDF or a print.
- All apps: phones held sideways: what you are typing can be seen while the keyboard is up.
- All apps: labels of a chart's category axis stay level, turn or are thinned out by their real width.
- .docx: many places are laid out closer to Microsoft Word (#400): floating tables, tables with widths in percent or automatic widths, rows that cross the end of a page, footnotes, tabs, list numbers, headers and footers with shapes, documents without styles, and the line height of symbol and East Asian typefaces.
- .docx: justified lines break where Microsoft Word breaks them more often: between Latin letters and Japanese, at punctuation, and with spaces at a line's end (#164).
- .docx: tables made by scripts such as python-docx have the widths Microsoft Word gives them (#451).
- .docx: text in the automatic colour is light on a dark page colour, as in Microsoft Word (#473).
- .docx: Arabic and Hebrew: letters no longer overlap in a word with more than one format, and Arabic ligatures are drawn. The letters of equations are in Cambria Math (#461).
- .docx: 40 more LaTeX commands are read in equations, an unknown one is kept as it was written, and the limits of large operators such as ∬ and ∮ no longer overlap the sign (#403).
- .docx: indents measured in characters, and spacing measured in lines, are read as Microsoft Word reads them.
- .docx: alignment, line spacing, spacing before and after, indents, bullets and numbers changed in a text box or a shape are saved. Before, they were gone when the file was opened again.
- .docx: with the caret in a text box, changing the alignment changes the caret's paragraph, not every paragraph of the box.
- .docx: right-to-left paragraphs in text boxes are shown at the right side, and stay right to left when saved.
- .docx: pictures, links and tracked changes in a text box are kept when its text is changed, and pictures in it keep their size when its fill or line is changed.
- .docx: shapes and text boxes that stand in a line of text can be copied and cut.
- .docx: text typed in a shape that had none can be read on a light fill. Before, it was always white.
- .docx: SmartArt keeps its typefaces when its text is changed, and stays in the line of text when its fill or text is changed.
- .docx: shapes of old documents (VML): a changed fill is saved, text can be put in an empty shape, and a changed group is no longer written twice.
- .docx: documents that Microsoft Word could not open after they were saved: with a shape or picture whose position is in percent; with a cropped picture; with a link, a comment or a picture put in a plain-text content control; and Strict Open XML files with text added to a shape.
- .docx: documents that could not be saved: after formatting a paragraph with fields or line breaks among its tracked changes, after sorting the rows of a table, and after adding a watermark to a document without a header.
- .docx: Undo brings back what was selected before the edit, and Redo puts the caret after what it brings back. Before, letters typed next could go into the middle of a word.
- .docx: Replace All also replaces the text in text boxes and shapes, and Find and Replace passes over text deleted as a tracked change.
- .docx: text beside fields and content controls stays on its side when it is replaced or pasted over, and a link can be put over them.
- .docx: characters of symbol typefaces such as Wingdings stay symbols when their paragraph is formatted.
- .docx: a title, author or company shown on a cover page and the same document property change together. Before, Microsoft Word showed the old text.
- .docx: when a change cannot be saved, the message is in the language of the user interface (the reason in it is still in Japanese).
- .odt: automatic text colour and the content status are kept, and what the format has no place for is said when you save.
- .docx: large documents respond to touch while they open on phones and tablets.
- .docx: shapes, pictures and groups deleted while changes are tracked are recorded as deletions and shown as such. Before, they were removed.
- .docx: text another person inserted is marked as deleted when you delete it, not removed, and fields and content controls in a deleted range are marked too.
- .docx: text that was inserted and then deleted no longer goes wrong when its paragraph is edited or all changes are rejected.
- .docx: Accept All and Reject All also reach headers, footers, footnotes and endnotes.
- .jtd: Ichitaro documents are laid out much closer to Ichitaro: lines, pages, character spacing and page styles. Their tables, rules, frames and text boxes stand where Ichitaro puts them.
- .jtd: a damaged or crafted Ichitaro file whose grouped figures refer to the same part over and over no longer keeps ibisOffice reading without end.
- .xlsx: files Microsoft Excel could not open: after the last sheet was deleted, after a heading of a table was typed over, after rows or sheets changed in a workbook whose lists, conditional formats or sparklines look at another sheet, and with ranges that name the sheet on both sides (`Data!A2:Data!A9`).
- .xlsx: workbooks that could not be saved: after a sheet was added, another edited and then hidden, and after the transparency, colour or an effect of a picture was changed.
- .xlsx: what you change in shapes, text boxes, pictures and groups of a sheet is saved, or you are told what cannot be. Some changes were lost without a word.
- .xlsx: names of sheets with spaces are kept in defined names, print areas and print titles; the name became `#REF!` when the file was opened again.
- .xlsx: text you replaced or deleted is taken out of the saved file. It stayed inside it, where other programs could read it.
- .xlsx: an .xls file keeps its paper size, scale and orientation when saved (#464).
- .xlsx: saving a large workbook after a row is inserted is much faster: a file of 30 MB takes 17 seconds; before, it had not finished after 85.
- .xlsx: `=SUM($A$1:$A1)` keeps each `$` as typed. It became `=SUM($A$1)`, and running totals filled down from it were wrong; the same happened when rows or columns were inserted or deleted.
- .xlsx: formulas that see cells through a table, a whole column, a name, `OFFSET` or `INDIRECT` are calculated again when rows, columns, cells or sheets are inserted, deleted, moved or sorted. Before, they could keep their old value, in the saved file too.
- .xlsx: a sort and Remove Duplicates leave references to other sheets as they are, as in Microsoft Excel. Before, they moved with the row and read another cell.
- .xlsx: formulas pasted transposed have the references Microsoft Excel gives them.
- .xlsx: a defined name whose reference has no `$` is read from the cell that uses it, in formulas, conditional formats and data validation. Before, it was the same cell everywhere.
- .xlsx: references to sheets with `'` or `!` in their names follow rows and columns that are inserted or deleted, and a range over several sheets (`Sheet1:Sheet3!A1`) shrinks when its first or last sheet is deleted, not `#REF!`.
- .xlsx: formulas such as `=SUM(A1:A3*2)` are saved so that Microsoft Excel does not show an `@` in them.
- .xlsx: formulas on hidden sheets are calculated when the cells they read change, and saved with their new values.
- .xlsx: a heading of a table that is typed or pasted over renames its column, and the formulas that name the column follow.
- .xlsx: a list of allowed values taken from a name or another sheet no longer marks right values as errors.
- .xlsx: a sheet that is hidden and shown again keeps its drawings, charts and pictures. A sheet hidden in the file shows them too, and nothing is lost when you add to it.
- .xlsx: a chart that was just added, copied or given another range is saved with the cells it reads now, after rows, columns, cells or sheet names changed. A chart's range that names the sheet on both sides is read.
- .xlsx: a pivot table's source follows its sheet's name and the rows, columns and cells that are inserted, deleted or moved.
- .xlsx: a filter saved over its heading row alone works on the rows below it, as in Microsoft Excel.
- .xlsx: the advanced filter copies values to another place, not formulas.
- .xlsx: a click on the line of an outline group closes that group (#469).
- .xlsx: workbooks with many cells that share a list of allowed values are read faster.
- .xlsx: gridlines are printed only when the workbook asks for it; some files got lines in the PDF that the sheet does not show (#464).
- .xlsx: borders of hidden rows and columns are no longer printed over the cells beside them (#429).
- .xlsx: turned text in a row too low for it stands closer to where Microsoft Excel puts it, its cell's borders and fill slant with it, and in most cases the print has as many pages as in Microsoft Excel (#498).
- .xlsx: text in a typeface the PC does not have, East Asian and Arabic too, and box-drawing characters are drawn as Microsoft Excel draws them (#400, #461).
- .xlsx: the lines of a cell stand where Microsoft Excel puts them with more typefaces on macOS, BIZ UDP Mincho and UD Digital Kyokasho among them (#305).
- .xlsx: the two round handles of a selection stay at its corners at every zoom (#484).
- .ods: defined names keep the `$` of their references; `$A$1` came back as `A1`. References joined by a comma are kept in names and formulas, and those Microsoft Excel saved are read.
- .ods: names of whole columns and rows in an .ods saved by Microsoft Excel are read as whole. Before, a name ended at the last row in use.
- .pptx: zooming a presentation with many large pictures no longer ends the app (#465).
- .pptx: embedded videos play smoothly without the mouse being moved (#497).
- .pptx: view-only windows show no guides, gridlines or prompts of empty placeholders, and a link under a guide can be clicked (#481).
- .pptx: a substitute typeface set in Replace Fonts is drawn at once on the slide, in the slide list and in the slide show. Before, it showed only after the file was opened again.
- .pptx: a presentation can be saved after the theme colors or the layout of a slide with a newly added chart is changed.
- .pptx: every slide master in the file is listed with its layouts, in the file's order. Before, masters that no slide uses were missing from the list.
- .pptx: text typed for the first time into a shape made without a text body can be saved.
- .pptx: Arabic ligatures are drawn as in Microsoft PowerPoint, and the outline of a picture follows the shape it is cut to (#461).
- .pptx: the Slide Show menu shows the keys of From Beginning, From Current Slide and Presenter View of each system.
- .pptx: Linux: in a slide show, Ctrl+P is the pen and Ctrl+S shows all the slides. Before, they printed and saved.
- .pptx: Marp: columns have the same margin on both sides (#404).
- MCP: the tools for sheets refuse on a protected sheet what Microsoft Excel refuses there, change nothing, and name the permission that is missing (`sheet_protected`).
- MCP: replacing text in a document gives the new text the look of what it replaces, and text in a link stays in the link.
- MCP: turning a chart in a document is refused, as Microsoft Word cannot turn one, instead of being answered as done.
- MCP: the description of `xlsx_sort_range` says what happens to formulas that point into the sorted range: they stay as written, as in Microsoft Excel.
- MCP: a Marp slide replaced by its Markdown no longer counts as an edit that is lost when the deck is saved as .md (#404).
- Windows: `--export` and `--check` end without waiting for the graphics driver.
- Web: when a picture cannot be read for a PDF or a print, the result says how many are missing.
- Phones and tablets: what you edited is kept when the system ends the app in the background, and offered at the next start; a cell that is still being typed in goes on as it was.
- Phones and tablets: a save that the original file did not take is reported, and its content is kept.
- Phones and tablets: tall dialogs stay below the clock and above the keyboard, so that their close button can be pressed.
- Phones and tablets: a slide show is black to the edges, a tap in it does not open the keyboard, and Back ends only the slide show.
- Phones and tablets: commands for several windows are not shown, and no second window is opened.
- Phones and tablets: a sheet pulled sideways past its edge springs back as fast as up and down.
- Phones and tablets: a finger on a submenu no longer presses the line of the menu behind it.
- Android: a file opened from another app while ibisOffice runs is opened.
- Android: the app no longer ends after many different commands are used in one run.
- Android: Ctrl+Z and Ctrl+Y of a hardware keyboard work, and the first letter typed right after the start is not lost.
- Linux: X11 with Fcitx5: the text being composed (Vietnamese, Japanese and others) is shown in the document, not in a window of its own (#349).
- Linux: X11: the display scale of the desktop's settings is followed (#472).
- Linux: Wayland: reconversion of selected text works, and no composed text is lost (#182). 0.8.9 announced this, but the published versions did not have it.
- macOS: in full screen the title row and the compact toolbar start at the left edge while the window's buttons are hidden (#490).
- macOS: macOS 26 no longer puts the app icon inside a grey square.
- macOS: Quick Look opens its window at the size of the page, and the preview of a table says how many lines it shows.

## [0.8.13] - 2026-12-18

The large changes of this version:

- **Files open in tabs** in one window on the desktop. Drag a tab to reorder it, to move it to another window, or out to a window of its own; a setting opens every file in its own window as before. Phones, tablets and narrow windows have file tabs too.
- **Accessibility**: a pane on all three screens finds what is hard to read for people who use assistive technology (WCAG 2.1 AA, JIS X 8341-3) and fixes some of it with one click, and documents export as tagged PDF/UA-1 and PDF/A-2a (#417).
- **PDF redaction**: Tools > Redact removes text, pictures and drawings from the PDF itself and checks that nothing is left before the file is written (#405).
- **More files in**: mail (.eml), WordPerfect 6.x (#377), editable MathType equations (#403), and pictures dropped from the file manager onto a document, sheet, slide or drawing.
- **OpenDocument** files (.odt, .ods, .odp) are read and written much closer to Microsoft Office (#249).
- **Right-to-left text**: Arabic and Hebrew words are drawn in their right order on Windows too, with the caret and the selection where you see the letters; right-to-left tables and the direction of a cell are kept. Arabic ligatures are still to come.
- **Windows Explorer**: what made it stop responding when its preview pane showed a document through ibisOffice is fixed (#445).

### Added

#### All apps

- iOS: the dark appearance of the device is followed while the app runs.
- File tabs on the desktop: several files in one window, a list of the open files on Ctrl+Tab, and a right-click menu on a tab (close, copy the file name or path, rename). Settings > General chooses tabs or separate windows.
- File tabs on phones, tablets and windows narrower than 720 pixels.
- Accessibility pane: 19 checks of documents, sheets and slides (alternative text, headings, table headers, contrast and more), with a jump to the place and one-click fixes (#417).
- Export tagged, accessible PDF: PDF/UA-1 (`--export pdf-ua-1`) and PDF/A-2a together with PDF/UA-1 (`--export pdfa-2a`), with headings, lists, tables, alternative text and links in the structure tree (#417).
- PDF redaction (Tools > Redact): mark areas, or pick from a list of likely personal information. Text, pictures and vector drawings under the marks are removed, not covered; the result is checked before it is written, and an audit record (JSON, without the removed text) is written beside it. The original PDF is not changed (#405).
- Polish, the 20th language of the user interface, with its README (#437; thanks to pmrochen).
- Number fields show and take the decimal separator of your region, on the desktop, phones, tablets and the Web (#454).
- Pictures dropped from Explorer, Finder or another file manager go into a document, sheet, slide or drawing.
- Open mail files (.eml) as documents: sender, date, subject, text and pictures. Pictures on the internet are read only when you press the button for it. Explorer and Quick Look preview them.
- Open WordPerfect 6.x documents (.wpd, .wp6) as new editable documents, with their tables and WPG 2 pictures; what could not be carried over is said when the file opens. This is the first stage (#377).
- Map charts of Microsoft Office (countries of the world and the 47 prefectures of Japan) are drawn on all three screens.
- The Open dialogs of every screen and OS list the same formats under names, with "All supported" first.
- A window that was maximized opens maximized again (#353).
- AI Assistant: a setting for how many tool calls one turn may make, the same tools as the MCP server from the start of a conversation, and a copy button that says it has copied.

#### Documents (.docx)

- MathType equations are read as equations, edited, and written back as MathType objects (#403).
- Web layout shows the text as one continuous page without page breaks; drag its left or right edge to set the width. Markdown, mail and text files open in it.
- The display of tracked changes (All, Simple, No Markup, Original) and the chosen reviewers also apply to PDF export, printing and the Web version (#436).
- Tables that run from right to left: drawing, column resizing, selection, shading and saving (#355).
- Markdown: HTML tags in the text, alert and container blocks, `<kbd>`, BibTeX citations, Quarto cross references (#421), and pictures in a parent folder (`../`).
- Tab and Shift+Tab move between the fields of a form.
- Print: the page range and two-sided choices are buttons side by side.
- Fujitsu OASYS documents show their box-drawing characters (#375).

#### Spreadsheets (.xlsx)

- The full dictionary of variant characters (with IPA's MJ reduction map, CC BY-SA 2.1 JP) can be installed from Help > Setup; it is off by default and downloaded only when chosen, with its license texts. `IBIS.FIELDMATCH` uses it from the next calculation (#257).
- The text direction of a cell (left to right, right to left) is read, drawn and kept, in .xlsx, .xls, .xlsb and .ods.
- A chart inserted from empty cells is an empty chart, as in Microsoft Excel; choose its data afterwards.
- Print: the paper, margins and scaling choices are buttons side by side.
- Verifiable credentials also work in the Web version. Private keys are kept by the browser and cannot be read out.

#### Presentations (.pptx)

- Saving a Marp deck to its .md asks first when some edits cannot be written in Markdown (positions, sizes, alignment, colors, added shapes): it lists them by slide and offers to save as .pptx, to save to .md and lose them, or to cancel. AutoSave does not write such a deck and says so; MCP returns the edits that would be lost.
- Marp decks: diagrams (`arch`, `bench`, Graphviz `dot`, D2) drawn without any other program, layouts and brand files in YAML, a handout document from the `:::handout` blocks of the same source, and a deck from a folder of Markdown notes (#404).

#### Drawings (.vsdx)

- Pictures: insert from the menu or drop a file. They are kept in the .vsdx file and exported to PDF.

#### Command line and MCP

- MCP: 222 tools, 19 more than the 203 of 0.8.12. New: the layout of a slide (what runs off the slide or is hidden behind other shapes) and its picture (#390), replacing one slide of a Marp deck, slides from a folder and the handout (#404), the accessibility checks of documents, sheets and slides and the PDF/UA check (#417), PDF redaction (#405), tracked changes from two versions of a Markdown file and structured Markdown from a document (#420), and the cryptography inventory tools below (#428).
- Cryptography inventories for post-quantum migration: `--export tls-cbom`, `cbom-plan` and `cbom-check` turn TLS scan results into a CBOM, a plan workbook that carries your entries over, and a pass or fail against a YAML profile (#428).
- `--check pdf-ua` inspects a PDF for PDF/UA without a window and returns the result as an exit code and JSON (#417).
- `--export docx` makes the handout of a Marp deck (#404); `--markup-mode`, `--markup-reviewer` and `--markup-no-reviewers` choose the tracked changes of an export (#436); `--no-font-prompt` starts without the font setup dialog.

#### Web version

- Self-hosting: a script downloads the transition sounds and fonts with their licences, checks them, and writes lists with relative addresses (#425).

### Changed

- Files open in tabs by default on the desktop. Settings > General > Multiple files goes back to separate windows.
- New documents, sheets and presentations use the default typefaces and formats of the interface language, as Microsoft Office does: Calibri (drawn as Carlito where it is not installed) for most languages, and each language's own for Chinese and Korean. Japanese is unchanged (#434).
- Formatting marks are off by default except in Japanese, so the ¶ button hides every mark. A choice you made is kept (#438).
- A Markdown document is set in a sans-serif typeface, with more space between lines, paragraphs, tables and pictures.
- Panes close only by the × at their top right, and the OK, Cancel and Apply buttons of every dialog are in one row of the same order.
- Files of other formats keep their own name in the title, and saving asks in the same way for every format.
- Less work for the processor: a presentation that is only open or being typed in no longer keeps it busy (#392), a slide with WMF or EMF pictures comes up faster, and typing in long documents is lighter.
- Less memory for large pictures: CMYK JPEG, TIFF, BMP, WebP, and JPEG 2000, JPEG XL and JPEG-LS in DICOM are reduced while they are read (#369).

### Fixed

- .docx: seven built-in character styles of Microsoft Word (Strong, Emphasis, Subtle and Intense Emphasis, Subtle and Intense Reference, Book Title) are shown in your language in the style list.
- Web version: the archive includes every script the app loads.
- All apps: a picture in CMYK JPEG that is inserted, pasted or dropped has its right colours at once, not only after the file is opened again (#450).
- All apps: text in a typeface the PC does not have is drawn in one that is there, of the same width where there is one, and keeps its bold (#446). Where Microsoft Word chooses a substitute for a typeface, documents are measured and drawn with the same one.
- All apps: right-to-left text: letters inside a word were in the wrong order on Windows, the caret and the selection are now at the letters you see, and the size, bold and italic of complex scripts are used as Microsoft Word uses them.
- All apps: Alt+letter menu keys follow the translated names of menus, and no two items of a menu share one (#447). Menu items that fit are no longer cut with "…" (#448).
- All apps: captions of the picture tiles (Insert > Shapes, Insert > Chart) are whole, and shapes show in the dark appearance (#452).
- All apps: tables in dialogs show the whole text of a cut cell as a tooltip, and the headings of Solver fit in every language (#456).
- All apps: a number typed in a dialog's field is kept when you leave the field with Tab (#406); a click outside a field takes the keyboard off it; text being composed with an input method is completed when you move to another field or application.
- All apps: the recovery copy of an earlier crash is no longer written over when a document of the same name is opened.
- All apps: the keyboard stays in the comment field after a comment is sent.
- AI Assistant: errors from Gemini when it used tools, or web search together with tools.
- Windows: Explorer could stop responding while the preview pane showed a document, and a document opened from Explorer could stay behind other windows (#445).
- Windows: letters a typeface does not have (Thai, Hindi, Arabic, Hebrew and others) were drawn as other letters in bold or italic. Marks of Thai and Hindi can still overlap.
- Windows: the AltGr key types its letters (ą, ć, ś, @, €) in slides and shapes instead of running Ctrl+Alt commands (#455).
- Windows: the automatic update failed with "The requested operation requires elevation (os error 740)" (#433).
- Windows: a click or Space just after a video started played it from the beginning instead of pausing it.
- macOS: File > Print did nothing while the keyboard was in a field of a pane.
- macOS: a click of the trackpad no longer changes the window to its touch layout when Touch operation is automatic (#408).
- macOS: Quick Look previews files up to 256 MB, and shows Markdown and TSV as one page without page breaks. .markdown files list ibisOffice under "Open With".
- Linux: with `--background` the window stays behind and does not take the keyboard on X11.
- .docx: page layout is closer to Microsoft Word in many places: shapes and frames in headers and footers, floating tables, spacing and borders of tables and table styles, text boxes, footnote separators, tabs, lines kept together and the line height of several typefaces (#400).
- .docx: files in the Strict Open XML format are read with their right sizes, and their shapes are no longer filled with black (#400).
- .docx: a cross reference to the number of a clause shows the number. It became the text of the whole paragraph, and stayed so in the file when saved after F9.
- .docx: a comment added while saving a copy of a document keeps its place (#419).
- .docx: a picture copied or cut is pasted in the same document again.
- .docx: ruby over a word set in several typefaces was drawn several times; ruby of EPUB and Markdown files no longer overlaps its text.
- .docx: new manuscript paper has Microsoft Word's bands between its lines (#326).
- .docx: links inside text boxes work in an exported PDF, also those to bookmarks (#227).
- .docx: the arrow of a Markdown vector is centred over its letter, and `\overrightarrow`, `\pmod`, `\ell` and limits under a function are set as Microsoft Word sets them (#398, #399).
- .docx: a new text box is one line high, as in Microsoft Word.
- .docx: EPUB books with many chapters open much faster (#376).
- .xlsx: right click works on several selected rows or columns that are apart: the command goes to all of them, and all their headings are highlighted (#430).
- .xlsx: the tab of the current sheet always comes into view, whichever way you change the sheet (#440).
- .xlsx: frozen panes follow rows and columns inserted or deleted in them (#442), and a drag that starts in frozen rows scrolls back as in Microsoft Excel (#441).
- .xlsx: pictures and shapes follow "Move and size with cells" when rows or columns are resized, hidden, filtered, inserted or deleted (#439).
- .xlsx: shapes are placed and sized by their cells as Microsoft Excel does at every zoom, and a copied shape is pasted where Microsoft Excel puts it.
- .xlsx: the Japanese title of a bar chart's vertical axis no longer overlaps itself (#426).
- .xlsx: formatted text in Microsoft Excel 95 files (.xls) is no longer lost, and their typefaces' character sets are used (#423).
- .xlsx: lines break where Microsoft Excel breaks them on screen and paper in more cases, turned text is placed closer to it at more angles (#189), and Latin letters stand upright in stacked vertical cells.
- .xlsx: changing sheets and zooming are fast again in sheets with fixed-pitch Japanese typefaces (slower in 0.8.12).
- .xlsx: selecting with Shift+arrow from a row's heading no longer scrolls sideways; the place is kept when a file changed by another program is read again; Enter in the name box or a sheet's name no longer moves the selection down a row.
- .xlsx: a limited grid ends at its last row and column for borders, headings and text too (#273).
- .xlsx: verifiable credentials: the validity dates, document type and every digest of an mdoc are checked when it is verified, and malformed SD-JWTs are refused with the reason (#444). The random values of an issued mdoc now come from the cryptographic random number generator of the OS or the browser, which settles the known issue of 0.8.12.
- .pptx: empty placeholders show their prompts in the language of the interface (#453).
- .pptx: a half-transparent gradient of a background or a table cell was painted twice and came out too dark.
- .pptx: slides with SVG, EMF or edited pictures no longer flicker when you change slides, and automatic slide timings follow Microsoft PowerPoint's.
- .pptx: where two cells of a table share an edge, the line Microsoft PowerPoint shows is drawn.
- .pptx: changing a line spacing between points and a multiple starts from the usual value of the new unit.
- .ods: charts of saved files appear in Microsoft Excel, and whole-column formats and very many merged cells are saved. .odt: mirrored shapes and tracked deletions of paragraphs are kept. .odp: charts, tables, pictures and tab stops are read as Microsoft PowerPoint reads them. The start angle of a pie chart may still differ in Microsoft Excel (#249).
- Web: Enter in the font size box could delete the selected text.
- Web: an exported PDF holds Chinese and Korean letters, emoji and symbols that were left blank, and the text inside SVG diagrams.
- Web: in a browser on a Mac, Command+A, C, X, V and Z work in the text fields of dialogs and panes.

## [0.8.12] - 2026-12-12

The large changes of this version:

- **More files in and out**: reflowable EPUB 3 opens as an editable document (#376), Fujitsu OASYS documents open read-only (#375), a Marp deck opens as a presentation (#404), and documents, sheets and slides export as PDF/A-2b and PDF/A-3b (#378).
- **Tracked changes in Microsoft Word's detail**: inserted and deleted table rows and tables, inserted paragraph marks, and changes of paragraph, table and page formatting are recorded, shown, accepted and rejected (#393, #396). Comments print beside the page as Microsoft Word's markup pane does (#400).
- **Ruby (phonetic guide) dialog** rebuilt around Microsoft Word's: offset, split and join, a live preview and an Apply button (#380).
- **Large workbooks open faster in the browser**: the first sheet is drawn first and the others are read in steps (#418); Firefox draws with WebGL2 and the Web version no longer keeps frames' GPU memory (#401).
- **The AI Assistant and MCP** reach more: web search through the service's own tools, files by full path after you allow them, attached files, and MCP tools grown from 181 to 203, found by categories.
- **Closer to Microsoft Excel for Windows when printing** rows, turned text and furigana (#189, #305, #364, #407, #104), and to Microsoft Word in Korean, vertical and mixed Japanese and Latin lines (#297, #66, #164, #188, #192).

### Added

#### All apps

- Open reflowable EPUB 3 books as a new editable document, with their pictures (WebP included) (#376).
- Open Fujitsu OASYS documents (.oas, .oa2) read-only, from every way in, including the recent list (#375).
- Export PDF/A-2b and PDF/A-3b (`--export pdfa-2b`, `--export pdfa-3b`, and the MCP `app_export_document` tool) with the document's properties in the XMP data and, for PDF/A-3b, the source file embedded; a PDF that cannot be written is never left half-written (#378).
- AI Assistant: it may use the service's own web search and page reading (Settings > AI), files given by a full path outside the window's folder are allowed or denied by you, files can be attached to a message by drop or button, the length sent is a setting, and text in the panel can be selected and copied.
- A selected shape, group, picture or chart is selected and moved as one object on all three screens: front and back commands act on the whole selection, a group shows one frame, the move cursor appears over a frame, and a click puts the text box Microsoft Office puts (#366, #367).
- Copy, cut and paste of charts, groups, a slide's pictures and tables, and shapes between documents, sheets and slides, keeping the theme of the file pasted into (#367).
- Settings > File associations lists EPUB and OASYS; on macOS a button opens the Quick Look extensions in System Settings, and the Dock icon's menu lists the open windows.
- macOS: Emacs keys (Ctrl+A, E, F, B, N, P, K) in text fields.
- Windows: the Alt-then-letter menu keys work as in Windows applications.
- A picture can be taken from the photo library on a phone or tablet.
- Medical Image (DICOM) dialog: several blacked-out areas are selected with Ctrl+click (Command+click on macOS) and removed from the right-click menu; the table of areas is gone (#246).
- Windows: the Open dialog can show all files (`*.*`), for a file whose name has another extension.
- Saves and exports run on another thread with a progress box; the window stays responsive.
- The filter panel and the formatting panes update the sheet or document live, and the filter's OK works the filter out again from the cells as they are now.

#### Documents (.docx)

- Ruby dialog: the offset of the ruby from the base (the document's own value when it has one), a preview in which a red line shows where a split would fall, split and join with the menu or long press, copy and paste of rubies as text, and an Apply button that writes without closing (#380).
- Borders and shading pane for tables and paragraphs, with line styles and Microsoft Word's automatic and theme colours kept in the file (also the line between paragraphs with the same borders).
- Tables made by the MCP tools and AI follow Microsoft Word's rules for new rows, columns, borders and widths; `docx_set_table_borders` and `pptx_set_table_borders`, and row and column tools for presentations, are new.
- An embedded OLE object (an equation made by MathType, an Excel worksheet) is drawn by its preview picture and kept as it was on save (#402).
- Markdown: accents and the extra LaTeX commands, functions, `\mod`, angle brackets and arrows of Microsoft Word's equation input are understood (#397, #398, #399); a Markdown document is left-aligned, headings get GitHub's ids that links go to, and `<a name>` anchors are kept.
- Word count: one rule for the status bar and the dialog, as Microsoft Word 365 counts words, selections, list numbers and paragraph marks (#295).
- A text's reflection in WordArt and text effects fades as Microsoft Office draws it (#309).
- Saving as .odt keeps more of a document: run formatting, paragraph and table settings, document settings, tracked changes, comments, formulas as MathML, table styles, picture looks, picture bullets, watermarks and manuscript paper; the notice before saving names only what is really left out.
- Tab in the text of a shape or a text box types a tab, as Microsoft Word does.

#### Spreadsheets (.xlsx)

- Page setup shows all six margins (header and footer too) in the ruler's unit (#406).
- A call with the implicit intersection operator, such as `=(@SUM)(1,2)`, is accepted as Microsoft Excel takes it (#395).
- The number buttons (percent, comma, currency, decimals) on numbers held as text set the format only and keep the text, as Microsoft Excel does.
- A selection's touch knob also appears at the top left corner.
- Verifiable credentials (desktop): a pane makes and keeps keys, and issues, presents, checks and imports credentials (SD-JWT VC, mdoc; PID and mDL templates) with a sheet's cells.

#### Presentations (.pptx)

- A Marp deck (`marp: true` in the front matter) opens as a presentation and can be saved or exported as .pptx, in the browser too (#404).
- Animation effects by letter play as Microsoft PowerPoint plays them: the letters' own boxes, colours that hold only when set to, text-colour effects and font-size scaling (#89).
- Notes can be added to a presentation that has no notes master.

#### Drawings (.vsdx)

- The drawing screen has its own File, Edit, Window and Help menus, takes the keyboard, and opens at the zoom it draws at (#292).

#### Web version

- Large workbooks open the sheet they show first, then read the others in steps; a formula whose sheets are not read yet shows "Calculating..." (#418).

#### Command line and MCP

- MCP: 203 tools, 22 more than the 181 of 0.8.11: table rows, columns and borders, hyperlinks and picture properties of presentations; shapes, fills, lines and picture properties of sheets; table borders and the list of hyperlinks of documents; the text of a PDF; and the files of a folder.
- MCP: tools are found by 10 categories (`app_list_tool_categories`, `app_list_category_tools`; `ibisOffice --mcp --tool-categories` lists only these two); `app_add_document` makes a new .docx, .xlsx, .pptx or .vsdx; `resultType` is in results for clients that need it (#371); transparency tools for every screen (#365).
- A sheet exported as PNG or PDF in black and white is all black and white (number formats' and conditional formats' colours, rich text) (#372).

### Changed

- Symbols are stripped from the distributed macOS and Windows binaries (#357). The macOS download is larger than 0.8.11 (128 MB, was 70 MB): it now holds the Quick Look extensions and the library they share.
- The Flatpak build may use the network, so the update check, the font download and AI work (#391).
- Undo history is kept within a fixed memory budget per document, oldest steps first (#350).
- Switching the line-breaking rule (禁則処理) lays the text out again at once (#388).
- The font box shows the typeface of each character's slot (Latin letters and ideographs separately), on all screens, and a typeface's name follows its font file's names by language (#387).
- Vertical writing from the menu turns the page of any document, as Microsoft Word does, and the manuscript paper page keeps its squares (#383).
- A bullet of a symbol typeface is drawn in it only where the typeface has the glyph, otherwise as the character it stands for (#385).
- On touch screens a dialog is placed again when the window resizes, tabs that scroll show a horizontal bar, and a tap with a dialog over the page is not a tap on the text under it.

### Fixed

- All apps: a window keeps its size and place however it is closed, with its close button too, and the next window opens on the display the last one was on; when that display is not there, it opens inside the screen of another (#424).
- All apps: a new document's window opens at the size of the last one, a little away from it (#353).
- All apps: a ZIP whose lengths or places point outside the file, or whose entries overlap, is refused when opened (#374); a DICOM image's pixel count is limited before decoding (#369); the window no longer changes to a touch layout when the Mac trackpad is clicked (#382).
- All apps: PDFs that draw Japanese, Chinese or Korean in fonts they do not embed use a Mincho or Gothic font of the PC, with the variation-sequence kanji (#362); a control character in a PDF no longer copies as U+0000 (#363).
- All apps: a theme colour on shapes follows the colour scheme on every screen, and the pane's colour fields follow a scheme change and Undo (#389).
- All apps: Korean text is set an em apart as Microsoft Office does, with Malgun Gothic's own line height, and Microsoft Word keeps a Korean word whole (#297).
- All apps: a symbol bullet, a wide emoji and a single line's baseline are placed as Microsoft Word places them (#66, #385).
- .docx: page breaks, a floating picture beside its paragraph, tables in cells, comment markers and paragraph border groups lay out as Microsoft Word does (#400).
- .docx: text of a manuscript paper document keeps its size, as Microsoft Word does (#326).
- .docx: an empty cell, a kana in a vertical column, a justified line, a raised or lowered line and a box placed from the page edge are set as Microsoft Word sets them (#164, #188, #192).
- .xlsx: the dropdown of a validation list closes quietly on a click outside it, also on the menu, tool and status bars (#284); the outline's + and - buttons stay inside their row and column (#291); a chart's value axis follows the number format of its cells (#208); a limited grid ends its lines at the last row and column (#273).
- .xlsx: Windows and macOS PDF and print: rows, turned text, furigana, text in shapes, the page edges, Letter on A4, fit-to-page and the grid's pixels follow Microsoft Excel for Windows (#104, #189, #305, #364, #407, #372).
- .pptx: the slide list button stays when the pane is widened (#356); a click on a shape that selects it no longer enters text editing at once (#366); pictures drawn after the first pass show without a click (#384); the slide list builds only the cards near the view, so typing and scrolling use less CPU (#392).
- .pptx: a picture's transparency, a turned text box's cut text and a turned sheet shape's frame are drawn as Microsoft Office does (#365).
- Web: a huge file or window no longer grows memory without bound while scrolling (#401).
- Mobile: a file opened on Android or iOS keeps its original across restarts, and a working copy is made again at each open.

## [0.8.11] - 2026-12-04

The large changes of this version:

- **AI Assistant** (#229, #231, #281, #283): a panel beside the document that talks to OpenAI-compatible services, Claude, Gemini, Amazon Bedrock and Azure OpenAI with your own key, reads and changes the open document, shows its changes as proposals to apply or discard, and takes them back with one Undo.
- **19 interface languages**, with right-to-left documents, sheets and slides for Hebrew and Arabic.
- **More files open**: Hancom HWP and HWPX (#288), Microsoft Visio drawings (.vsdx) with a simple drawing window (#292), DocuWorks binders (.xbd) (#254), Microsoft Access files as a source of SQL (#320), password-protected Office files and PDFs (#347, #352), and XML with display definitions (#293).
- **Spreadsheets**: one SQL query over several files (#263), a limited grid that grows with a + (#273), the `@` of Microsoft Excel 365 (#345), and printing that lays out in printer pixels as Microsoft Excel for Windows does (#325, #364, #104).
- **Closer to Microsoft Word**: text effects and WordArt (#309), table borders dragged with the mouse (#355), manuscript paper (#326), emoji lines (#66), the space between Japanese and Latin text (#304), English line breaks (#328), and saving as .odt rebuilt.
- **Safer with damaged or crafted files** (#333 to #344, #350, #351), and on Windows the Visual C++ Redistributable is no longer needed (#370).

### Added

#### All apps

- AI Assistant panel (Window > Sidebar, or the sparkle button in the title row) (#229, #231): Settings > AI keeps a table of connections (a service, an address and a key) to OpenAI-compatible services (Chat Completions or Responses), Claude, Gemini, Amazon Bedrock and Azure OpenAI, with a connection test and a log of what was sent; the key is kept encrypted in the settings and shown as dots. The model is chosen in the panel from the service's own list (another name can be typed). Answers stream in as Markdown and can be stopped; the assistant can read and change the open document, shows its changes as proposals with Apply and Discard, and one Undo takes back an answer's changes. It can read a folder of knowledge notes (OKF) (#283). The key that sends (Enter or Shift+Enter) is a setting; a busy service is retried and its own message is shown.
- The interface language is one of 19 (English, Japanese, German, Spanish, French, Italian, Dutch, Portuguese, Russian, Vietnamese, Turkish, Hebrew, Arabic, Hindi, Thai, Indonesian, Simplified and Traditional Chinese, Korean); the system's language is the default, and new documents, sheets, series, pictures and charts are named in it. A new file in Hebrew or Arabic runs right to left. Noto Sans for Devanagari, Thai, Arabic and Hebrew is bundled for the Web version, Linux and Android.
- Open HWP 5.0 and HWPX (Hancom Office) files as editable documents, on the desktop and in the Web version (#288).
- Microsoft Visio drawings (.vsdx) open in the fixed-layout viewer (#292). File > New > Drawing opens a drawing window with six shapes, quick colors, two starter templates, arrows and lines that stay joined to their shapes, dragging, resizing, labels, a paper size, PDF export and Save As .vsdx; a .vsdx that ibisOffice wrote opens for editing.
- Open the binder format of DocuWorks (.xbd) read-only, its documents one after the other as one list of pages (#254).
- Microsoft Access files (.mdb, .accdb) can be read as a source of the SQL query on the desktop (#320).
- XML files open as a read-only list, with display definitions (`*.view.json`) or a plain list of fields (#293).
- SBOM and CBOM review (#279, #280): a CycloneDX SBOM, a CBOM or an OSV-Scanner JSON file opens as an editable review workbook; File > Refresh vulnerability review keeps owners, due dates and decisions, a release can be compared with the last, and Show findings requiring action lists what needs a decision.
- Password-protected files ask for the password and open: encrypted Microsoft Word 97-2003 documents, files from the start window, Document Compare and the MCP `app_open_document` tool; a protected OpenDocument file or damaged protection is refused with the reason, and a command-line export of a protected file ends with an error (#347).
- PDFs that need a password ask for it (user or owner password); the rights the file grants are kept and the file is saved encrypted again (#352).
- Markdown opens and saves without changing what it says (#286): what cannot be written back stays as source, fenced code keeps its info string, and loose lists, nested items and a list's first number are kept; all 652 CommonMark 0.31.2 examples round-trip.
- Transparency of a fill, an outline and a picture in the Format Shape pane of all three apps, saved in .docx, .xlsx and .pptx and set through MCP (#365).
- Exported pictures (PNG and the pictures of a PDF) follow a resolution: `--dpi`, the Export resolution setting (400 by default) and the `dpi` option of MCP; the size is capped at Microsoft PowerPoint's 100 million pixels (#358).
- Settings > General > Region: numbers, dates and currencies typed or read from CSV follow one of 14 regions, as Microsoft Excel reads them; the default is the system's region.
- Opening a .csv or .tsv keeps every field as text by default; a setting in Settings > Spreadsheet reads each field as Microsoft Excel would. A file named .csv, .tsv or .tab always opens as a table (#368).
- PDF: a CJK font that the PDF does not embed (Ryumin-Light, GothicBBB-Medium and others) is drawn with a mincho or gothic font of your PC (#362).
- Settings > Input > Touch mode (automatic, touch or mouse), and a snap-to-grid switch for shapes (off by default) (#327).
- File > Page Setup for drawings: a paper list, the orientation and a paper size of your own (#292).
- Customize Toolbar (formerly the Quick Access Toolbar): every command has an icon, a submenu command (Date and Time, Cross-reference and others) can be a button that opens it, and the spreadsheet and presentation lists follow Microsoft Office's own definition (#205).
- Every failed save, save as, copy, export, password change and AutoRecover write is told in one message box with the reason.
- Help > Show Update Log shows the updater's log.
- The signature report checks, offline, whether the signing certificate was revoked, asks macOS whether it is trusted, and says which parts and relationships the signature does not cover (#232).
- Medical Image (DICOM) dialog: drag to place, eight handles to resize, Delete or right click to remove an area, zoom and pan, and a tag table with search and sort; the spreadsheet screen has the command too (#246).
- `IBIS.FIELDMATCH` knows variant forms of characters (髙/高, 﨑/崎) through a bundled dictionary, also on iOS and Android (#257).
- Windows: Settings > File associations lists the formats by Open, Explorer thumbnail and preview pane; ibisOffice appears in "Open with" and shows thumbnails and previews of Office files and DocuWorks. Linux has the same page for the default app and thumbnails.
- macOS and iOS: Quick Look thumbnails and previews of the first page (the macOS download carries the Quick Look extensions from 0.8.12; the 0.8.11 download did not have them).
- macOS: the app stays running when its last window is closed; the Dock icon, New, Open and Recent bring a window back.
- Windows on ARM: a 64-bit ARM (ARM64) build with its own update package (#282).
- `ibisOffice -h`, `--help`, `-V` and `--version` answer without opening a window; an unknown option is an error.
- Insert mode of a shape or text box: Esc ends it, and a click places a 72 pt square as Microsoft Office does.

#### Documents (.docx)

- Microsoft Word's text effects are drawn: gradient and solid fills, outlines, shadow, reflection, glow, bevel, emboss and imprint, 3-D rotation and extrusion, and warped text in text boxes (#309).
- Table borders can be dragged with the mouse (Alt for fine steps, Ctrl to share the change among the columns after it), snapping to the ruler grid; Table > Table Size and Table > Gridlines; a cell command applies to every cell the selection covers (#355).
- Manuscript paper: the direction sets the margins and counts and turns the paper, the cells follow the characters and lines set in the dialog, closing punctuation hangs past the last cell, and the manuscript paper of a .doc is read (#326).
- Forms (#270): a table row repeats for each item of a list, a form definition can be made from the template's fields (also from the Form Input pane), and a form template can be saved as Markdown with `{{form:ID}}` fields and filled directly.
- Saving as .odt is rebuilt (ODF 1.3): page layout, headers and footers, styles, lists, tables, footnotes, comments, bookmarks, fields, pictures, text boxes, shapes, groups, charts, tracked changes, columns and form controls come back from .odt with much less lost, and you are asked before anything is left out.
- The style list shows each style's look and offers Microsoft Word's built-in styles that the document does not have yet; pressing one adds and applies it (#296).
- The navigation pane's headings carry their paragraph number (#296).
- Right-to-left paragraphs are laid out in the order Microsoft Word gives, with the caret, the click and the selection following it.
- Markdown typed in a document follows the CommonMark rules for `*x*`, `_x_`, `__x__` and `***x***`, sets a code span in Courier New, and one Undo gives the markers back (#329).
- Ctrl+Left and Ctrl+Right move by words on Windows and Linux, and the keys follow Microsoft Word 365 (Ctrl+Shift+V pastes text only, Ctrl+H replaces).
- Date and Time: "Update automatically" is kept per document.

#### Spreadsheets (.xlsx)

- Data > Aggregate Several Files with SQL: one SELECT over CSV, TSV, Parquet, JSON, JSON Lines, Arrow IPC, Avro, SQLite and Microsoft Access files, with a panel to run, refresh and check it; large inputs are streamed (#263, #320). The Web version runs it on CSV files.
- Limited grid (#273): the sheet can be a grid of a set size that selection and the keys stop at; a + after the last column or row adds one, a menu inserts several or shrinks to the data, and a paste larger than the grid enlarges it.
- The implicit intersection operator `@` is shown, edited, copied, printed and saved as Microsoft Excel 365 does (#345).
- Pasting under a table or to its right takes the paste into the table by every route, and Undo takes the table's growth first (#303).
- Microsoft Excel 5.0/95 (BIFF5) workbooks open, with Japanese in the file's code page (#321).
- Printing at a print scale lays out columns and text in whole printer pixels as Microsoft Excel for Windows does (#325); page breaks follow the printer's columns and rows (#104); rows that grow when fitted keep the last rows on the page (#364).
- Right-to-left sheets: column A at the right, frozen and split panes, outline, filters and printing turned over.
- Furigana set or removed refits the row's height in the same undo step (#307).
- Format > Select Data opens the chart panel with the data range focused (#367).

#### Presentations (.pptx)

- Right-to-left paragraphs and tables, with bullets, margins and the arrow keys following the direction.
- Vertical WordArt and vertical text with the Plain warp match Microsoft PowerPoint, and Plain is in the text warp menu (#325).
- A table border can be dragged on a slide (#355).
- The shape format pane's gradient check box turns the gradient on and off.

#### Charts (all formats)

- A line of more than 65,535 points is drawn, so a very long series is shown (#367).

#### Web version

- Works under a Content Security Policy without `unsafe-eval`; a document that cannot be read is reported once to the page (#321).
- A page opened view-only (`?view=1`) shows no formatting marks (#331).
- An embedding page can stand in for the AI Assistant, and can refuse local downloads with a `beforeLocalSave` method.

#### Command line and MCP

- MCP tools can work on the documents open in a running ibisOffice window (`--running-app`), and the window's Undo takes an edit back (#159).
- MCP tools to run, refresh and read SQL queries, and to reach the running app's AI Assistant (#281).
- `--password` for PDFs, `--dpi` for exported pictures, `--export sbom-review`, and `docx_form` actions for Markdown form templates (#358, #279, #270).
- The MCP guide explains how to connect local AI tools (Codex, the ChatGPT desktop app, Gemini CLI, Cursor, VS Code, Windsurf and others).

#### Touch and small screens

- Buttons, fields, menu lines, the toolbar, the menu bar, sheet tabs and scroll bars are a finger's size when a finger is used.
- One finger scrolls a page, a sheet or a slide with coasting and edge bounce (#330); a finger on a selected shape moves it.
- Text selection handles in documents, slides and cells, with a long press selecting a word.
- A file with pages opens fitted to the width of a phone, and the soft keyboard goes away when you tap outside a field.

### Changed

- New documents carry Microsoft 365's Office theme (Aptos and the new colors) in .docx, .xlsx and .pptx, and the color pickers follow the document's theme (#290).
- The formatting marks start as Microsoft Word's: tabs, spaces, optional hyphens and optional breaks are not shown (a setting you have already changed keeps its value) (#262).
- Pictures are decoded at the size they are shown, so a file with many large pictures opens with much less memory (#323).
- A click on a shape's body edits its text on all three screens, a selected shape has a solid frame and an edited one a dashed frame, and the arrow keys move a shape as Microsoft Office does (#327).
- Dialogs: a dialog opened from another is its child, numbers are one field with a spinner, and the settings window scrolls and is taller.
- Settings and the sidebar panes apply a change as one undo step; a change of the view only is no longer an undo step (#331).
- A file opened read-only shows no editing marks and every Save asks for another name (#331).
- A new window opens a step down and to the right on Windows, as Microsoft Word for Windows does (#353).
- Esc in the Find field behaves as in Microsoft Office on each screen (#310).
- The app's temporary files are in a folder of its own, and fonts, AutoRecover and the AI send log are in the local application folder on Windows (#335).
- Saving a .doc as a current format keeps the compatibility mode, as Microsoft Word does.

### Fixed

- All apps: damaged or crafted files no longer stop the app or use too much memory: deeply nested elements (#351), damaged .ppt and .doc levels (#350), a PDF with a stray delimiter (#337), extreme sizes in spreadsheets and documents (#339), a bad .xls record (#338), ZIP64 and prefixed archives (#336), packages that expand far beyond their size (#340), missing .odt master pages (#342), XPS and OFD page counts (#343) and repeated .xlsb parts (#344); MCP saving and export no longer follow links or use guessable folders (#334, #335); dependencies were updated for RUSTSEC-2026-0344, RUSTSEC-2026-0386 and RUSTSEC-2026-0592 (#333).
- All apps: the caret, Delete, Backspace and Find treat a character made of several code points (accents, emoji sequences, flags) as one, as Microsoft Word does.
- All apps: a PNG stored under a `.jpg` name (or the reverse) is drawn (#306).
- All apps: Korean typefaces that the PC lacks are drawn with the system's Korean typeface, and Hangul in a PDF export can be found by a text extractor (#297).
- All apps: text being composed with an input method is entered where it was typed when you click elsewhere, and is not carried into the next field or entered twice.
- All apps: the settings file no longer loses a change when two windows save at once.
- .docx: a picture over the rear column no longer takes the columns apart (#132); floating shapes of a vertical section are placed as Microsoft Word places them (#308).
- .docx: lines of emoji and MS Mincho are placed as Microsoft Word places them (#66); a colon, a semicolon or a full-width space gets only the squeeze the line needs below compatibility mode 15 (#164); upright symbols in a vertical column use their own typeface's metrics (#188); English lines break where Microsoft Word's do (#328); the space between Japanese and Latin text follows Microsoft Word (#304).
- .docx: Markdown typed in a document no longer keeps text bold or in the code font after the closing marker (#329).
- .docx: Backspace and Delete delete a selected shape, and a pasted shape can be picked and moved (#327).
- .docx: Ichitaro (.jtd) documents with the body in a sheet open, and their frames are placed (#80); DocuWorks pages with dashed pens are drawn (#254).
- .xlsx: wrapped text and Yu Gothic kerning break lines where Microsoft Excel does (#305); printed text turned by 45, 90 or 135 degrees (#189) and printed row heights on macOS and Linux (#364) follow Microsoft Excel.
- .xlsx: the page break preview is quicker and idle (#104); a sheet of a million rows no longer slows the first frame (#203).
- .xlsx: a picture, shape or chart below the last stored row is saved where it was put.
- .xlsx: Ctrl+F and Cmd+F work at once after opening a file or closing a pane (#310).
- .pptx: slide transitions refitted on Microsoft PowerPoint's recordings: gallery, doors, window, wind, prestige, fall over, peel off, switch, conveyor, page curl, curtains, drape and origami (#88).
- .pptx: the Light Speed, late Appear, slide-in from outside and bounce exit animations are drawn right (#89).
- .pptx: printed handouts and lines snap to Microsoft PowerPoint's pixels (#225).
- OpenDocument (.odt, .ods, .odp): charts take their file's styles, vertical pages and groups are placed as Microsoft Office reads them (#249).
- Charts: very long lines draw (#367); Microsoft Excel 3-D charts draw their walls and shading as Microsoft Excel does (#249).
- Windows: opening and closing windows many times no longer keeps the memory of closed windows.
- Windows and Linux: menu shortcuts work with the Ctrl key.
- Linux: under X11 the input method's window (Fcitx5) opens at the text being typed (#349).
- Android: a file handed over by "Open with" at a cold start is no longer lost, and the Back key works on Android 12 and earlier.

## [0.8.10] - 2026-11-27

The large changes of this version:

- **More tools for AI apps, and ChatGPT too** (#159, #231): about 70 more MCP tools edit styles, lists, tables, headers and footers, comments, tracked changes, charts, shapes, groups, animations and themes in documents, spreadsheets and presentations; reads carry a revision so an edit can be refused when the file moved on; and `ibisOffice --mcp --http <port>` serves the same tools over Streamable HTTP on this PC for OpenAI's Secure MCP Tunnel (see [docs/mcp.md](docs/mcp.md)).
- **More kinds of files open**: DocuWorks (.xdw) and Ichitaro (.jtd) are shown read-only (#254, #80); PDF, XPS and OFD can be exported as Markdown with their figures (#272) or as plain text; and spreadsheet queries read Parquet, JSON Lines, Arrow IPC, Avro, SQLite, JSON and CSV files (#263).
- **Statutes, forms and record matching**: Lawtext and e-Gov law XML get statute comparison and the five-set drafts of a bill (#229); a .docx with tagged fields becomes a form that is filled from one record, a CSV row or a CSV of many (#270); and `IBIS.FIELDMATCH` and `IBIS.RECORDMATCH` compare names, addresses, dates and ID numbers that are written in different ways (#257).
- **Slide transitions and animations measured on Microsoft PowerPoint again** (#88, #89): crush, glitter, newsflash, fracture, flythrough, prestige, warp and honeycomb are new or redrawn, and all 291 animation effects were measured once more.
- **Touch and small screens** (iPhone, iPad, Android and narrow windows): the menu bar and toolbar move to the bottom, one finger selects and two fingers scroll with coasting and bounce, a long press opens the context menu, a finger can take hold of a splitter, and the soft keyboard has its own toolbar and keeps the caret in view.
- **Closer to Microsoft Word and Microsoft Excel**: character count (#295), grid lines (#287), manuscript paper and page setup, vertical writing and its footnotes (#188), tables (#178), page numbers with chapter numbers (#296), outline groups of a worksheet (#291) and the date text of Microsoft Excel (#294) were measured against the real applications.

### Added

#### All apps

- MCP stage B (#159): about 70 more tools. Spreadsheets: sheet order, rows and columns, merge, sort, cell copy and move, replace, names, data validation, conditional formats, filters, tables, links, comments, duplicates, subtotals, borders, freeze panes, sheet view, page setup, protection, calculation and charts. Documents: page setup, paragraph format and styles, lists, tables with merge and split, page breaks, page numbers, fields, content controls, headers and footers, comments, accept and reject of tracked changes (and tracked editing while changes are tracked), text boxes, shapes, pictures, watermark, charts, table of contents and wrapping. Presentations: theme read and set, comments, transitions, tables, preset shapes and lines, gradient and transparency, hyperlinks, connectors, groups, copy of shapes and slides, align and arrange, animations, charts, layout change and pictures. Colors picked from a theme keep their theme reference in the file and follow a changed theme. Reads can carry a folder, revision and Git commit, and edits can pass an expected revision (`ibisOffice --mcp --call`, `--args`, `--folder`, `--revision`, `--commit`, `--expected-revision`).
- MCP over HTTP (#231): `ibisOffice --mcp --http <port>` speaks Streamable HTTP (POST `/mcp`) on 127.0.0.1 with limits on host, origin, size, rate and time, for ChatGPT through OpenAI's Secure MCP Tunnel; the tunnel client is OpenAI's and is not included.
- MCP: a formula that a protected sheet hides is not returned or copied (#275), and the 100000-cell limit of `xlsx_set_cells` is checked before the input is expanded (#276).
- Open DocuWorks documents (.xdw) read-only on the desktop, in the Web version, on Android and on iOS (#254).
- Open Ichitaro documents (.jtd) read-only, or as a .docx converted from them (#80).
- Export PDF, XPS and OFD as Markdown with the page graphics, keep EMF and WMF pictures through Markdown, and export their text with `--export txt` (`--text-layout physical` keeps the columns, vertical columns are read in order); PDFs that open without a password are decrypted (#272).
- Statute comparison and drafting for Lawtext and e-Gov law XML (#229): the five-set drafts of a bill (a vertical .docx), a comparison of old and new text opened from Document Compare, checks of dangling and rippling references, and the old-law picker; Save As offers Lawtext (.lawtext) and the law standard XML.
- Markdown: `plantuml` and `puml` code blocks are drawn offline as SVG and written back as they were (#298).
- Review > Check Personal Information Left Behind checks notes, comments, hidden slides and sheets and removes what it found as one undo step (#246).
- Insert > Picture > Medical Image (DICOM) anonymises a DICOM picture and inserts it into a document or a slide, with a dialog to black out areas of the picture (#246). DPC E/F and RECEIPTC files named `.txt` open as spreadsheets, with the sheets named in Japanese.
- The signature report shows the signing certificate and, on Windows, asks the OS whether it is trusted (trusted, not trusted, expired and so on), without holding up the screen (#232).
- The color schemes include Office (2013 - 2022) and Office with Microsoft 365's default colors, and the palettes follow the file's theme (#290).
- Settings: the formatting marks can be chosen by item and shown from the start, and the sheet list's search field appears from a set number of sheets (#262).
- Every toolbar button with a plain drop-down arrow is a split button: the left half repeats the last choice (#241).
- The start window: Quit and the Window menu work on Windows (#265); Alt and a letter open the start window's menus, Alt alone puts the focus on the bar, the arrows move along the bar and Esc closes one menu level (Windows menus with access keys). A click outside an overlapping submenu closes that submenu only.
- Web: the Open dialog offers PDF, OFD, XPS and DocuWorks files (#254); a .csv, .tsv or .tab file is saved as text, and Save As by name works (host page).
- npm: `npm install @ibisjp/ibis-office` brings the Web version and a `ibis-office-copy` command to put it in a site (see `docs/web-embedding.md`).
- Nix: an installation page for NixOS (Flatpak through nix-flatpak, AppImage through appimage-run) (#269).
- The Android launcher icon is the logo's hexagon on white (#247); the iPhone home screen shows the logo's hexagon and the launch screen shows the logo.

#### Touch and small screens (iOS, Android, narrow windows)

- A window under 720 px wide puts the menu bar and toolbar at the bottom (on a touch device only), with scrolling bars and edge shadows; the formula bar of a worksheet is the last row; a narrow window leaves out the zoom controls, the format icon beside the back arrow, and a slide list that would cover more than half of the window.
- One finger selects and two fingers scroll the page, with coasting, and the page, the worksheet, the slide's workspace, the side panels and menus stretch past their end and spring back.
- A finger held 500 ms on a page, a sheet or a slide is a right click; held on a sheet tab it lifts the tab, which is carried along the tab strip and dropped, and held still it opens the tab menu. A finger within 22 points of a splitter takes hold of it.
- The soft keyboard comes up on a tap (also in the Web version on iPhone and iPad, #267), has its own toolbar with a hide button, shortens the window, scrolls the caret, cell or composing text into view, and stays closed until a tap on the text.
- On iOS and Android the file name in the title bar opens the file's menu, a back arrow and the format's icon return to the start window, and the menus have no Quit, no shortcut labels and no Window menu; the apps use the whole screen and keep their content inside the safe area.
- iOS: colour emoji are drawn (Apple Color Emoji), the Japanese input method works with marked text, and Backspace, Delete and the caret step over a whole emoji sequence (a family, a flag, a skin tone, a keycap).

#### Documents (.docx)

- Page setup in Microsoft Word's four tabs (characters and lines, margins, paper, layout) with the grid types (default, lines only, characters and lines, manuscript paper); manuscript paper (genkō yōshi) is drawn behind every page and is saved in the header as Microsoft Word writes it.
- View > Grid and Guides draws the drawing grid by the text direction of the page (horizontal: lines across from the top; vertical: lines down from the right edge, gutter on the right) as Microsoft Word does (#287).
- Forms (#270): a .docx with tagged plain-text content controls is filled from a record (a form definition and a record as YAML, JSON or CSV), with a Form Input pane (Window > Sidebar), tagging a control at the caret, a CSV read into the pane with previous and next row buttons, numeric and `maxChars` fields, and the filled documents written for every CSV row.
- The Style dialog has the typeface of the style's Japanese and Latin slots, with theme typefaces and a search of the font list.
- The word count follows Microsoft Word: line breaks inside a paragraph, empty paragraphs, words, half-width alphanumerics, full-width plus half-width kana, footnotes and text boxes, and section breaks, also in the status bar (#295).
- Page numbers with a chapter number use the heading's number part as Microsoft Word 365 does (#296).
- Backspace at a page break leaves no empty page, and a page break that ends the last paragraph makes no new page after it (#234).
- The document's default run format is saved when it changes.
- The caret in a dark page takes its color from what is under it: the page color, paragraph and cell shading, highlight, and the fill of a text box, a shape or a table cell (#245); in a dark page the text of a text box with no or a dark fill is lightened and text on a highlight keeps its black.
- Vertical text: footnotes and endnotes are set beneath the text in columns with Microsoft Word's separator and reference marks, and the arrow keys and marks follow Microsoft Word (#188, #289).
- A SmartArt in a document is drawn from its drawing part and saved as it was (#208).

#### Spreadsheets (.xlsx)

- Queries read local files (#263): Parquet (also Zstandard, a column choice, several files in one query and a partitioned folder), JSON Lines, JSON record arrays, Arrow IPC, Avro and SQLite tables, and CSV and TSV that can be refreshed; Data > Get Data shows them; Query steps > Change Type > Using Locale… takes ja-JP, en-US, zh-CN, de-DE, fr-FR, en-GB and th-TH, and the `datetimezone` type works.
- `IBIS.FIELDMATCH` and `IBIS.RECORDMATCH` (#257): grades for names (former surnames, kana readings and long vowels), addresses (uncertain spellings), dates, genders, phone numbers, postal codes, e-mail addresses, corporate numbers, individual numbers with check digits, driver license numbers (reissues), and passport numbers (also against the machine-readable zone), combined into one grade for a table row.
- Outline groups as Microsoft Excel draws them (#291): the strip with lines, the - and + buttons and the level buttons at the left of the row headers and above the column headers, sizes by zoom, up to eight levels, a summary row above or to the left (Data > Outline settings) and the collapsed state saved.
- A limited grid (#273): the setting `xlsx.grid.limited` (off by default) shows the used range plus a margin and grows as the selection nears the edge.
- Rows can be added under the last row of a table by Tab in its bottom-right cell, the resize handle or paste under it (#303).
- Data validation over several cells reads its relative references from each cell, an empty cell of the source is an empty item, and a rejected entry keeps the cell's old value (#284).
- Regular expressions `REGEXTEST`, `REGEXEXTRACT` and `REGEXREPLACE` accept lookahead, lookbehind, named groups and back references (#259).
- Microsoft Excel's date text (#294): `d/m` and `m/d` readings, two-digit years, a month with a year, `G/標準` as General and times are read as Microsoft Excel does, with cell entry stricter than `--`.
- The machine readability panel's Show brings the cell into view.

#### Presentations (.pptx)

- Grid and Guides (View > Grid and Guides…): spacing, snap to grid and to other objects, grid lines, guides and smart guides, and the default shape, line and text box (`spDef`, `lnDef`, `txDef`) are read, written and applied.
- Printing on a paper (#225): `--print-paper` and `--no-print-fit-paper` (and the print panel and the MCP export) put the pages on A4, A5, B5, A3 or Letter, scaled to fit and centred; handouts of 1 to 9 slides per page, also landscape; the pure black and white print of charts has the dot and stripe patterns of series 3 to 19, black axes and gridlines and a thin edge on markers.
- Slide transitions: crush, glitter, newsflash, fracture, flythrough, prestige, warp and curtains are drawn from Microsoft PowerPoint's recordings (#88).
- Text with a theme color in a shape, a hyperlink, a bullet or a chart keeps the theme reference (#159).
- The Web page export (all three screens) draws charts and SmartArt as pictures in the page (#208).

#### Command line

- `--export txt` for PDF, XPS and OFD (with `--text-layout physical`), `--print-paper` and `--no-print-fit-paper`, and `--export html` reads a file as the window does (a .csv, .tsv or .tab table also exports).

### Changed

#### All apps

- Fonts: the system's fonts are listed in Settings when it opens (Windows offered five stand-ins until a document was drawn); a missing typeface takes the stand-in a typeface of the same kind (mincho or gothic) in the Web version (#301).
- Performance (#299, #300): the settings, text lines, text box pagination, menu bar widths, gradient bands, a worksheet's shaped text and headers are kept between frames, and the slide sorter builds only the cards in view; the settings cache reads the file again when it is changed from outside.
- The iOS and Android app ID is `jp.ne.ibis.ibisOffice`.
- A panel dialog's main button does something in every state, or says why it cannot (#261).
- PDF viewer: images are not smoothed when enlarged unless the file asks for it, and shading patterns and soft masks are drawn.
- A dropdown list is fitted into the room under its button.
- Windows: a picture that is cut off (a truncated JPEG, GIF or BMP) is refused, as on a Mac; in the slide show the Ctrl keys of pen, laser, grid and zoom win over Print, Save and Select All.

#### Documents (.docx)

- Justified lines and Japanese typesetting follow Microsoft Word more closely: the squeeze of compatibility mode 14 (colon, semicolon and full-width space give up half an em) (#164), a `linesAndChars` line is `floor(W / pitch)` cells long and a `snapToChars` character takes whole grid cells, also in vertical sections and columns (#54).
- Tables (#178): a row at a page's end is divided by the cells' lines and each part is aligned in its own height, a table of the text's width has its end borders inside it, and the left border of a table in compatibility mode 14 and below stays on the cell's edge; a table row is its content and the thickest border at the joint above it (#271); a vertical cell is as wide as its lines are thick.
- Line heights and frames (#179, #191, #192): ruby and emphasis marks, a framed character's line is widened by the frame's margin, a paragraph frame's height and `hRule`, `wrap` `notBeside` and `none`, and the narrow frames.
- A word too wide for the gap beside a picture goes to the next gap whole (#196), and the line of a picture on a line grid is the picture's height rounded up to whole grids (#208).
- Spaces and typefaces (#188): U+2002 to U+2006 take the advance of the typeface's en and em dash, U+202F and U+205F are fixed, 游明朝 and 游ゴシック take the stand-in typefaces' advances, MS Mincho and MS Gothic have Microsoft Word's widths for U+2004 to U+2006, letters of the Letterlike block, Armenian and phonetic letters are spaced from Japanese, a superscript or subscript takes the line room of its full size, and the PDF writes the font descriptor as Microsoft Word does.
- Emoji and symbols: a character followed by U+FE0E is drawn in a plain typeface, a run without a typeface takes 游明朝, as Microsoft Word's PDF does.
- Boxed characters (#180) take the room the font file gives for the typeface, not what the machine's face measures.

#### Spreadsheets (.xlsx)

- Rotated text (#189): the room of turned text in a cell follows Microsoft Excel's box (from the typeface's ascent and external leading) for angles of 15 to 75 degrees, 90 degrees and stacked text; on Windows, a two-cell anchored shape or picture prints from its top-left cell to its bottom-right one.
- The row height of a font whose ascent is the em is one pixel taller where Microsoft Excel makes it so (Yu Gothic 14 pt bold: 32 px).
- A workbook with no `styles.xml` can be saved after an edit.
- A read-only workbook takes no text input.
- Query steps convert to a whole number, Int32 and currency with halves to even, as the M interpreter and Microsoft Excel do.
- Grouped sheets (#238): fit column width and row height fit each sheet to its own contents, the chart and shape submenus are grey, and the commands that Microsoft Excel refuses (hyperlinks, comments, input rules, conditional formats, filters, sheet protection, scenarios) are refused.
- The formula bar's IME underline is placed from the typeface's baseline.

#### Presentations (.pptx)

- Slide transitions measured on Microsoft PowerPoint's recordings (#88): honeycomb (9 hexagons across), doors (the halves swing away), curtains, rotate, cube, zoom, reveal, page curl and morph by word and by character; Animations: all 291 effects measured once more and the line outside a shape's frame is no longer cut when a window-type effect begins (#89).
- Charts printed in grey and pure black and white draw lines as lines at 600 dpi (#225).
- A zoom card's outline is saved as Microsoft PowerPoint writes it.

#### OpenDocument

- ODF files open closer to Microsoft Office's reading of them (#249): .odt (header and footer of even pages, tab stops, page number format and start, single border widths, vertical text boxes, auto-grow, section breaks and table margins), .ods (text of shapes with each span's format, secondary chart axes, number formats with zero and text sections, embedded text, fill characters, Japanese era years, merged empty cells, nested groups and hidden rows) and .odp (connectors, pie 3-D charts, negative clips, bitmap tiling, line height, kerning, links to slides and EMF crops); ODF files with repeated rows, covered cells or no columns are read, and an oversized expansion is refused.

#### For developers and forks

- New crates: `ibis-jtd` (Ichitaro) and the DocuWorks readers, and the form data in `ibis-formats`; the build takes its version from `crates/build-version.txt` (`version.txt` stays what installed apps read); the YAML of forms is read with `serde-saphyr`.
- The GPUI forks gained a finger's scroll (`touch_fingers`, `ScrollMotion`), a long press as a right click and an iOS glyph raster for colour emoji.

### Fixed

- All apps: a menu with more items than the window shows scrolls by a finger, with coasting and edge bounce; a dropdown no longer overlaps the window's bottom.
- Windows: no console window appears in the update restart (#266) and an installation in `C:\ibisOffice` updates without administrator rights (#268).
- .docx: a table's left border in compatibility mode 14 and below sits on the cell's edge whatever its thickness (#178); a text round a picture breaks punctuation squeeze by the picture's unit (#196); the caret of a dark page is visible on every fill (#245); the text boundary marks of a vertical section are turned into the paper (#289); the vertical text's upright characters are centred in the line's box (#188); a cell fill of a table made in this session is saved; the MS Mincho underline is placed by Microsoft Word's rule (#192).
- .docx: a paragraph that holds a SmartArt is saved with the original graphic, once (#208).
- .xlsx: formulas whose F2 edit would show a hidden formula open an empty editor as Microsoft Excel does, and hidden formulas do not reach the clipboard (#275); a list validation over several cells and the wheel over its drop-down do not scroll the sheet (#284); the cell editor's box is the caret's character box and the formula bar's caret does not scroll the body on a touch screen; an omitted `IF` branch passes an omitted `ISOMITTED` on (#278); opening a CSV or TSV and saving it asks nothing; the `r` namespace is declared on added worksheets; and Flash Fill no longer freezes the window over columns of long text.
- .pptx: a presentation's picture compression menu is in the Windows menus; the slide list's focus returns to the editor when the list is hidden in a narrow window.
- iOS and Android: the keyboard's Enter goes to the cell as the Enter key, the content of a `content://` file keeps its name as the title (#247), the iPhone app uses the whole screen, and an iPhone's start view has the request panel below the column.
- Web: a worksheet's Web page export no longer shows a dashed frame for a chart (#208).

## [0.8.9] - 2026-11-20

The large changes of this version:

- **ibisOffice speaks MCP** (#159): `ibisOffice --mcp` (and `ibisOffice-mcp.exe` on Windows) lets an AI app such as Claude Desktop or Claude Code open, read, edit and export documents, spreadsheets and presentations through tools, with safe defaults (see [docs/mcp.md](docs/mcp.md)).
- **More kinds of files open**: PDF, XPS and OFD (read-only, with their signatures), Markdown with Mermaid diagrams, Japanese law XML and Lawtext, and medical documents (DICOM, FHIR, CDA, HL7 v2); OpenDocument files (.odt, .ods, .odp) are read through their own crate and drawn as the equivalent Office file.
- **CMYK mode for print work** (#133): a document, spreadsheet or presentation can be put in CMYK mode with an ICC profile; the screen shows a soft proof of how the press prints the colors, CMYK JPEG pictures are converted with the profile, and the mode and profile are kept when the file is saved. Colors are still entered as RGB.
- **Slide transitions and animations are checked against PowerPoint's own recordings** (#88, #89): honeycomb, vortex, shred, ripple, wheel, doors, checker and many others are redrawn from measurements, and the 291 animation effects were compared one by one.
- **Japanese typesetting follows Microsoft Word more closely** (#54, #188, #192 and others): punctuation squeeze, vertical columns, emphasis marks, superscripts, ruby, drop caps and tables were measured against Word.

### Added

#### All apps

- MCP server (#159): `ibisOffice --mcp` speaks the Model Context Protocol over standard input and output. Tools open, close, save and export documents (`app_*`), and edit text and formats in documents (`docx_*`), cells and sheets in spreadsheets (`xlsx_*`) and slides and shapes in presentations (`pptx_*`); no folder is open to the tools until the user allows it, and limits apply to the number of documents, their size and the answers. `app_get_version` gives the app's version.
- Open PDF, XPS and OFD files read-only (#235): the same menus and toolbar as the document view with what does not work disabled; text is selected by dragging or all at once, copied and searched (Ctrl+F or Cmd+F with next, previous and counts), and pages are reached from Edit > Go To. Signed PDF, XPS and OFD files show the information bar and signature report that Office files show.
- Open Markdown files with a round trip, copy and paste of Markdown, Mermaid diagrams drawn in the app, and `--export md` on the command line (#226). Edit > Copy is a submenu with Copy and Copy as Markdown (Ctrl+C or Cmd+C stays Copy).
- Open and save e-Gov law XML and Lawtext through Markdown, with `--export lawxml` and `--export lawtext` (#229).
- Open medical documents (#246): DICOM (anonymised, with JPEG 2000, JPEG-LS and JPEG XL images), FHIR, CDA and HL7 v2 as documents.
- Signed Office documents are detected and checked (digests and RSA signature values, with the certificate) and shown in a signature report (#232); saving an edited signed document, or saving it as another type, takes the signatures out as Office does.
- On Windows and Linux a second launch hands its files, or a new window, to the running ibisOffice and exits, as on the Mac (#239).
- Customize the toolbars (#241): Settings has a page for each of the three screens with the toolbar order per scene, a command list with live search, drag and drop into the order (with a red trash circle), separators, add to all scenes, and a preview; the quick access toolbar page opens the same dialog.
- The start window has a menu (macOS: ibisOffice, File with New Document, New Spreadsheet, New Presentation, Open, Open Recent, Close).
- Each screen's files get their own blue, green and orange icons in Finder, Explorer and the Linux file manager.
- A window opens where the last one closed and fitted to the display; documents and spreadsheets keep their zoom in the file, and presentations open fitted to the window as PowerPoint opens them (#237).
- Each new file of a kind in a session is numbered on (Document 1, Document 2, Book1, Book2) in the window title and the tab (#206). A Quick Access Toolbar command without an icon shows a ring, as Office does (#205).
- The two-finger pinch zooms on every touch screen, in the Web version and in the apps (#209, #212).
- The IME on Wayland (fcitx5, IBus) is told the surrounding text and handles delete-surrounding-text, so reconversion works (#182); on Windows reconversion answers with the selected text.
- A self-drawn caret is black or white by the brightness of what is under it: the shape's fill, the slide or page colour, the cell's fill, or a picture's mean colour (#245).
- Colors in CMYK-mode files: the color window draws its saturation and value square as the press prints it (a soft proof), with the profile button and View > Show print colours, and the mode mark and profile are kept when a .docx or .xlsx is saved (#133). Colors are still entered as RGB.
- Fonts the PC already has, by English or Japanese name, are left out of the Setup download list (#233); an added font such as Character_GJMincho is loaded on macOS (#158).
- The Android launcher icon is the blue hexagon alone, as large as the adaptive icon allows, on white (#247). The source holds the Android and iOS platform shells.

#### Documents (.docx)

- Insert > Page Break scrolls to the caret on the new page, and the caret after a page break stands at the end of the dashed line (#234).
- A drop cap made in ibisOffice is saved in Word's form; its size and raise follow Word's rule from the font's ascent, descent and external leading (#191).
- Superscript and subscript move by Word's rule (#192), the underline and strikethrough of fonts the Mac lacks (MS Mincho, MS Gothic, Meiryo, Yu Mincho, Yu Gothic) come from their font tables, and emphasis marks (kenten) are placed by Word's measured offsets (#54, #188).
- Vertical text: the arrow keys follow the writing (#210); upright and sideways characters follow Word (#188); tate-chu-yoko squeezes as Word does (#188); the keys were measured on PowerPoint for Windows.
- Link annotations in PDF export for URLs, mail addresses, bookmarks, shapes and text boxes, as Word and PowerPoint write them (#227).
- The text of PDF export keeps the characters drawn (half-width kana, brackets and full-width forms no longer turn into other characters) (#54).
- Equation brackets, fraction bars, radicals and operators keep their color, also in presentations (#197, #198).
- Ruby, warichu, combined characters, enclosed characters and distributed text follow Microsoft Word (#180): a ruby longer than its base widens the base's box and is drawn once, not again at the line's end; rightVertical ruby alignment; Latin letters in distributed text and no break at the line's end; combined characters (two lines) are drawn; the characters inside an enclosed character sit as Word puts them; warichu is 5.0 pt in 10.5 pt text, left aligned and divided at the line's end as Word does.

#### Spreadsheets (.xlsx)

- Sheets selected together (worksheet groups) as in Excel: Ctrl or Shift+click on the tabs, Select All Sheets and Ungroup Sheets on the tab menu, a [Group] mark in the title; entries, formats, row heights, column widths, hyperlinks, validation and conditional formats apply to every sheet in the group as one undo (#238).
- The query editor runs Power Query's M: a new crate `ibis-m-lang` holds the lexer, parser and evaluator with Table, List, Text, Date, Number and Duration functions (measured against Excel); queries Excel wrote are read and written back as written, step names follow the UI's language, and Excel.Workbook and CSV sources are read from their files.
- Machine-readability check of a spreadsheet by the Digital Agency's rules in a task pane (#194), and Review > Check Machine Readability with links to the rule.
- The workbook opens on the sheet it was saved on (#195, #214).
- Insert > shapes, lines, connectors and text boxes are an insert mode with a cross pointer and a drag; Insert > Shapes is one tile submenu on all three screens.
- A date, time or percent cell is edited as `2026/11/14`, `13:30:00` or `12%` (#199); a cell typed in full-width digits is taken as numbers, dates, times, percentages, currency or a formula starting with `=` (#240).
- IFS and SWITCH take an array element by element and spill (#236). A formula started with `@` is a formula while it is typed, so the arrow keys and the mouse point at cells (#148).
- Excel's trim reference operators (`.:`, `:.`, `.:.`) are read and saved as Excel writes them (#258); a blocked spill is saved as Excel saves it.
- CSV, TSV and text files open in the font and size chosen in Settings (#243).

#### Presentations (.pptx)

- Printing, handouts, notes pages and outline pages as PowerPoint prints them (#225): layout, slide numbers, order across or down, grey and pure black-and-white printing by kind, print frames, and the vector PDF keeps text as text. The command line takes `--handout`, `--notes-pages`, `--outline-pages` and `--handout-order`.
- Export > Web page writes the slides as an HTML page that opens on the first slide full screen and steps with the arrow keys, Space, Enter and PageUp or PageDown (#208); the spreadsheet screen exports the current sheet the same way.
- The embedded sound of a transition plays in the slide show and stays when the effect is changed (#224).
- Text in columns wraps around pictures, and linked text boxes flow their text from box to box; a chain whose text is all in the first box is flowed when the file is opened (#132, #131).
- A new slide after a title slide gets the master's Title and Content layout (#220). Next from a hidden slide goes to the very next slide (#219).
- A 3D-tilted shape is drawn in its tilted frame everywhere, in PDF and images too.

#### Web version

- A host page can drive the Web version: `window.IbisOffice` loads it (`connect`, a `listUrl` for the resource list, the host's start page behind the logo, theme, print, export, font download and watermark), and `docs/web-embedding.md` describes getting the Web zip, checking it and the smallest page.
- Export > PDF and Print work in the browser version of the three screens, through the same code as the desktop.
- The Web version no longer waits for every stored font before the first frame; fonts and the wasm file are fetched in parts, in parallel, with size and SHA-256 checks and retries, and characters typed or pasted after opening fetch the chunks they need (#152, #157).

#### Command line

- `--export md`, `--export lawxml`, `--export lawtext`, and `--export` of presentations with `--handout`, `--notes-pages` and `--outline-pages`; `app_export_document` through `ibisOffice --export`.

### Changed

#### All apps

- Fonts missing on the PC are replaced by a stand-in that follows what Office and the file say, not the words of the typeface's name; Yu, MS, Meiryo, BIZ UD, HG, MS P and Century faces take their advances from their font files where the PC lacks them (#54, #213, #248).
- Closing a dialog pane by its own Close button works for every pane (Queries and Connections, the query editor, data table, goal seek and others) (#211); a window asked to close comes to the front before it asks to save (#201); opening a file never replaces a window whose document has a file or a change.
- The color picker is RGB only, without a CMYK segment, in files that are not in CMYK mode (#133).
- A CMYK JPEG, with or without a Lab profile, is turned to sRGB through its embedded profile as PowerPoint does.
- Pictures of unknown size (metafiles) are made at the size the screen shows, or 100 ppi in a PDF as PowerPoint writes them, and a cropped picture's canvas is only as large as its visible part.

#### Documents (.docx)

- Table cell margins follow Word: 108 twips only from a default table style, a style's own margins not inherited, and none when the file has no styles (#227).
- Line heights follow Word for multiples below 1, `atLeast` lines, emphasis marks, grids and tate-chu-yoko (#179, #54).
- Compatibility modes 14 and 15 squeeze punctuation and Japanese-Latin spaces as Word does for justified, left, centre and right text (#54).
- Justified lines decide whether the next character fits as Microsoft Word measured: how the squeezing and the breaking choices are compared, how the squeeze is shared (spaces, then punctuation, then Japanese-Latin spaces), closing punctuation at a line's end, and Latin word spaces with `balanceSingleByteDoubleByteWidth`; the line height of MS typefaces is Word's (#164, #165).
- Tables follow Word (#178): cell margins by unit (a percentage is 0, nil and auto take the table's default), fixed tables by `tblW` and `tcW`, automatic tables' percentage widths (a nested table's from the outer cell's text width), position and width in compatibility mode 14 and below, border thickness and text position, and splitting at the page's end a row that is not top aligned.

#### Spreadsheets (.xlsx)

- A printed or PDF hair border is a solid 0.14 pt line at any zoom; shape outlines are drawn no thinner than 0.14 pt, and the file keeps its width (#189).
- Turned cell text sits as Excel places it, for angles of 1 to 89 degrees and 90 and more (#189).
- Rows with the same number are merged as Excel reads them, and a `<row>` without a number takes the next one.
- The Comma Style button has a round dot with a curved tail filling the button, not a small `,`; the Sigma button sits at the right end of the main toolbar (in More when the window is narrow), and the toolbar customize dialog can move it (#242).

#### Presentations (.pptx)

- Slide transitions drawn from PowerPoint's recordings (#88): honeycomb, vortex, shred (strip and rectangle; the pieces tilt with the top toward the viewer, and rectangles are the small squares of PowerPoint's), ripple, wheel, doors, window, comb, blinds, checker, ferris wheel and others.
- Animations compared with PowerPoint's 291 effects (#89): timing of repeat, auto-reverse, accelerate and decelerate, fractional repeats, the soft edge of wipe, peek, circle, diamond, plus and wedge, dissolve, zoom, wheel, strips, split, flip and motion paths.
- A pptx opens fitted to the window as PowerPoint opens it, whatever its view properties say (#237).
- Vertical text follows PowerPoint: upright and sideways characters, the arrow keys, and the caret (#188, #189, #210).
- Charts: inner shadows on bars, reversed category axes, pattern-filled bars, wrapped category labels, and a plot area pushed back inside the chart as PowerPoint does.

#### For developers and forks

- New crates: `ibis-doc-service` (the safe document service behind MCP), `ibis-mcp`, `ibis-m` and `ibis-m-lang` (Power Query M), `ibis-odf` (OpenDocument, above `ibis-formats`; callers open files through `ibis_odf::read` and `ibis_odf::open`), and `tools/ibis-font-subsetter`. The crate that reads and writes every format, formerly `ibis-pptx`, is `ibis-formats`.
- Platform crates `gpui-android` and `gpui-ios` hold the Android and iOS shells, built only for their targets.
- The shared message box, dialog, action bar and table are used by every dialog; menu, key and command names follow the rule in `docs/rule/commandNamingRule.md`.

### Fixed

- All apps: on the Web and Linux the shaper keeps GPOS offsets (palt, kerning) (#230); inside a host the File > Close goes through the same unsaved check as the close button; the IME candidate window opens under the cell when typing starts before the edit box is painted; the word being converted is committed to its cell before the name box takes the focus or another sheet is shown (#202); copying a shape no longer turns the window light (#200).
- All apps: a system color font (CBDT, COLR, sbix or SVG) without an `m` glyph is kept, so emoji draw in .docx on Linux again (#255); a supplementary private-use character on the Mac is drawn from the font that has it (#251).
- .docx: a section that restarts numbering after an even or odd page break gets no blank page (#223); footnotes and endnotes with their own mark get no automatic number (#228); a paragraph copied or split gets a new `w14:paraId` (#221); keepNext keeps a heading with the next paragraph's first two lines (#191); a justified list item's first line spreads over the room after the number and tab (#193); a text round a picture is broken by the same rule as other text (#196); `w:ptab` positions beside a picture (#196); the mail merge pane no longer wins over later dialogs (#204); HYPERLINK fields show their result.
- .docx: Latin letters in vertical text sit with their baseline as Word draws them, full-width and half-width forms follow the font slot, and quotes and symbols advance by the typeface's width (#188).
- .xlsx: the chart submenu's previews use the first 24 rows and 12 columns (#203); an error button's pop-up menu closes when the selection changes; the formula bar's IME underlines sit at the right height; saving repairs formulas Excel refuses, and trim operators never reach the file as `.:.` where Excel could not open them (#258).
- .xlsx: an omitted IF branch or LAMBDA argument stays omitted, and a blank cell equals FALSE (#250); a list validation whose source is a formula shows its `=` in the dialog and the `x14:dataValidations` of Excel is kept (#260).
- .pptx: a morph does not show the new slide's shapes waiting for their entrance effect (#218); changing a transition's effect keeps its sound (#224); a table cell's text direction keeps all six values (#222); the paragraph mark's style is saved as `endParaRPr` only, so editing and saving no longer change the line's size.
- .pptx: wheel animations draw wedges on a finer grid, without stairs or a blob at the centre (#215).
- .xlsx: on Windows, cells copied in ibisOffice and pasted into Microsoft Excel no longer add empty rows below; the cells are put on the clipboard as text, HTML Format and XML Spreadsheet in one opening, as Microsoft Excel does (#187).
- .pptx: Zoom and Grow & Turn no longer wrap the text or push it out of the shape while they play; the shape and its text are scaled and turned as one picture, so line breaks and the text's place in the shape stay as before the effect (#216).
- .pptx: the Turn entrance and exit no longer wrap the text into several lines while the shape narrows, and the shape no longer disappears in the flipped part of the turn (#217).
- Web version: touch input no longer crashes the Web version through a clock call; the browser's clock is used (#207).
- Windows: the drawing no longer vanishes and flashes about every 0.6 seconds while the window is resized; it was failing to be recreated at each size change (#253).

## [0.8.7] - 2026-11-13

The two large changes of this version:

- **The menu bar is redesigned** in the three screens, Document, Spreadsheet and Presentation: commands that left a menu are reached by the command search, the toolbar, the right-click menus or the side bars, and the Window menu, the Start window line, access keys and keyboard-ready message boxes come with it.
- **The source is split into crates**: a shared layer (`ibis-office-shell`) and one crate per format (`ibis-office-docx`, `ibis-office-xlsx`, `ibis-office-pptx`) on top of it, so the formats build and change apart (see "For developers and forks" below).

### Added

#### All apps

- Setup dialog (Help > Setup) that downloads fonts: it lists the fonts that are not installed with their size and license (a link to each font's license file), with Select All, Install, Don't Install and Cancel; it shows the progress and checks each download's size and SHA-256. The first font offered is IPAmj Mincho (for kanji with variation selectors, #158), downloaded from GitHub Pages unmodified and kept apart from the app. The dialog opens at the first start and after an update unless you chose Don't Install. Installed fonts appear in the font lists and in open documents at once, without a restart; the Web version keeps them in the browser.
- One shared Format Shape pane in the three screens, with tabs for the basic settings, decoration (shadow, glow, soft edge, reflection) and the text's own fill, outline, shadow and glow. Format Shape... is the first line of the right-click menu of a shape, picture or text box in the three screens, also on the band just outside a selected shape's frame where the cursor is a hand.
- File > Quit in the three screens on macOS, Windows and Linux (the app menu's Quit and ⌘Q stay on macOS; the Web version has none).
- Window menu in the three screens: Window List (a quick switcher in most-recently-used order, Ctrl+Tab), Next Window, Previous Window, the arrange commands, the list of open documents, and Sidebars (every pane; a pane that is not available is grey with the reason). Each window is marked with its screen's icon. The Web version, which has one window, keeps Sidebars and Full Screen in the View menu.
- The Start window is the first line of the File menu in the three screens; a recent file that cannot be opened shows an alert, a missing file's name is grey, and the version is shown.
- The menu bar folds the menus that do not fit into a down-triangle button after the last visible menu. Colored contextual menus appear for the selection.
- Menu lines have access keys on Windows and Linux: the letter is underlined, and pressing it in an open menu runs the line or opens its submenu (Alt, Alt+J and F10 reach the menu bar). Alt+letter presses the button of a message box or a dialog's action bar (#118).
- Every message box can be used from the keyboard: Tab and Shift+Tab move the blue focus ring over the buttons, Enter and Space press the focused button, and Esc presses Cancel (or No). The focus starts on the main button, never on a destructive one. When another app changed the open file, Enter reloads it and Esc answers No.
- Click the down-triangle after the file name in the title bar for Copy File Name, Copy File Path and Rename File... (the file is renamed on disk at once).
- A new file's Save As dialog opens in the OS documents folder, then in the last folder saved to (#143). Save As on Windows offers the file types (.docx, .dotx, .odt; .xlsx, .xltx, .xls, .ods, .csv, .tsv; .pptx, .ppsx, .potx, .odp), as on macOS and Linux.
- Compatibility Mode information bar for old .xls and .ppt files, as for .doc (hidden in reading view).
- Files protected with Office 2007's Standard Encryption (AES-128, AES-192 or AES-256 with SHA-1) open after the password is given, in .docx, .xlsx and .pptx and on the Web; a wrong password, a damaged file and an unsupported method are told apart. Saving keeps the password and writes the stronger Agile Encryption (#190).
- An update that this copy cannot install (a Flatpak, a build from the source, a copy that macOS moved to a temporary place) says why on every start and from the start window's button (for a Flatpak, with the install command and a copy button). On Windows a warning appears when the install folder holds your own files (#136).
- Help > Add to List of Apps on Linux (AppImage) asks again about the list of apps; the first question says that without it the dock may show no icon (#147).
- Settings is a modal dialog with a splitter whose position is kept, and a reorderable quick access table with an add menu and command icons.
- The title row's Draw button opens the Ink panel in the three screens (the button stays filled while the panel is open). The Ink panel starts with an Off tool (the pointer then behaves as without ink: a click places the caret, a drag selects), and the lasso follows the eraser.
- The title row's comments button is filled while the comments pane is open, and its add-comment button is gone (Review > New Comment and the right-click menu add a comment).
- A selected shape can be dragged from the band just outside its frame, where the cursor is a hand (before, a press 1 px outside the frame did nothing).
- The input method's clause being converted is underlined thick, converted clauses thin and unconverted text dotted, in every self-drawn text input (#138).
- Find panel buttons have tooltips with their keys; the theme color menu shows six accent chips and the theme effect menu shows three samples. Segmented controls take the arrow keys, Home and End, and skip disabled segments.

#### Documents (.docx)

- Insert > Header and Footer enters header and footer editing on the page: the body is shown faint; a close button, Esc or a double click in the body leaves it; thin grey marks show the text boundary at the four corners of the body, and blue lines show the header and footer areas.
- Insert > Shapes is a grid of small pictures of the shapes, and Insert > Chart shows a picture of each chart kind drawn from sample data (the same pictures as the sheet screen's). Insert > Text Box sits above the pictures and inserts a horizontal text box.
- Edit > Asian Layout (first in the Edit menu) offers tate-chu-yoko, combined characters and fit text.
- The Format Shape pane of a text box has a Text tab (text fill, outline, shadow and glow) that acts on the selected characters or on the whole text of the box; the effects are saved and read as Microsoft Word writes them.
- Review > Changes > Reject All Changes.
- A right-click menu in the text (#156), and line numbers that apply to every section with interval and distance options (#140).
- Bullet menus offer Microsoft Word's gallery symbols (□ ◇ ★ ☆ ✔ ❖ ✧ ➔ ■ ◆ ➢ ✓), in .docx and .pptx (#142). A new bullet list has the default bullets of Japanese Microsoft Word 365 (Wingdings ●, ➢ and ✧ in turn over the nine levels), so the second level is the arrowhead (#142).
- Tracked deletion of a paragraph mark: it is read and saved, the paragraph is shown joined where deleted text is hidden, joined on Accept and kept on Reject; Backspace and Delete across a paragraph boundary with recording on mark the deletion (#123).
- Editing marks follow Microsoft Word: a Japanese UI shows ↵ for the end of a paragraph and ↓ for a line break, page and column breaks are drawn as a dashed line with a name, the tab after a bullet shows →, and Ctrl+Enter inserts a page break (#116, #117). In vertical writing the marks are drawn turned with the line (#116).
- Inside a tate-chu-yoko run in vertical text the caret is a vertical bar between the digits; Down goes to the next digit and Up goes back.
- The caret, Backspace and Delete move over a kanji and its variation selector (an IVS) as one character, in the three screens (#158).

#### Spreadsheets (.xlsx)

- The check box of Microsoft 365 is read, drawn as Microsoft Excel draws it, toggled by click and Space, inserted from Insert > Checkbox and saved (#32).
- Copy and paste in Microsoft Excel's own clipboard forms: on macOS a one-sheet workbook in Microsoft Excel's native form is read first and written next to the HTML; on Windows cells are copied as an XML Spreadsheet that Microsoft Excel pastes with formulas and formats, and Microsoft Excel's native form is read when pasting. Cells are also copied and pasted as formatted HTML.
- Paste Special takes the cells another program put on the clipboard (a Microsoft Excel worksheet or an HTML table), not only the last copy made here (#134).
- Copying cells outlines them with the dashed line, as a cut does, until Esc or typing into a cell.
- Copying a whole dynamic array's spill range pastes the formula only, and it spills again; spilled cells copied without their formula paste nothing (except Paste Values); cutting the formula cell takes the whole array and cutting spilled cells alone is refused, as in Microsoft Excel (#176).
- Phonetic guides (furigana) are shown as Microsoft Excel shows them: only for cells that have a guide, in the guide's typeface and size, aligned as the cell is, with the guide's line added to the row height (#170).
- Cells with a volatile function (TODAY, NOW, RAND and so on) and the cells that depend on them are calculated again when a workbook is opened, except in manual calculation mode (#177).
- Typing `@` and a function name followed by `(`, such as `@sum(a1:a2)`, enters the formula `=sum(a1:a2)` as Microsoft Excel does, also with the full-width mark; any other entry that starts with `@` stays text (#148).
- Settings > Spreadsheet has a font for the half-width letters and digits of the formula bar (#149).
- The trim references (`A:.B`, `A.:B`, `A.:.B`) are read as TRIMRANGE's, and TRIMRANGE of a reference gives a reference, so functions such as FORMULATEXT can take it (#146, #151).
- The source of a list validation can be a formula (OFFSET, INDIRECT, SORT and others). A source Microsoft Excel does not accept there (such as TRANSPOSE) asks first, once per file, saying Microsoft Excel will not apply the rule (#154).
- The query editor's advanced editor edits the query's M code; Apply reads it back as the steps, and code it cannot read is refused with the reason and the step. The steps pane and the side panes resize by their splitters (#173).
- N and T of an array give an array, and the base-conversion, complex-number, ROMAN, ARABIC and ERROR.TYPE functions, ADDRESS, COMPLEX, DECIMAL, REGEXEXTRACT, WORKDAY, NETWORKDAYS, PERCENTILE, QUARTILE, PERCENTRANK, FVSCHEDULE, NPV, TEXTBEFORE, TEXTAFTER, VALUETOTEXT and ARRAYTOTEXT run for each element of an array given for a scalar argument, as Microsoft Excel does (#141).
- View > Freeze Panes > Freeze Panes at Selection. A green 2 px line in the headers marks hidden rows and columns.
- Each worksheet keeps its scroll position when you show another sheet and come back, whatever command changes the sheet (#145); the scroll position and selection of each sheet are saved in the file and restored when it is opened.
- Page Setup: segment rows, a wider dialog, a custom header editor that returns to the dialog, and a Margins menu with Microsoft Excel's presets.
- Fill, outline (color, width, dash) and effects changed in the Format Shape pane on a shape, line, connector or picture are saved into the file; shapes you did not touch stay byte for byte as they were.
- Deleting a sheet asks first with Yes and No. A text box on a sheet starts at 11 pt, Microsoft Excel's default for drawings.
- Design Mode shows a check on its menu line while it is on, and a red Close Design Mode pill in the title row, like the slide master's Close Master View. Insert > Checkbox has a check box icon.
- Dragging a selection past the edge of the grid scrolls the sheet while the button is held, faster the farther the pointer is, also when the pointer stops: cells, row and column headers, the fill handle and moving a range, with frozen panes kept (#186).
- A formula is entered with its references, function names, TRUE and FALSE in upper case and sheet names as the workbook spells them (`=sum(a1:b2)` becomes `=SUM(A1:B2)`); text in quotes, defined names and table names keep their case (#185).

#### Presentations (.pptx)

- Slide transitions (#88): the options of every transition are settable and named by the side the slide comes from; transitions are read and written as Microsoft PowerPoint does; wheel, clock and dissolve are drawn; the 3D transitions (cube, box, rotate, orbit, flip, gallery, conveyor, switch, ferris wheel, fall over, page curls, peel off, curtains, wind, drape, airplane, origami and the other 2013 effects) are drawn as 3D motion.
- Animations (#89): colors, fill and outline, font changes, the lean of Light Speed and effects by letters or words are drawn as Microsoft PowerPoint draws them; the More Effects lists hold every effect Microsoft PowerPoint has (291 effects).
- Text in columns (#77): vertical text takes columns too; the text box panel has a columns spinner (1 to 16) and a column spacing spinner.
- Guides of the slide master and of each layout are read, shown on the slide, snapped to by moving and resizing, and shown with their distance from the middle while dragged (Alt for 0.01 cm); the normal view's guides are read and written as Microsoft PowerPoint 365 does, and a guide's color survives saving and opening again (#84).
- ibisOffice's own features that Microsoft PowerPoint lacks, each asked about once per file: text wrap around pictures and videos, with four distances in the Size and Position panel (#132); linked text boxes whose text flows from box to box while you type (also while an input method composes), with link and unlink, an overflow mark, arrow keys that cross from box to box, Select All over the whole chain, a dashed link line, and a solid blue frame on the box with the caret and dashed frames on the other boxes of the chain (#131).
- The notes pane opens the way the file says (Microsoft PowerPoint's normal view settings), and moving, hiding or showing it is saved; dragging the border to the bottom hides the notes pane or the slide pane.

#### Web version

- The media player plays embedded video and audio through the browser, shows the length when known, offers QuickTime movies as MP4, and says what the browser says when a format cannot be played (#125).
- File > New of an open document and the menu bar's logo open another browser tab with a new file of that kind.

#### Command line

- `--export row-heights <file> [out.tsv]` writes each sheet's row heights in points as the app lays them out when it opens the file (.xlsx, .xls).

### Changed

#### All apps

- The menu bar is reorganized in the three screens, Document, Spreadsheet and Presentation. Commands that left a menu are found by the command search, the toolbar, the right-click menus or the side bars.
- The save prompt's buttons are Save, Cancel and Don't Save in that order; Don't Save is red and Enter presses Save.
- When a typeface is missing on the PC, the stand-in follows what the file says about the typeface, not its name: in .xlsx files by the font's family, in .docx files by the font table's character set, in .pptx files by the run's East Asian character set. A Japanese PC that lists Yu Gothic or MS Mincho only by their Japanese names finds them too.
- About ibisOffice is one shared dialog on every OS. All eight table screens use one table that lifts a row at the press and reorders by dragging. Drop-downs, spinners, segmented controls, sliders, radio buttons and check boxes show a disabled and a mixed state.
- A recent file's icon is the icon of the screen that opens its extension. Opening a template from a window that already shows a document opens it in a new window.
- Saving into a sync folder such as OneDrive: when the new file beside the target cannot be made or moved over it, the file is written in place, after a copy that is put back if the writing fails (#144).
- After an update on Windows, the backup of the old version is removed the first time the new version starts.
- In a .docx with no settings part, punctuation is not compressed (Microsoft Word's default), and a document with no styles part kerns at every size (#54).

#### Documents (.docx)

- The body of a page ends above the footer that page has (default, even-page or first-page) and not above the section's tallest footer.

#### Spreadsheets (.xlsx)

- A row's height for its content is one calculation used by opening, AutoFit, editing, pasting and changing a column width; empty rows are 18.75 pt as Microsoft Excel for Windows measures, a row is measured in the face its cells are in, and a row without a hand-set height grows to fit wrapped text on entry, on turning wrap on or off, on paste and on a column width change. A medium, dashed medium, thick or double line under a row makes it one pixel taller, as in Microsoft Excel.
- Paste follows Microsoft Excel in every combination of paste type, operation, skip blanks, transpose and source (400 combinations and 198 situations of an ordinary paste checked against Microsoft Excel 365): comments, merges and validation come along as in Microsoft Excel, transposed formulas swap their reference offsets, a destination with merged ranges refuses or dissolves them, and a destination bigger than the copy is tiled by whole copies.

#### Presentations (.pptx)

- The soft edge of pictures and shapes follows Microsoft PowerPoint's measured fade: the edge is faded inward by the radius and blurred, instead of blurring the whole picture (#153).
- Apply Theme Colors to Selected Slides applies to every slide selected in the thumbnails.
- Export, copy and print are refused while the slide master view or the notes formatting is open (.ppsx and .odp no longer write a broken file), with a message that says so. The toolbar leaves Character Spacing, Change Case, Language, Format Painter and Text Effects to the menus; Insert > Text Box sits above the pictures.

#### Web version

- The Japanese text of the interface is drawn in a gothic face of the system; a font downloaded for documents is used only where a document names it or for a face of the same kind (gothic or mincho).

#### For developers and forks

- The source is split into crates: the shared layer is `crates/ibis-office-shell`, each format is its own crate (`crates/ibis-office-docx`, `crates/ibis-office-xlsx`, `crates/ibis-office-pptx`) on top of it, and `crates/ibis-office-app` keeps the start-up, the export and the tests that use several formats. The formats do not refer to each other or to the app.
  - Moved files: `crates/ibis-office-app/src/shell/` → `crates/ibis-office-shell/src/`; `src/docx/`, `src/xlsx/`, `src/pptx/` → `crates/ibis-office-<format>/src/` (each format's tests that use only that format and the shell moved with it).
  - Moved resources: the i18n tables to `crates/ibis-office-base/i18n/`; icons, logos and the Windows PNGs to `crates/ibis-office-shell/`; each format's "Open in Office" logo to its crate's `logo/`; Carlito and the bevel data to `crates/ibis-office-render/`; the art border pictures to `crates/ibis-pptx/data/`. `macos/`, `linux/`, the Windows icons and IBM Plex stay in the app.
  - A format's `impl BaseEditor` blocks are extension traits made by the attribute `#[ibis_office_macros::editor_ext(Name)]`; after adding such a block or a method, run `python3 scripts/gen-editor-ext.py` (the test `editor_ext_rule` fails otherwise), and a file that calls a format's methods from another file has `use crate::ext::*;` (in the format's crate) or `use crate::<format>::ext::*;` (in the app).
  - The shared layer cannot call a format: it asks through a hook of the format's `FormatEditor`.
  - The crates are wired at start-up by the app's `register_hooks()` (no symbols resolved by name at link time any more); a new entry point (another `main`, a test runner) calls it first, or the first use panics saying so.
  - Changes made against the old paths in a fork need to be moved to the new files; git follows the renames when merging.
- New submodules of the GPUI fork: `forks/gpui-pre-apple` (the macOS Metal layer, with offscreen rendering and textured meshes for the 3D transitions) and `forks/gpui-base`.
- The release profile has incremental compilation on for development; the distribution scripts turn incremental and LTO off.

### Fixed

- All apps: on Linux and Windows, shortcut texts show Ctrl, Alt and Shift instead of the Mac's key marks (#150).
- All apps: Save, Save As, Save a Copy, the exports and Print first enter what is being typed in a cell; before, the open entry was missing from the saved file.
- All apps: saving while a slide master is open is refused with a message before any dialog asks where to save.
- All apps: in the chart data pane, a value typed into the grid is entered with Enter and the chart changes.
- All apps: a search field of a pop-up list takes a typed space as a character (#149); the menu list's scroll bar is no longer hidden after scrolling (#175); closing a document drops its AutoRecover snapshot.
- All apps: the shadow of a picture-filled shape no longer darkens the picture; a blurred picture shadow spreads past the picture instead of leaving a hairline.
- .docx: a line on a character grid with a Yu typeface is 1.673 em high; East Asian Ambiguous characters in vertical text turn or stand as Microsoft Word draws them; a run of symbols is not broken at ※ (#54).
- .docx: a stop or closing bracket before another one is squeezed half an em as Microsoft Word does, and ＝ and the other full-width forms kept upright take the font's vertical glyph (#54, #120).
- .docx: vertical text lays out like Microsoft Word for symbols and combining marks (#54): fractions and U+23BE to U+23CD are turned, © and ® are turned half cells, combining marks of MS Mincho take a cell of their own, marks without a base at a line's start before an upright symbol share one em cell, U+302A to U+302D take no width, a soft hyphen typed as a character is drawn as a hyphen (an optional hyphen stays optional and is saved as such), and Hiragino's narrow quotation marks are centered on the column.
- .docx: a character is drawn in the font slot Microsoft Word uses for it, by its Unicode range and the run's hint (Greek and Cyrillic letters are full width and dashes, arrows and symbols half width in MS Mincho and MS Gothic) (#167); a character a typeface lacks is drawn in the typeface Microsoft Word falls back to, character by character.
- .docx: changing the font writes the Latin typeface for both `ascii` and `hAnsi`, so a font change no longer keeps the old typeface for some characters.
- .docx: the automatic space between Japanese and Latin text goes beside é, α, а and half-width katakana and no longer beside ー (#166).
- .docx: PDF export no longer runs forever on a justified paragraph whose line ends with a soft hyphen (#161).
- .docx: line-breaking rules look past spaces (#162).
- .docx: the underline of vertical text is on the right of the characters (#160).
- .docx: kana with a combining semi-voiced mark (か゚ and others) are copied from the exported PDF as their characters (#163).
- .docx: the color of an equation's text is kept when the file is saved and opened again (#171).
- .docx: 縦中横 draws every digit of a run, not only the first (#124).
- .docx: text being composed by the input method is drawn on the line's baseline and laid out as typed, the page scrolls to it, and the candidate window opens under its last line (#121, #122); the composition's underline is on the right of vertical text (#138).
- .docx: the Compatibility Mode bar is not shown in reading view (#139); a line-number setting with countBy 0 no longer numbers every line (#140).
- .docx: bullets in Wingdings and Symbol are drawn and written as Microsoft Word writes them, and ■ ◆ ➢ ✓ of the bullet menu are no longer a box on Windows or other characters in Microsoft Word (#142).
- .docx: a paragraph with a deleted paragraph mark no longer shows as an empty line that cannot be deleted (#123).
- .docx: Enter on an empty list item of a lower level takes it one level up; only an empty item of the first level stops being a list item (#117).
- .xlsx: `=TYPE(+A1)` gives the type of the cell's value, not 64 (#169).
- .xlsx: `!` in a number format (TEXT and cell formats) shows the next character as is, as a backslash does, as in Microsoft Excel (#181).
- .xlsx: the error button (!) of a cell in the first visible column (column A, or the first column beside frozen columns) is drawn on the right of the cell, as Microsoft Excel does, instead of under the headers where it could not be reached (#183).
- .xlsx: the cells a formula spills into are formula results: a spilled text such as `=TEXT(SEQUENCE(5),"000")` no longer shows the number-stored-as-text mark, and Convert to Number is not offered there (#184).
- .xlsx: `LAMBDA` with an optional parameter (`[b]`) opens from Microsoft Excel's files and is saved as Microsoft Excel writes it, so Microsoft Excel no longer repairs the file (#168).
- .xlsx: the query editor's Applied Steps pane scrolls with the wheel and has a scroll bar (#172).
- .xlsx: Rename Sheet... from the menu gives the keys to the name field (#174).
- .xlsx: saving after changing a cell that a chart uses no longer rewrites the look of every series (since 0.8.5 a series' line could disappear in Microsoft Excel); only the chart's cached values change.
- .xlsx: a sheet with both a form control or picture and notes is saved in the order Microsoft Excel needs (Microsoft Excel replaced the sheet as unreadable); a book saved by an earlier version is mended when saved again.
- .xlsx: a million-row spill no longer slows the cursor keys (#137); editing an unrelated cell recalculates only the volatile formulas (#109).
- .xlsx: objects anchored to cells follow the rows measured on opening, and saving no longer anchors them to other cells.
- .xlsx: printing and PDF export place the rows as Microsoft Excel for Windows prints them (each row at whole printer pixels, also on a scaled page), so .xls and .xlsx pages break and line up closer to Excel's.
- .xlsx: pressing F2 or Enter in a cell no longer shrinks a row where the Normal font cannot be measured.
- .xlsx: the ink pen ends when the ink pane cannot be seen, and Erase All removes reopened ink.
- .xlsx: .xls files open and print closer to Microsoft Excel: shared strings no longer panic or lose text, files with Microsoft Excel's default password for a locked structure open, print settings, drawings (autoshapes, text boxes, lines, groups), pictures' crops, rich text fonts, conditional format colors and saved row heights are read; charts in .xls files show data labels, fills and lines, markers, axis number formats, secondary axes, display units and the axis titles.
- .pptx: .ppt files open and draw closer to Microsoft PowerPoint: placeholders, fills, lines, paragraph spacing, rulers, system colors, number styles, bullets, callout tips, gradients and the backgrounds follow the file.
- .pptx: text in columns that does not fit is shared over the columns as Microsoft PowerPoint does (#77).
- .pptx: the outline of text is stroked on the centre line of the glyph outlines over the fill, also in turned shapes (#129); the glow of text keeps its color (red glows were brown) (#91).
- .pptx: vertical text in a turned shape and line breaking by the run's language follow Microsoft PowerPoint (#155).
- .pptx: soft edge is drawn as Microsoft PowerPoint draws it for every kind of shape, line, fill, picture and group (#153).
- .pptx: a file with no theme colors uses Office's default theme, so a chart's automatic series colors are not black.
- .pptx: a shape that animates by letters or words keeps its fill, outline and text color (#89).
- .pptx: the last line of a justified paragraph is spread only before a line break; trailing spaces at the end of a paragraph are not underlined; a hanging indent makes the margin a tab stop on the first line; a missing Japanese typeface is drawn in Yu Gothic.
- .pptx: the format pane's Format Shape... opens the pane at the right, not the gradient dialog.
- macOS: the input method's candidate window opens under the last line of wrapped composing text, and unconverted text has a broken underline (#138).
- Windows: updating from the zip no longer deletes the files you keep beside the app (#136); opening a file in several threads at once no longer reads other column counts.
- Windows: a document protected with a password can be saved again, and a password to modify can be set (both failed on Windows).
- Web: a .docx font the Web build does not have falls to the browser's fonts, bold and italic reach the browser's drawing, and browser-drawn text is no longer heavier (#126).
- Web: playing a video or audio no longer freezes the page (#125).
- Web: the input method's candidate window opens under the composing text from the first key, and the clause underlines follow the browser's selection (#127).
- Web: glow, gradient and pattern text fills and text outlines are drawn (#129); vertical text takes the browser's vertical glyphs (#130); the slide show plays animations smoother (#128).

## [0.8.6] - 2026-11-06

### Added

#### All apps

- Replace Fonts is one shared pane in .docx, .xlsx and .pptx (Edit menu).
- Ink panel: the same rows in .docx, .xlsx and .pptx (select and clear ink, a line-width drop-down that shows the line).
- Open a file that is write-protected (.xlsx `fileSharing`, .docx `writeProtection`, .pptx `modifyVerifier`): it opens read-only until the password is entered, and it can no longer be edited and saved without it (#111).
- Check for updates: Help > Check for Updates in the three screens and the Start window. The Start window checks in the background whatever the start-up setting says, and shows an "Update ibisOffice" button when a newer version exists (#92).
- Modal dialogs close with Esc. A click outside an open menu or drop-down only closes it and does not reach what is under it.
- Number fields keep the exact value of the model: retyping or leaving a field unedited no longer rounds the stored value (glow, shadow and internal margins use it). When several objects are selected, a panel shows a value only when every object has it and writes only the fields you change; a mixed value is shown as empty.
- Shared slider with a hover highlight and a typed value (Enter confirms, Esc cancels); disabled sliders, spinners and segmented controls are drawn in the disabled color.
- A file changed by another program is detected: the window offers to reload it, or to save your changes under another name (a window that already shows the file is brought to the front).
- A save dialog that cannot open (for example on a network share) says so in a message instead of doing nothing (#110).
- Dark mode: a lighter selection blue in text fields and lists.
- .doc and .dot files open in all three screens (see Documents), and macOS lists ibisOffice under "Open With" for .doc and .dot files (#71).
- The About ibisOffice window has a Close button, and Esc or Enter closes it.

#### Documents (.docx)

- Word 97-2003 files (.doc, .dot) are opened with their formatting: fonts, styles, character and paragraph properties, sections and page numbers, tables (borders, floating tables, nested tables, merged cells, text direction), lists, headers and footers, footnotes, frames, fields, pictures, drawings (preset shapes, groups, rotation, text boxes) and the document's typography and compatibility settings (#71).
- Text columns: text flows line by line through the columns, the caret and Up/Down follow the columns, and the setting is saved (#77).
- A table of contents marked dirty (or with `updateFields`) is rebuilt when the file is opened (#112).
- Crop a picture in the document screen with the same in-place preview as the slide and sheet screens.
- The chart data of a chart in a document is edited in the spreadsheet grid, also for charts without an embedded workbook (#53).
- Fit Text (distribute characters evenly) has entries in the menu and the toolbar (#53).
- Tate-chu-yoko (horizontal text in vertical text) fits its width by a formula and the dialog sets its length and row thickness (#94).
- Quick parts offer the document properties.
- A vertical input method lays out its candidates vertically beside the column on Windows (#60).
- Shapes in .docx files read the full DrawingML shape properties (fill, outline, shadow, glow, soft edge, reflection and bevel), as slides do.

#### Spreadsheets (.xlsx)

- Notes are an editable yellow box: it appears when the pointer rests on the cell for one second, can be moved and resized with handles, holds rich text (font, size, color, bold, italic, underline) and is linked to the cell corner by a line.
- Copy as Picture puts the cells on the clipboard as a vector PDF, SVG and PNG, with cells that have no fill left transparent; a pasted PDF or SVG becomes a vector picture, and an EMF is written on Windows (#83).
- Pivot tables: expanding and collapsing items, field names and protection.
- Names Manager (with the scope of a name) and Paste Names (#100, #102).
- Cell Format pane with live update, a gradient slider and icons; the conditional formatting manager.
- Page Break Preview greys everything beyond the pages, and a new sheet's page range is its used range, which shapes put on the sheet enlarge (#104).
- LAMBDA helpers: a function can be passed as a value and is evaluated per element (`MAP`, `SCAN`, `REDUCE`, `BYROW`, `BYCOL`, `TAKE`, `DROP`, `XLOOKUP`, `HSTACK(SUM,MAX)`), checked against Microsoft Excel on hundreds of formulas (#98, #99, #106).
- `TAKE`, `DROP`, `INDEX`, `CHOOSE` and `CELL` return references, and `GROUPBY` and `PIVOTBY` match Microsoft Excel (#98, #99, #101).
- `TYPE` follows Microsoft Excel for ranges and unions (#69).
- Day and month names and era formats with a locale (`[$-411]`, `[$-ja-JP]`) are shown as Microsoft Excel shows them (#113).
- A sheet tab can be dragged only as far as the "+" button; the border button defaults to all borders; a form control's list hangs from its button (#95).
- Find shortcuts, and F2 edits the cell.
- Data validation with a half-width entry.

#### Presentations (.pptx)

- Animation pane: a table of the effects in a pane at the right (also opened from a sidebar button). Change an effect from a drop-down, delete it in the edit dialog, play all with the total time, and set the start trigger with radio buttons (#38).
  - Rows are reordered by drag and drop: the row is lifted under the pointer with a shadow, the other rows make room while it moves, and dropping never loses or merges effects.
  - A text box row folds and opens its paragraph rows, and a paragraph row moves within its text box.
  - Video and audio have their own rows; the space key plays or pauses the selected clip, and the Animation menu has Play, Pause and Stop for it (#86).
- Slide transitions: 55 transitions with Effect Options and the direction, and animations keep their `behaviors` when saved (#88, #89, #90).
- Slide Zoom, Section Zoom and Summary Zoom: read and kept as Microsoft PowerPoint writes them, made from the Insert menu with a picture of the target, zoomed in and out in the slide show with the transition time, and the summary section and its slide are kept up to date.
- Slide Master view: the left pane lists every master with its layouts, thumbnails switch at once, and Close Master View (and the close buttons of the notes and handout masters) returns to the slides; Apply and Close applies the layout you were viewing (#84).
- Guides: the guides of a master, a layout and a slide in a .pptx file are read, saved and drawn, and can be added, moved, deleted and snapped to (#84).
- Text glow is drawn as Microsoft PowerPoint draws it: a Gaussian blur whose size follows the font size (measured on 176 samples), also in the Web version (#91).
- Shadows: a blurred shadow is a Gaussian of the outline, follows the fill's transparency and is also cast by shapes without a fill; an inner shadow is exported to PDF (`a:innerShdw`).
- Right-pane panels for glow, shadow, internal margins and the 3-D model use number fields with decimals, color fields and sliders; the pattern fill drop-down shows the 54 patterns; the Show Settings and Print panels were rearranged; recording preview is Click or Auto with a 0.5 s stepper that applies live.
- Pie charts: the percentage labels add up to 100% as in Microsoft PowerPoint, and the label separator follows it.
- Cropping keeps what stays where it was, and a picture turns with its handle.

#### Charts (all formats)

- Chart data without a workbook is edited in a grid, in .docx and .pptx files too (#53).
- The chart's default look follows Microsoft PowerPoint: no fill without `spPr`, the 2-D `c:style` defaults (line color, bold, trendlines), the automatic value-axis ticks, and 3-D boxes drawn by projection with `hPercent`, clustered 3-D columns, and no fill on empty walls.

#### Web version

- Half-width Latin letters and digits are drawn with the font installed in the browser instead of IBM Plex Sans (#73).
- Images are written to the clipboard (#83).
- The About window is a modal dialog.
- With `view=1` (and `--read-only`) the read-only information bar of the document screen is not shown, as in the other two screens; the file's own bars (final, editing restrictions) still show (#72).

### Changed

- Duplicate menu commands were removed in the three screens.
- Line breaking of .docx, .xlsx and .pptx files follows one set of rules for the characters that cannot start or end a line, hanging punctuation, squeezing and the automatic spaces between Japanese and Latin text (#68).
- The Animation pane's move arrows, trash button and play-order column were removed; reorder by dragging.
- .docx tables that are not fixed-width are laid out from their cells' widths and content, as Microsoft Word does.
- A justified line's spaces: the automatic spaces between Japanese and Latin text widen first, up to half an em, then the rest of the room is spread over every gap (#67).

### Fixed

- All apps: a click in an open menu or a drop-down no longer passes to the cell or shape under it; the Start window's "..." menu no longer closes by itself when the mouse moves; the window's close button asks to save before closing a changed document (#38).
- .docx: justified lines break where Microsoft Word breaks them, with the last word taking the room that the spaces give (#67); lines of a multiple of the line grid, line heights of East Asian faces (1.3 times for Meiryo, Yu Gothic, Yu Mincho and others), character-grid spacing, empty paragraphs, footers that take room off the body, and the first-page header's room were matched against Microsoft Word's own PDFs, so documents break onto the same pages (corpus of 150 documents: the pages and lines agree more often); a character that the vertical text squeezes is turned like the others (#54); an emoji is drawn in color and not squeezed into the run's cell, and a character with a variation selector stays one cluster, also on Windows (#66, #79); the bullets of Wingdings and Symbol are drawn with their own glyphs; an inline picture fills its frame; an installed proportional MS Mincho or MS PGothic keeps its own widths (#56); a shape's text, group and picture inside a group are placed as Microsoft Word places them; footnotes and endnotes keep the position and widow control Microsoft Word gives them; text broken between Latin letters when "break Latin words" is on; the underline of spaces at the end of a line follows `ulTrailSpace`; merged cells with centered, bottom-aligned or turned text stay with their first row; a font table is kept whole on save.
- .xlsx: Excel 2007 form controls (VML only) are drawn (#95); a tab character in pasted text no longer crashes (#108); a file that stayed on "loading" because of a column range reaching 4.3 billion opens (#82); `IF` evaluates a branch once so LAMBDA recursion no longer slows down, and `XNPV` and `XIRR` evaluate their arguments once (#109); the printed layout follows Microsoft Excel: rows by their fonts, custom rows cut to whole points, the printed column width, a Letter-sized layout on A4 for sheets without a paper size, the default paper of the region, text breaking in the printer's units, shapes following their rows and charts, rows below the last cell, and a blank last page (#93, #68); a distributed (justify) cell spreads its characters (#75); a wrapped cell no longer ends a line at its last space; a copied sheet's "(number)" counts up without a limit (#78); sorting moves a row's hyperlinks with the row; a pasted picture keeps its size as in Microsoft Excel (#103); a hidden group box no longer steals clicks from the option buttons in the Web version (#96); a long formula that is confirmed and edited again no longer shows `####` in the cell, the cell's editor widens to the window's right edge and wraps the formula (#105); `NOW` reads the time at every call (10 ms steps), also inside a LAMBDA, instead of changing once a second (#115).
- .pptx: the presenter view with two displays no longer aborts (#51); a text in a custom shape whose text rectangle has no area is one line, not one character per line; fonts of a variable font are written at the weight they are drawn at; text shrunk by autofit is drawn at a whole-point size and "space before" is rounded to a whole point as Microsoft PowerPoint does; table borders keep their thickness in PDF; pattern fills are one picture in PDF; the media bar's time fits the bar; placeholder buttons have the toolbar size; the slide master's thumbnails switch without rebuilding the pictures; dashed lines are written to PDF as dashes with their pattern; a new layout adds the placeholders the slide lacks, empty (#85).
- Windows: the save dialog opens for a file on a network share (#110); the title row's icon shows the system menu without the app being killed (#74); emoji that Unicode draws as emoji by default and color emoji (COLR version 1) are drawn, and kana in an emoji run use their fallback font's width (#66); printing opens the PDF app also for a file whose name contains "test" (#19); the colors of an embedded video are no longer inverted (#87).
- macOS: in Dark Mode the font names in the font drop-down are drawn in the theme's text color, and a color picked in the color swatches is no longer inverted (#114).
- Linux: the pen and touch of a Wayland session (Wacom tablets) work (#97).
- Web version: half-width Latin uses the installed font (#73); copied images reach the clipboard (#83); the About window shows as a dialog.

## [0.8.5] - 2026-10-30

### Added

#### All apps

- Recent files: a "..." button appears at the right of a row on hover (or right-click the row) with "Remove from list". Only the history entry is removed, never the file (#61).
- A new file is added to the recent files list as soon as it is saved for the first time (#61).
- The menu bar shows the ibisOffice logo at its left; clicking it opens the Start window. It is hidden when the window is too narrow.
- Number fields in the right-pane panels have up/down arrows that step the value and keep its unit (cm, pt, %, and so on), for example paragraph spacing and indents, picture and shape size, rotation and position, table row height and column width, page setup, durations and the chart's gap, overlap and 3-D rotation. Text fields share one look, one width and a clear (x) button.
- A color picker dialog (hue wheel) opens from "More Colors..." at the end of every color palette and from the color code fields.
- The caret blinks the same way in cells, text, shapes and the formula bar.
- A shape or text box with text is edited with a single click, also right after it is inserted; dragging several selected shapes keeps the selection, and the rotation and square handles follow the shape's angle.

#### Documents (.docx)

- Fit Text (distribute characters evenly): a dialog sets the width per character with OK, Cancel and remove; the target shows a light-blue underline at the caret; the setting is saved, reloaded and undone (#53).

#### Spreadsheets (.xlsx)

- Data validation lists: the choices narrow as you type, Enter confirms, and a rejected entry is cleared with the error shown in a dialog (#33).
- Ctrl+: enters the current time (#34).
- F4 repeats the last action (formatting, inserting rows and so on) on the current selection, also when several formats were applied together (#35).
- Formula entry: function name completion, picking references with the arrow keys (also with Shift and Cmd/Ctrl+Shift), seven reference colors, an animated dashed outline, dragging the corners of a reference, automatic closing parentheses, and Enter, Tab and Esc (#52).
- Long formulas wrap in the cell and in the formula bar. In the formula bar, Up/Down move by display line (or by one page of width in a single line), Home/End go to the start/end of the line, Ctrl/Cmd+Home/End go to the start/end of the whole formula, and Ctrl/Cmd+Shift+Left/Right select by word (#65).
- A typed value that starts with a sign (for example `+1+2`) is read as a formula, while negative numbers and percentages stay numbers and a leading apostrophe stays text (#52).
- Entering a number widens a column that was not sized by hand so the number fits (a column is never narrowed, and an automatic width is not saved, as in Microsoft Excel) (#64).
- Pasting shapes copied from Microsoft Office gives editable shapes with their text; copying offers the native shapes, a picture and the text (#41).
- A cut source keeps its dashed outline while the selection moves.
- Sort is a pane at the right instead of a dialog: levels can be copied, edited and reordered, a level can sort by cell color, font color or icon, "Use the first row as headers" replaces the on/off labels, and "Update in real time" (on by default) applies changes as you edit.
- Header and Footer editing in Page Layout view uses a pane at the right, with the left, center and right boxes on the paper, instead of a dialog over the paper.
- The Watch Window no longer blocks the sheet; you can keep working in the workbook while it is open.
- The Scenario Manager has a Close button.
- Charts: a background color field under the legend, "use the first cell as the series name", the source range is kept when it is edited, and whether the first row or column is a header is decided from the data types (#43).
- A sheet tab that is partly hidden scrolls into view with room for its neighbours.

#### Presentations (.pptx)

- Video and audio: the play timing is saved (`p:cMediaNode`, `mediacall`, `togglePause`) so Microsoft PowerPoint plays the clip, volume, loop and the other settings are written where Microsoft PowerPoint reads them, and the animation is kept after editing it (#62).
- A control bar under a selected video or audio shape in editing view: seek bar, back to start, play/pause, mute, volume and the time (#62).
- The compatibility check reports video and audio that are linked and not embedded (#62).
- Audio and video play on Windows, with the play position and the end of the clip; video frames are drawn in the slide (#62).
- Ctrl+M adds a slide; Ctrl+D duplicates the selected shape, or the slide when no shape is selected (#62).
- Pictures cropped to a custom shape are clipped to that shape (#62).

#### Web version

- The release now attaches the Web build for embedding: `ibisOffice-<version>-Web.zip` (the same files as the playground's `app/`), with `ibisOffice-<version>-Web.zip.sha256` (the archive's SHA-256) and `ibisOffice-<version>-Web.files.sha256` (the SHA-256 of every file in it), so you can pin a version and check what you fetched. See docs/web-embedding.md (#76).

### Changed

- The Start window's logo moved from the title row to above "Please support us".
- Standard-format numbers: the minus sign is no longer counted in the 11 characters shown before switching to scientific notation (#64).
- The Header and Footer, Sort and Watch panels no longer block the document (see Added). Dialogs that ask a question stay modal.

### Fixed

- All apps: dragging a scroll bar keeps hold of it when the mouse leaves the bar (#39); drop-down lists are sized by their content.
- .docx: vertical text uses the font's vertical forms (`vert`/`vrt2`) for punctuation, brackets, quotation marks, units and symbols, and turns characters that have none by 90 degrees as Unicode (UAX #50) specifies; text being composed with an input method is drawn vertically in its color; line spacing set as a multiple of a large font size follows the multiple (#54, #60).
- .xlsx: Filter on a sheet of about 40,000 rows no longer freezes (#37, #49); changing a spill of a million cells no longer hangs, and `SEQUENCE` checks its size limits before allocating (#44); `TAKE` and `IF` keep the reference they return, and `TAKE` evaluates its input once (#45, #50); `LAMBDA` accepts an optional last parameter such as `[b]` (#46); Trace Precedents arrows no longer remain on other sheets (#42); headers and cells stay aligned far from the origin when zoomed (#47); furigana rows keep room for the text and can be edited again (#40); editing a cell range keeps the data validation rules outside it; renaming a sheet by double-click needs both clicks on the same tab, also after the tabs scrolled.
- .pptx: text in rotated shapes with two or more lines rotates about the center of the whole shape, so lines no longer collapse or overlap at 90, 180 and 270 degrees (#48); the Zoom and Float entrance animations use the right preset numbers, and Microsoft PowerPoint's own Zoom (preset 53) is read as Zoom, not Fade (#62); a new layout drops empty placeholders it has no counterpart for and keeps filled ones (#62); the slide background is inherited from the layout and master, white when none is set, and `useBgFill` shapes take the slide background (#62); the glow of text starts at the outside edge of the glyph outline (#62); "Start from Presenter View" no longer crashes with several displays (#51).
- Cropped pictures keep the resolution they need instead of looking blurred (#55).
- Windows: bold and italic that DirectWrite simulates are kept in PDF export and printing (#57).
- Shapes and charts keep their native drawing and chart editing data across saves.

## [0.8.4] - 2026-10-23

### Added

#### All apps

- Closing a window with unsaved changes asks whether to save them — with the window's close button, ⌘W / Ctrl+W (File > Close) and Quit, in .docx, .xlsx and .pptx files and in new files. Save writes the file first (a new file asks where), and Cancel keeps the window (#27).
- Open in Microsoft Office: a title-row button opens the saved file in Microsoft Word, Excel or PowerPoint, asking where the app is when it is not found (#26).
- Dark mode: when the system is dark, the window frame (title row, menus, toolbar, panels, settings, dialogs) is drawn dark and follows changes at once; the document stays white, as in Microsoft Office. The web version follows the browser's setting.
- Settings: "Always show scroll bars".
- Save As offers the file types in the dialog (macOS and Linux): .docx, .dotx, .odt; .xlsx, .xltx, .xls, .ods, .csv, .tsv; .pptx, .ppsx, .potx, .odp. A typed extension is kept.
- Save and open OpenDocument text (.odt), and save OpenDocument presentations (.odp).
- Menu search: a toolbar button and Help > Search Menus find any menu command; the search list can be used with the keyboard (↑↓, PageUp/PageDown, Enter).
- A Window menu: the open windows, Arrange All and Cascade.
- The font size in the toolbar is a box you can type into, with a drop-down list of sizes.
- Text fields have a clear (✕) button; long menus and submenus scroll, with arrows at the top and bottom and a scroll bar.
- Shapes and text boxes in .docx, .xlsx and .pptx files: the same in-place text editing everywhere (caret, selection, input methods, Undo per typing session), eight resize handles and a rotation handle, Esc cancels a drag, Shift+click selects several shapes, and formatting (bold, italic, underline styles, alignment, indents, Clear Formatting) applies to all the selected shapes. Corner handles of pictures keep the aspect ratio.
- Color choices in menus are shown as color palettes instead of color names.
- macOS: double-clicking the title row zooms or minimizes the window as set in System Settings.
- Printing on Windows and Linux: the document is written to a PDF and opened in the system's PDF app (also Mail Merge) (#19).
- The About window shows the ibisOffice logo.

#### Documents (.docx)

- Double-click a text box to edit its text in place; the look before and after editing matches. The mouse pointer changes over the handles and the frame.
- The text box panel applies changes as you type (no Apply button), follows the selected or dragged box, and has a line style drop-down with pictures. Newly inserted text boxes are centered in the column.
- The toolbar has Fill Color and Line Color for the selected shape; bullets, numbering, checklists and Clear Formatting work in text boxes.
- Microsoft Word for Mac shortcuts: ⌘⇧D (double underline), ⌘⇧W (words only), ⌘⌥F (footnote), ⌘⌥E (endnote), ⌘⇧L (bullets).
- Menu commands that did nothing are connected: Page Setup, Dictionary, Accessibility and Full Screen. View modes are grouped in a View Mode submenu.
- Fields KEYWORDS, LASTSAVEDBY, NUMCHARS, NUMWORDS and REVNUM show their values.
- `w:fitText` (fit text to a width) is read, drawn and saved.
- The default zoom is 141%.

#### Spreadsheets (.xlsx)

- The Select All button at the top-left corner of the headers selects every cell (#31).
- Spill ranges: an outline and shadow around the spill range, a dashed outline for #SPILL!, and the formula shown greyed in the formula bar for the other cells of the range (#24).
- Drag the border of a selection to move cells, or hold Option to copy them, with Microsoft Excel's pointers and its question before overwriting cells (#11).
- Paste Options after pasting (formulas, values, formats, no borders, transpose, paste link and more; one Undo), and a Paste Special dialog.
- Insert Function and Function Arguments (fx, ⇧F3): search functions by name or description, see the result as you type the arguments.
- Tools > Word Count and Thesaurus; Recommended Charts, and every chart type in Insert > Chart.
- The right pane shows the attributes of what is selected (cells, a chart or a shape) instead of tabs; shape values apply as you type. New text boxes have a light yellow fill and a thin black line.
- The status bar's Average, Count and Sum stand at the right, next to the zoom.
- Menus are tidied into submenus (Insert, Delete, Sheet, Comments, View Mode); the sheet list is taller and scrolls; sheet tab colors are drawn under the name.
- Page Break Preview: manual page breaks as a blue line and "Page N" watermarks; the pages follow manual breaks (#22).
- Split view: scroll bars in each pane, and the pane follows the active cell.
- Cell pattern fills use Microsoft Excel's 17 tiles; printed underlines match Microsoft Excel's thickness and position.

#### Presentations (.pptx)

- Right-click menus for the Link, Header and Footer, Notes and Handouts, and Properties panels.
- Pie charts: exploded slices (`c:explosion`).
- The 74 built-in table styles are drawn as Microsoft PowerPoint draws them (tints and shades, banding, first/last column, total row, lines).
- Text kerning (`kern`) is applied.
- Picture outlines are centered on the picture's edge and can be dashed.

#### Charts (all formats)

- Trendlines in the legend; legends wrap to one column when they do not fit.
- Two-level category axes, dashed series lines, gridlines and axes (`a:prstDash`), the value axis title's direction, plot area borders, data label boxes, `tickLblPos=low`, error bars and data tables.
- Charts without cached data read the values from the cells.

#### Web version

- Close and Download buttons, turned on by start options, which tell the embedding page by events and `postMessage`.
- `view=1` opens the document read-only, with the menu bar and toolbar shown.

#### Command line

- `--read-only` is documented in the command-line options.

### Changed

- ⌘W / Ctrl+W closes the window in every format instead of showing the start window; the app ends with its last window. The start window closes with ⌘W too.
- The right pane's title-row button shows whether the pane is on screen and is disabled in a .docx file while no panel is open. The left pane's button is called "Navigation".
- Windows and Linux: shortcuts are shown as Ctrl, Shift and Alt instead of macOS symbols (#28).
- Checkboxes and radio buttons have one look across the app; panels keep their action buttons visible at the bottom.
- .xlsx: Quick Analysis no longer appears on selecting cells; .docx: the floating mini toolbar no longer appears on selecting text.
- Column widths and row heights follow the desktop Microsoft Excel for Windows (digit widths measured as Microsoft Excel does).

### Fixed

- .docx: body text no longer overlaps a header taller than the top margin (#10). Text box placement and the panel following the box (#14).
- .docx layout, compared with Microsoft Word on real documents: line heights of Yu Gothic and MS fonts, the document grid, character spacing, Latin character widths as Microsoft Word measures them, punctuation compression and hanging punctuation, justification, floating tables (placement, wrapping, splitting across pages, in table cells), tables wider than the page, columns, vertical text in merged cells, headers and footers with empty paragraphs, superscripts and footnote line spacing, kerning with Japanese text, text box contents (underlines, line breaks, hyperlinks, tables), VML pictures and shapes, Wingdings symbols, and font names saved in the wrong encoding.
- .xlsx: a date or formula typed into a cell formatted as Text stays text, also when pasted (#13). A crash when switching sheets with Japanese text after `#` in a formula (#21). CSV dates and multi-line cells, row heights while editing, and column AutoFit (#17). Conditional formats that use defined names (#23). The sheet list scrolls in workbooks with many sheets (#20). Page Break Preview and printing closer to Microsoft Excel: page sizes, pictures without a transform, charts and shapes on the pages (#22). Wrapped numbers fill with `#`, 3D chart walls, all-zero value axes, scatter charts, embedded OLE pictures, headers and footers with line breaks and `_xHHHH_`, page numbers across sheets.
- .pptx: a shape whose shadow was removed (an empty effect list) no longer gets the theme's shadow (#16). Background fills from the theme, tables without a style, picture fills with crop, tile, transparency and recoloring, CMYK JPEGs, EMF pictures, text shadows and glow, text outlines, hidden slides in export, bullets in points, numbered bullets, rotated text near the slide edge, pictures with transparency casting shaped shadows, and fonts with weight names such as "Segoe UI Semilight" being reported as missing (#30).
- macOS: bold and italic for Japanese fonts without those faces, also in PDFs (#18). A crash on quit when releasing the Touch Bar (#17; thanks to uchidama). A crash when the open or save panel could not be created.
- Windows: paths no longer start with `\\?\`; Japanese sort order; printing on Windows 11 in Parallels (#19).
- Memory: opening a 1,048,576-row CSV uses 4.1 GB instead of 7.0 GB; PDF export of large workbooks is faster and of presentations uses less memory.

## [0.8.3] - 2026-10-18

### Added

#### All apps

- A desktop app for Linux (64-bit x86_64; Ubuntu 20.04, Debian 11 or later): `ibisOffice-<version>-Linux.AppImage`. It needs no installation and no FUSE: at the first start of each version it unpacks itself into `~/.cache/ibisOffice/app/`, and starts from there afterwards.
  - At its first start, ibisOffice offers to add itself to your list of apps; it then also appears under "Open With Other Application" for .docx, .xlsx and .pptx files.
  - Automatic update on Linux: the new AppImage is checked against its SHA-256 and takes the place of the one you run. The log is `~/.local/state/ibisOffice/updater.log`.
  - Exporting to PNG and PDF from the command line (`--export`) works on Linux too.
  - Where Microsoft Office's fonts are not installed, fonts with the same widths are used: Liberation (Times New Roman, Arial, Courier New), Caladea (Cambria), Carlito (Calibri, bundled) and Noto CJK (Japanese). Kanji are drawn with Japanese glyphs, and text being typed with an input method uses the same font and no longer overlaps.
- Pinch to zoom with two fingers on a macOS trackpad, around the pointer, in .docx, .xlsx and .pptx files (#2).
- Linux and Windows: the title bar has Minimize, Maximize and Close buttons, and you can drag the window by it (#7). On Windows, the ibisOffice icon at the left of the title row opens the system menu; with the menus hidden, the toolbar becomes the title row on Windows and Linux.
- The font list is built from the fonts installed on your computer and the bundled fonts, sorted in Japanese syllabary order, with a "Recent" section, and is faster to open. A font chosen while editing a cell shows at once (#5).
- Spell checking with one shared panel in .docx, .xlsx and .pptx files (body, tables, headers and footers, notes, comments, shapes; Change, Change All, Ignore, Add to Dictionary). The proofing language and the AutoCorrect options are shared too.
- AutoCorrect while typing in all three formats: symbols such as (c), (r), (tm) and -->, capitalizing sentences and days, fixing two initial capitals and Caps Lock, and your own replacements.
- Auto-recovery saves your work regularly in .docx, .xlsx and .pptx files, with a recovery panel and bar.
- Split toolbar buttons where Microsoft Office has them (bullets, numbering, underline with 17 kinds, accounting format with currencies, shading, borders, Merge & Center, AutoSum, New Slide); the left half repeats your last choice.
- Mac keyboard shortcuts while editing text (⌘←, ⌘→, ⌃A, ⌃E and others) and View shortcuts for zoom.
- In the English user interface, font names are shown in English, and new pictures and charts are named "Picture n" and "Chart n".
- A command-line option, `--layout`, now also writes where the text is drawn and whether it overflows its frame (#8).
- Finder's "Open With" offers ibisOffice for .csv, .tsv, .odp, .otp, .ppt, .pps, .pot, .xls, .xlt, .ods and .ots files, and Windows registers ibisOffice for .csv and .tsv; ibisOffice does not take over the default app. The Open dialog shows only the files ibisOffice can open.
- EMF, WMF and EMF+ pictures are drawn (lines, fills, paths, text, bitmaps, clipping), with text in the font's character set (Shift_JIS, Big5, GBK, EUC-KR and Windows code pages).
- The start screen has a "Get involved" panel with a link to GitHub Issues.
- Windows: a new app icon, and version information in the program's Properties.

#### Documents (.docx)

- Mail Merge: address block and greeting line, Match Fields, rules (If…Then…Else, Compare, Skip Record If, Next Record), adding, removing and filtering recipients (several conditions), preview and find, merging to separate files, a range of records, printing and PDF, envelopes and labels, and Check for Errors. The document type is saved.
- Equations: .docx equations (OMML) are laid out and drawn, with built-in equations, accents, limits and binomials, linear, skewed and no-bar fractions, equation AutoCorrect, line breaks and alignment, and editing in place. `Eq` fields are drawn as equations.
- Shapes: draw shapes by dragging (Insert > Shapes), type text in them and format part of it, elbow and curved connectors that stay attached when you move a shape, group and ungroup, vertical text alignment, crop to shape, edit wrap points, and line, gradient, shadow, glow, soft edge and reflection settings. VML shapes from older documents are drawn (rectangles, ovals, lines, paths, fills, shadows, text boxes), and text boxes can be vertical.
- Pictures: Reset Picture, picture styles, corrections, color, transparency, artistic effects, compression settings, SmartArt and signature lines.
- Review: Compare Documents (a new document, tables cell by cell, the 8 compare options), Combine Documents, View Side by Side with synchronous scrolling, a grammar and style checker with its Review panel, the Thesaurus, open passwords, tracked moves (`w:moveFrom`, `w:moveTo`), Next/Previous Footnote and Comment, and Print Markup.
- Comments: the commented text is highlighted, a marker in the margin, and moving between the comment and its text both ways (#1); comment balloons outside the page, replies, and delete confirmation.
- References: Index (XE, Index), Table of Authorities and Table of Contents entries (TC, TA, TOA), citations and bibliography with the Source Manager, AutoText and building blocks, caption numbers with chapter numbers, and outline collapse and expand (saved). Headings can be moved by dragging in the Navigation Pane and with keys.
- Content controls: title, tag, lock, placeholder text, picture controls, building block galleries, repeating sections, groups, legacy form fields and Design Mode.
- Document design: themes, theme colors, theme fonts, effects, style sets, paragraph spacing presets and Set as Default; list styles; drop caps.
- Document templates: Save as .dotx, File > New from Template, attach a template and update styles. Compatibility mode with conversion.
- Text effects: Microsoft Word 2010 outline, glow, shadow and gradient fills, emboss and engrave, shading patterns, wavy borders, ligatures and OpenType features, and numbering in Korean, Chinese and Hindi.
- Pages: multiple pages and book fold, a cover page, a blank page, the Dark Mode page, footnote separators, and printing page ranges, both sides, collated copies and several pages per sheet.
- Insert > Chart, editing chart data and changing the chart type, also for charts already in the document.
- Editing: AutoFormat as you type (smart quotes, automatic bullets and borders), editing in several areas at once, drag-and-drop editing, picture bullets, Draw tab (pens, highlighter, eraser, lasso, ink to shape), Immersive Reader, ScreenTips, and Microsoft Word's keyboard shortcuts.
- Files: "Always create backup copy", auto-recovery interval, embedding fonts, Inspect Document and the Compatibility Checker, Open and Repair, master and subdocuments, and saving as text, RTF, Microsoft Word 97-2003 (.doc), HTML, OpenDocument and PDF.

#### Spreadsheets (.xlsx)

- Open Microsoft Excel Binary Workbooks (.xlsb) and password-protected Microsoft Excel 97-2003 workbooks (.xls); save as Microsoft Excel 97-2003 workbooks (.xls, with comments and pictures) and OpenDocument (.ods). Open and save .ods charts, shapes, pictures, conditional formats, data validation and comments.
- Charts: Waterfall, Histogram, Pareto, Funnel, Box & Whisker, Treemap and Sunburst, also from Microsoft Excel files, with their format settings; 3D column, line, pie, area and bubble charts with 3D rotation; radar, surface, stock, combo and bar/pie-of-pie charts; chart sheets and charts that follow cell edits, row and column changes and sheet renames. Charts in older .xls files are read. Change Chart Type, Quick Layout and Switch Row/Column.
- Slicers and timelines (insert, settings, styles, report connections, date grouping), Form Controls (10 kinds, with a properties panel and Design Mode), SmartArt, pictures in cells, screenshots, and removing picture backgrounds.
- PivotTables: recommended PivotTables, 13 styles, report layouts, banded rows and columns, subtotals, blank rows, repeat item labels, change data source, drill buttons, GETPIVOTDATA and PivotCharts.
- The Solver (Simplex LP, GRG Nonlinear, Evolutionary, with answer, sensitivity and limits reports), the Data Analysis tools (Data > Data Analysis…, 19 tools, with chart output) and Forecast Sheet (FORECAST.ETS with seasonality).
- Query Editor: applied steps, types and locales, column and row operations, split and merge, replace, pivot and unpivot, group, merge and append queries, custom and conditional columns, parameters, M code, and blank queries. Text/CSV import with fixed width, a new sheet and a table preview.
- Page Layout view with rulers, headers and footers you type directly, and column and row headings on each page.
- IMAGE function (pictures from a URL), structured references shown as `[@Column]`, LINEST and LOGEST statistics, BESSELI/J/K/Y, real random numbers (RAND, RANDBETWEEN, RANDARRAY), CELL information, and function category submenus. All 23,224 function test cases match Microsoft Excel (financial, statistical, engineering, lookup, math, text, information and more).
- Links to other workbooks: a bar at startup (Update Values, Edit Links), changing the source, and formulas that point to another workbook add the link.
- Large sheets: opening a 121 MB CSV with 1,048,576 rows takes 4.6 seconds instead of 62.9; changing number formats and AutoFit columns are many times faster; moving, PageDown and editing work up to row 1,048,576, with a row header that widens with the number of digits. The grid grows as you scroll past the used area.
- Editing: Insert and Delete Cells in one dialog, Paste Special with options (⌘⌥V), copying and pasting several ranges, deselecting with ⌘-click, Pick from Drop-down List, Flash Fill, fill in four directions, Find and Replace options, row and column size dialogs, double-click a row border to AutoFit, more Freeze Panes options, window splitting, and Text to Columns with column formats.
- Draw tab: pens, highlighters, pen effects, eraser, lasso selection and ink to shape. Sparklines with markers, axes and colors; conditional formatting presets; tables with total row drop-downs; print area tools; comments and notes in the right-click menu.
- Options: AutoCorrect, error checking, Save, Trust Center and the Quick Access Toolbar; Export > Without Macros.
- Microsoft Excel 2010 data bars and icon sets are read and drawn. Number formats follow the locale in `[$-…]` (month and day names in German, French, Spanish, Italian, Portuguese, Korean and Chinese).

#### Presentations (.pptx)

- Open Microsoft PowerPoint 97-2003 presentations (.ppt, also password-protected) and OpenDocument presentations (.odp, .otp), and save as .odp. Animations, shadows, numbered bullets and cropped pictures in .ppt files are read, and .odp animations are read and written.
- Equations: Insert > Equation… with linear UnicodeMath and LaTeX, laid out in 2D as in Microsoft PowerPoint (fractions, roots, matrices, functions, limits, accents, equation arrays), with a live preview and editing inside an equation.
- Outline view: edit text, change levels, move and merge slides, and select several lines.
- Notes and Slide Master: the Notes pane has an on/off button and a close button, panes are resized by dragging, and the Notes Master and Handout Master are edited and saved. Slide thumbnails, the slide canvas, shapes, tables, pictures, charts and text have fuller right-click menus.
- Draw tab: pens, pencil, highlighters, pen effects, eraser, ink to shape, text and math, Ink Replay, and the Ruler.
- WordArt: 41 kinds (text warp presets), drawn as in Microsoft PowerPoint. 3D bevels, 3D rotation and depth, curve handles in Edit Points, connector glue, and the 140 preset color names.
- SmartArt: insert presets, convert bullets, add and remove items, the text pane, layouts, color styles, and animation by element.
- Animations: by word and by letter, chart animation by series and category, group effects, Spin and Grow/Shrink in the slide show, and Morph with words, letters and colors.
- Pictures: color effects, crop to shape, tiles, artistic effects (22 kinds), background removal, Photo Album and screenshots. Themes: save .thmx and theme effects. Compare and merge presentations, embedded fonts, Zoom and high contrast view, audio recording and media compression.
- Chart types Box & Whisker, Treemap, Sunburst, Waterfall, Pareto and Funnel, with data labels, axes and fills.

### Changed

- .docx and .pptx: 100% zoom now shows 1 pt as 1 px, the same as Microsoft Office for Mac.
- .xlsx: the formula bar works like Microsoft Excel's (a cell with line breaks shows one line; ▼ expands it to four lines). The zoom percentage in the status bar is one button, and the Fit button is removed. Zooming out with the wheel is faster.
- .xlsx: the cell editing box is filled with the cell color, shows no green selection border, and keeps the cell's alignment.
- .xlsx: chart axes follow where they cross (`crosses`, `crossesAt`), and date axes thin out and rotate their labels as Microsoft Excel does.
- .pptx: backgrounds and theme colors changed in Slide Master, Notes Master and Handout Master view are saved back to the file.
- Printing and PDF export: text larger than 32 pt is not drawn when it is more than 1.3 times the row height, as in Microsoft Excel.
- On macOS, the Start, Undo and Redo buttons no longer overlap the window buttons.
- The version is 0.8.3 on every platform (macOS, Windows, Linux and the web version).

### Fixed

- .xlsx: a cell with many line breaks (for example in a large CSV file) is no longer drawn over the toolbar and the formula bar while you edit it, and its row stops at the maximum height. Merged cells keep their size while editing (#6).
- .xlsx: pressing Enter while editing confirms the cell and moves to the next one; a long pasted text stops at the maximum row height (409.5 pt); lines in the editing box stack vertically.
- .xlsx: the font list is no longer drawn black. Dragging a row border stops at the maximum height. Moving the caret no longer shifts the surrounding text (.docx, .xlsx and .pptx).
- .xlsx: rows whose height is not set no longer grow for wrapped text in merged cells; CELL("filename") and CELL("address") work per workbook; AutoFilter, page breaks and protection in .xls and .xlsb files are read. Files saved with pivot grouping, sparklines, new error types, phonetic settings, SVG pictures and custom views open in Microsoft Excel without repair.
- .docx: borders, text boxes, glow, line spacing and numbering characters (Korean, Chinese, Hindi) are closer to Microsoft Word's layout. Saving a new header with a table no longer fails.
- .pptx: the cloud shape is drawn correctly (#4). Slides pasted from other presentations no longer carry custom XML, and 3D rotation angles are saved in a range Microsoft PowerPoint accepts. Picture tiles, gradient paths and text on a circle are closer to Microsoft PowerPoint. Files with SmartArt, transition sounds and custom shows open in Microsoft PowerPoint without delay or errors.
- Web: a build error in the playground is fixed; the sample date format is corrected.
- Linux: window buttons and dragging work with client-side title bars; build errors on Linux and Wayland are fixed (#3).

## [0.8.1] - 2026-10-12

### Added

- A desktop app for Windows (64-bit): `ibisOffice-0.8.1-Windows.zip`.
- Automatic update (macOS and Windows). At startup, ibisOffice checks for a newer version, downloads it and asks whether to update. A separate program, `ibisOfficeUpdater`, replaces the app and opens the new version again. If the new version does not start, it puts the old version back.
  - The new macOS app is installed only if it is signed by ibis inc. and notarized by Apple. On Windows, the download is checked against its SHA-256.
  - If an update fails, a button opens the download page.
  - Each step of an update is written to a log (`~/Library/Logs/ibisOffice/updater.log` on macOS, `%LOCALAPPDATA%\ibisOffice\Logs\updater.log` on Windows). Help > Show Update Log opens it.
  - Settings: "Check for updates at startup" (on by default).
  - After two failed attempts at the same version, ibisOffice stops offering that version and asks you to download it again.
- Color palettes, as in Microsoft Office (theme colors and standard colors), for the text, fill, highlight and border colors in .docx, .xlsx and .pptx files.
- Split toolbar buttons for colors: the left half applies the color you used last, and the ▼ opens the palette.
- .xlsx: a new Format Cells pane.
  - Number, Alignment, Font, Border, Fill and Protection are groups that you open and close.
  - Number formats, horizontal and vertical alignment, text direction, line styles and colors are drop-down lists. Each color in a list is shown as a swatch.
  - The font size has − and + buttons. Bold, Italic, Underline and Strikethrough are toolbar buttons.
  - Borders work as in Microsoft Excel: presets (None, Outline, Inside), a button for each edge and diagonal, and a preview cell. Click an edge of the preview to add or remove a line.
- .xlsx: spell checking (Tools > Spelling), with the same panel as for presentations (.pptx).

### Changed

- .pptx: the right pane starts closed when you create a presentation or open a .pptx file.
- .xlsx: the first time you open the right pane in a workbook, it shows the Format Cells tab.
- .xlsx: File > New > New from Template… is now the last item.
- .xlsx: "Open and Repair" is now "Repair Damaged Workbook…". It is unavailable when there is no workbook that failed to open.
- The Settings and About windows open centered on the window they were opened from, on the same display.
- Menus no longer show submenus that have nothing in them. The Format menu's text, alignment, spacing, bullets and borders submenus now have the same commands as the toolbar. In .pptx files, Align, Center on Page, Distribute and Effect Options are shown dimmed when nothing is selected.

## [0.8.0] - 2026-10-12

The first public release.

### Added

- Open, edit and save .docx, .xlsx and .pptx documents, drawn on the GPU to look as they do in Microsoft Office.
- A desktop app for macOS 11 or later (Apple silicon).
- A web version that runs in the browser with WebAssembly and WebGPU, with nothing installed and no files uploaded: [playground](https://ibisjp.github.io/ibis-office/).
- The user interface in English and Japanese.
- Dual licensing: AGPL-3.0-only, or a commercial license from ibis inc.

[Unreleased]: https://github.com/ibisjp/ibis-office/compare/v0.8.14...HEAD
[0.8.14]: https://github.com/ibisjp/ibis-office/compare/v0.8.13...v0.8.14
[0.8.13]: https://github.com/ibisjp/ibis-office/compare/v0.8.12...v0.8.13
[0.8.12]: https://github.com/ibisjp/ibis-office/compare/v0.8.11...v0.8.12
[0.8.11]: https://github.com/ibisjp/ibis-office/compare/v0.8.10...v0.8.11
[0.8.10]: https://github.com/ibisjp/ibis-office/compare/v0.8.9...v0.8.10
[0.8.9]: https://github.com/ibisjp/ibis-office/compare/v0.8.7...v0.8.9
[0.8.7]: https://github.com/ibisjp/ibis-office/compare/v0.8.6...v0.8.7
[0.8.6]: https://github.com/ibisjp/ibis-office/compare/v0.8.5...v0.8.6
[0.8.5]: https://github.com/ibisjp/ibis-office/compare/v0.8.4...v0.8.5
[0.8.4]: https://github.com/ibisjp/ibis-office/compare/v0.8.3...v0.8.4
[0.8.3]: https://github.com/ibisjp/ibis-office/compare/v0.8.1...v0.8.3
[0.8.1]: https://github.com/ibisjp/ibis-office/compare/v0.8.0...v0.8.1
[0.8.0]: https://github.com/ibisjp/ibis-office/releases/tag/v0.8.0
