# OASYS の字の対応（#375）

`crates/ibis-formats/src/oasys.rs` が読む、OASYS の文書の字の対応のデータ。Rust のソースに表を書き写さず、ここのファイルを読み込んで使う（AGENTS.md）。

## JIS0208.TXT（Unicode の JIS X 0208 の対応表）

- 出どころ：https://www.unicode.org/Public/MAPPINGS/OBSOLETE/EASTASIA/JIS/JIS0208.TXT （2026-12-08 に取得。表の版 2.0、2015-12-02）
- SHA-256：`1c571870457f19c97720631fa83ee491549a96ba1436da1296786a67d8632e87`
- ライセンス：Unicode License V3（SPDX：Unicode-3.0、AGENTS.md の許可の一覧にある）。本文は `LICENSE-UNICODE.txt`（https://www.unicode.org/license.txt 、2026-12-08 に取得）。
- 改変していない。使うのは 2 列目（JIS X 0208 の符号）と 3 列目（Unicode）だけ。
- 使い道：OASYS オンライン形式（`.oas`）の 2 バイトの字のうち、JIS X 0208 の範囲の符号（連絡板 d-375 A）。

## observed.tsv（富士通の独自の符号で、実物で見た字）

富士通の独自の符号は、公開の対応表が無い。ここには、実物のファイルの中の位置から何の字か分かったものだけを書く（連絡板 d-375 A）。ほかの独自の符号は U+FFFD（�）で出し、数を数える。

- 列：`form`（`oa2`＝OASYS/Win の結合形式、`oas`＝OASYS オンライン形式）、`code`（2 バイトの符号、16 進）、`char`（字）、`seen`（どの実物のどこで見たか）。
- 見た実物：TONAMI Software Group の公開の OASYS/Win 文書 `prty001.oa2`（SHA-256 `ba78f49d…2a72`）と `prty002.oa2`（`70ec3b04…867c`）、https://mfe.sakura.ne.jp/cg/girl_oas.html から。再配布の条件が分からないので、リポジトリには入れない（`test/github-issue/375/real/` に各自で取る。そのときだけ走る試験がある）。
- 最初の 8 つ（FC9F〜FCA6）は、両方のファイルで、枠の上の辺・下の辺・左右の辺・四隅に必ず同じ符号が来ることから決めた（2026-12-08、`tasks/scratch/375/oa2.py` で両方を確かめた）。
- 追加の 53 つ（EDDF〜EDF1・EE5B〜EE7D・EE81〜EE8B・EE90・EE9C〜EE9D・EEDF〜EEF7、K0255、2026-12-12）は、非公開テストコーパス `test/corpus/oasys/` の `.OA2` 実物 16 件（主にキーボード配列表 `keymap.OA2` 等。再配布条件未確認のためリポジトリには入れない）において、各セルの上下左右の接続線種（細線・太線・二重線）の幾何学的配置から一意に確定した罫線符号だけを登録している。幾何学的に一意決定できない外字・記号（`EC40`〜`ECDE` 等）は登録せず U+FFFD として計数する。
- 他のプロジェクトのコードや表（OASYS_SJIS_Converter など、ライセンスの表示を確かめていないもの）からは、字を取っていない。

## 足すとき

実物で、位置や前後の文から何の字か言えるものだけを `observed.tsv` に足し、`seen` にファイルと場所を書く。推測や他のソフトの表から足さない。
