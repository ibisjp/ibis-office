# Marp のテーマのデータ（GitHub #404）

Marp の .md をプレゼンテーション画面で開いたときに選べるテーマ（右ペインの「テーマ」の行）と、その配色・字の大きさ・余白。
Rust のソースには値を書かず、このファイル（`themes.tsv`）を読んで使う（`crates/ibis-formats/src/marp/themes.rs`）。
試験 `issue404_t9_*` が、ここの色の値が `crates/` の `*.rs` に書かれていないことを確かめる。

## 列

| 列 | 意味 |
|---|---|
| name | front matter の `theme:` に書く名前（Marp の組み込みのテーマの名前） |
| label | 一覧に出す名前 |
| dk1〜folHlink | pptx の配色（`a:clrScheme`）の 12 色。dk1＝本文の字、lt1＝背景、dk2＝見出しの字、lt2＝コードの背景、accent1＝リンク・強調 |
| font_px | 本文の字の大きさ（Marp の px。1px＝0.75pt） |
| padding_px | スライドの余白（px） |
| h1_em・h2_em | 見出し 1・2 の大きさ（本文の何倍か） |
| small_px | header・footer・番号の字の大きさ（px） |

## 出どころ

- テーマの名前（default・gaia・uncover）と、その背景・字・強調の色、字の大きさ・余白は、Marp Core（MIT License、https://github.com/marp-team/marp-core の `themes/*.scss`）のテーマに合わせる。
- **未確認（2026-12-08）**：今の値は、担当の記憶による仮の値。Marp CLI・Marp Core を取得する許可（連絡板 ask-404-marp-cli）が出たら、`themes/default.scss`・`gaia.scss`・`uncover.scss` から読んで直し、版とコミットをここに書く。
- accent2〜accent6 は Marp のテーマに無い（CSS の色は 3〜4 色）。pptx の配色を 12 色にするための色で、ibisOffice が選んだもの。
- 他団体のデザインシステム（DADS・GOV.UK・USWDS など）の配色は入れていない（連絡板 d-404-stage1-u の U6、指揮官の案「自社の配色だけ」）。
