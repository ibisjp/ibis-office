# Word が入っていない書体の代わりに描く書体（名前の対応）

`word-name-stand-ins.tsv` は、Word の文書の run が、Word の PC に入っていない書体の名前を指しているときに、Word が代わりに描く書体の表です。1 行が 1 つの名前です。列は次の 3 つです。

- 文書に書かれた名前
- Windows の Word が描いた書体（PDF の書体の名前から引いた書体の名前）
- Mac の Word が描いた書体。`itself` は、macOS に入っているその書体そのもので描いたこと

## 決まり

- Word は、代わりの書体を名前で決めている。文書の書体の表（fontTable.xml）の `w:panose1`・`w:family`・`w:pitch`・`w:sig` では決めていない。
  - Myriad Pro と Futura は、panose1・family・pitch を明朝体（roman）、等幅（modern・fixed）、筆記体（script）、Segoe UI と同じ値の 4 通りに変えても、Segoe UI と Century Gothic のままだった。
  - 表に無い名前（Zzq Sans、Minion Pro）は、Segoe UI と同じ panose を書いても、今までの決まりどおりだった（family が roman なら Cambria、それ以外は Calibri、書体の表に無ければ Cambria。`shape_view::word_missing_stand_ins`）。
- この対応は Word が持っている。Windows の GDI（`CreateFont` は、どの名前でも ＭＳ Ｐゴシックを返した）、Windows の FontSubstitutes、Office のクラウドの書体の一覧（`%LOCALAPPDATA%\Microsoft\FontCache\4\Catalog\ListAll.Json`）には無い。
- 書体の表の `w:altName` があって、その書体が入っていれば、`w:altName` を先に使う（Myriad Pro に altName Times New Roman を書くと Times New Roman、Geneva に Courier New を書くと Courier New）。
- 太字・斜体は、run の太字・斜体のまま、代わりの書体の太字・斜体で描く（Myriad Pro の太字は Segoe UI Bold、斜体は Segoe UI Italic）。

## 表に入れた名前

- 名前の出どころ：#400 のベンチ（neurotic_docx_bench の DOCX 1000 件）と、DrK の再現ファイル（`work/corpus/drk/in/docx/`）の `w:rFonts` の ascii・hAnsi と、テーマの `a:latin` に出てくる名前 242 個を全部測った。推測では足していない。
- 入れたのは、次の全部に当てはまる名前（36 個）。
  - Windows の Word が、その名前とは別の書体で描いた。
  - 描いた書体が Windows に入っている書体である（Word がクラウドから取ってきて描いた書体、例えば Montserrat・Ubuntu・Aptos Narrow は入れない。その書体そのものなので、代わりではない）。
  - 描いた書体が Cambria・Calibri ではない（表に無い名前の決まりと同じになるため）。
  - 名前が、この PC に入っている書体の別の面（Arial Black、Segoe UI Semibold など）ではない。
  - 名前に漢字・かな・ハングルを含まない（東アジアの書体の決まりは別にある）。
- FangSong_GB2312 は、「Nnnn Hamburgefonstiv」の probe では SimSun、文の probe（下の G1）では Cambria で、測りが揃わなかったので入れていない。
- 測ったときに、名前の後の CSS の並び（`Helvetica, Arial, sans-serif`）は、コンマの前の名前で引く（`ibis_doc_model::flow::typeface_before_comma`）ので、表には入れていない。

## 測り方

- probe：段落ごとに 1 つの名前を run の `w:rFonts` の ascii・hAnsi に書き、「Nnnn Hamburgefonstiv」を 10pt で置いた DOCX。書体の表（fontTable.xml）は入れない。作り方は `tasks/scratch/k0192-names/`（コミットしない）と同じで、名前を変えれば作り直せる。
- Windows の Word：Microsoft 365 の Word 16.0.20625（Windows 11）。`scripts/corpus/office_truth_win.ps1 -BesideOthers` で PDF に書き出した（2026-12-19）。
- 描いた書体：PDF の書体の PostScript の名前を、Windows の書体のファイル（`C:\Windows\Fonts`、ユーザーの書体、Office の private の書体、Office のクラウドの書体）の name 表（id 6 から id 16・id 1）で書体の名前に直した。
- Mac の Word：Word for Mac 16.115.3 で、同じ名前を並べた probe（`test/fixtures/k0192-mac-probe/G1-name-stand-ins.docx`）を PDF に書き出した（2026-12-19、`mac-result.md` の 6 節）。
  - macOS に入っている書体（Helvetica Neue・Helvetica Neue Medium・Geneva・Lucida Grande・Palatino・Baskerville・Avenir Book・Arial Unicode MS）は、その書体で描いた（`itself`）。
  - Windows の書体 `Copperplate Gothic Light` は macOS に入っていないため、bench の `a9799c1c12` の Word for Mac（macOS 26.6.2）の PDF で macOS 同梱の `Copperplate`（太字指定時は `Copperplate-Bold`）で描かれたことを確認した（Windows は `itself`）。
  - Courier と New York は、macOS に入っているのに、Courier New と Times New Roman で描いた。なので Mac では、この表を、入っている書体より先に引く（`typeface_lookup::word_name_stand_in_over_installed`）。Windows の Word は、入っていない名前でしか測っていないので、入っている書体を先に使う。
  - ほかの名前は、Windows と同じ書体で描いた（Gnn の x の差は 0.2pt 以内）。

## 使う所

- `typeface_lookup::word_name_stand_in`：この表を読む、ただ 1 つの所。
- 描く書体：`shape_view` の `family`（Word の文書で、名前の書体も `w:altName` の書体も入っていないとき）。
- 行の高さ：`flow_layout` の `alt_typeface`（`w:altName` と同じく、代わりの書体の行を使う）。
