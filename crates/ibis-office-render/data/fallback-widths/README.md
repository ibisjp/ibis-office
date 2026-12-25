# 入っていない書体の字の幅（fallback-widths）

PC に書体が無く、別の書体で代わりに描くときも、行を Office と同じ所で折り返すための、字の送り（幅）の表。`crates/ibis-office-render/src/fallback_widths.rs` の `fallback_advance_table` が読み、文書・表計算・プレゼンテーションの 3 つの画面の配置が同じ表を引く。

## aptos_advance.tsv（Aptos）

- 何の値か：Aptos の 4 面（標準 Regular、太字 Bold、斜体 Italic、太字斜体 Bold Italic）の、BMP の字ごとの送り（`hmtx` の advance width、フォント単位、unitsPerEm 2048）。書体のファイルの `cmap` にある字だけ。
- 持たないもの：字の形（グリフ）、そのほかの書体のデータ。書体のファイルはリポジトリにもアプリにも入れない。アプリは PC の Aptos のファイルを読まない（表の数値だけを使う）。
- 出どころ：Microsoft 365 のクラウド書体 Aptos の版（version）`Version 2.01;O365`。Windows の PC（Windows 11 Pro、Microsoft 365 の Office 16.0.20625）で Office が `%LOCALAPPDATA%\Microsoft\FontCache\4\CloudFonts\Aptos` に置いた 4 つのファイルから、2026-12-20 に読んだ。
- 作り方：`python -X utf8 scripts/gen-fallback-advance.py Aptos`（fontTools で `cmap`・`hmtx`・`head` を読む）。手で直さない。
- 形：`@font <名前> <unitsPerEm>` の節（`Aptos`・`Aptos Bold`・`Aptos Italic`・`Aptos Bold Italic`）ごとに、送りが同じ連続した字を 1 行 `<最初の 16 進>[-<最後の 16 進>]<TAB><送り>`。送りが 1 em のときは送りの欄を省く（`src/malgun_advance.tsv` と同じ形）。
- 決めたこと：ユーザーの答え（連絡板 d-400-aptos-widths の A、2026-12-20）「Aptos の標準・太字・斜体・太字斜体の字の幅の数値だけを、入っていない書体の幅の表のデータに足す。字の形は持たない、ファイルは読まない、出どころを README に。」（K0192、#400）
- 試験：`crates/ibis-office-app/src/tests/docx/k0192_aptos_widths.rs`（設計 `tasks/doc/test-design/K0192-aptos-widths.md`）。

## cambria_advance.tsv（Cambria）

- 何の値か：Cambria の 4 面（標準、太字、斜体、太字斜体）の、BMP の字ごとの送り（`hmtx` の advance width、フォント単位、unitsPerEm 2048）。書体のファイルの `cmap` にある字だけ。形は `aptos_advance.tsv` と同じ。
- 持たないもの：字の形（グリフ）、そのほかの書体のデータ。書体のファイルはリポジトリにもアプリにも入れない。アプリは PC の Cambria のファイルを読まない（表の数値だけを使う）。
- 出どころ：Windows の書体のファイル `cambria.ttc`（中の Cambria。同じファイルの Cambria Math は使わない）・`cambriab.ttf`・`cambriai.ttf`・`cambriaz.ttf`（版 `Version 6.98`・`Version 6.99`）。Windows の PC（Windows 11 Pro）の `C:\Windows\Fonts` から、2026-12-20 に読んだ。
- 作り方：`python -X utf8 scripts/gen-fallback-advance.py Cambria`。手で直さない。Aptos の表を同じ道具で作り直し、数値の行が 1 バイトも変わらないことを確かめた（変わったのは注釈の行の道具の名前だけ）。
- 使う所：Mac だけ。Office for Mac は Cambria を自分の中に持ち、Mac には無い。Windows は書体を持つので使わない。Linux と Web は、試験の設計の R6（今のまま）に従って使わない。
- 決めたこと：#400 の Mac の 2。ユーザーが 2026-12-20 に、Aptos（連絡板 d-400-aptos-widths の A）と同じ形で進めてよいとした。
- 試験：`crates/ibis-office-app/tests/issue400_mac_b_cambria_widths.rs`（設計 `tasks/doc/test-design/issue-400-B.md`）。

## segoe_ui_advance.tsv（Segoe UI）

- 何の値か：Segoe UI の 4 面（標準、太字、斜体、太字斜体）の、BMP の字ごとの送り（`hmtx` の advance width、フォント単位、unitsPerEm 2048）。書体のファイルの `cmap` にある字だけ。形は `aptos_advance.tsv` と同じ。
- 持たないもの：字の形（グリフ）、そのほかの書体のデータ。書体のファイルはリポジトリにもアプリにも入れない。アプリは PC の Segoe UI のファイルを読まない（表の数値だけを使う）。Segoe UI Light・Semilight・Semibold・Black、Segoe UI Symbol・Emoji・Historic は別の書体なので入れない。
- 出どころ：Windows の書体のファイル `segoeui.ttf`・`segoeuib.ttf`・`segoeuii.ttf`・`segoeuiz.ttf`（版 `Version 5.72`）。Windows の PC（Windows 11、`ver` は 10.0.26300）の `C:\Windows\Fonts` から、2026-12-21 に読んだ。
- 作り方：`python -X utf8 scripts/gen-fallback-advance.py "Segoe UI"`。手で直さない。Windows の PC で `--stdout` を付けて回し、表の文字だけを持ってきた（書体のファイルは持ってこない）。同じ道具で Cambria の表を作り直し、1 バイトも変わらないことを確かめた。
- 使う所：Mac だけ。Mac には Segoe UI が無い。Word for Mac（16.118）は Segoe UI を自分の中（`Microsoft Word.app/Contents/Resources/DFonts`）には持たない。Office のクラウド書体として `~/Library/Group Containers/UBF8T346G9.Office/FontCache/4/CloudFonts/Segoe UI/` に取って描く（Aptos と同じ扱い）。2026-12-21 にファイルの名前だけを見て確かめた（ファイルは開いていない）。Windows は書体を持つので使わない。Linux と Web は Cambria と同じく使わない。
- 決めたこと：#400。ユーザーが 2026-12-21 に、Aptos・Cambria と同じ形で足してよいとした。
- 試験：`crates/ibis-office-render/src/fallback_widths.rs` の `segoe_ui_and_lucida_sans_unicode_on_a_mac_only`（4 面の「A」の送り、Mac だけ）と、`crates/ibis-office-app/tests/issue400_mac_segoe_ui_pages.rs`（ベンチの `clean__16e531d5a8` の Segoe UI の行の長さが Word の PDF と 1% 以内。Word と同じ 7 ページになることの試験は、行の高さ（Word は 11pt で 16.92pt、ibisOffice は 14.63pt）が別の原因で違うので、`#[ignore]` で残す）。

## lucida_sans_unicode_advance.tsv（Lucida Sans Unicode）

- 何の値か：Lucida Sans Unicode の標準の面の、BMP の字ごとの送り（`hmtx` の advance width、フォント単位、unitsPerEm 2048）。書体のファイルの `cmap` にある字だけ。書体のファイルは標準の 1 つだけで、太字と斜体は Word（GDI）が標準のファイルから作る。そのため、表は標準の 1 面だけで、太字・斜体・太字斜体の字も標準の送りを引く。
- 持たないもの：字の形（グリフ）、そのほかの書体のデータ。書体のファイルはリポジトリにもアプリにも入れない。アプリは PC の Lucida Sans Unicode のファイルを読まない（表の数値だけを使う）。
- 出どころ：Windows の書体のファイル `l_10646.ttf`（版 `Version 5.01`）。Windows の PC（Windows 11、`ver` は 10.0.26300）の `C:\Windows\Fonts` から、2026-12-21 に読んだ。
- 作り方：`python -X utf8 scripts/gen-fallback-advance.py "Lucida Sans Unicode"`。手で直さない。Segoe UI と同じく、Windows の PC で `--stdout` を付けて回した。
- 使う所：Mac だけ。Mac には Lucida Sans Unicode が無い（Lucida Grande は別の書体）。Word for Mac（16.118）は自分の中に `Microsoft Word.app/Contents/Resources/DFonts/Lucida Sans Unicode.ttf` を持つ。2026-12-21 にファイルの名前だけを見て確かめた（ファイルは開いていない）。Windows は書体を持つので使わない。Linux と Web は Cambria と同じく使わない。
- 決めたこと：#400。ユーザーが 2026-12-21 に、Cambria と同じ形で足してよいとした。
- 試験：`crates/ibis-office-render/src/fallback_widths.rs` の `segoe_ui_and_lucida_sans_unicode_on_a_mac_only`（標準の「A」の送りを、4 面とも引く。Mac だけ）。
