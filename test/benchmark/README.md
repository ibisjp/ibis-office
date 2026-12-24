# ベンチマーク用のテストデータ

起動・表示・スクロールのベンチマーク（`scripts/benchmark.sh`）で開く、公開してよい重いファイルです。社名・人名・製品名・数値は、pptx を除いてすべて架空です（実在の会社や製品のデータとは関係がありません）。

| ファイル | 中身 | 作り方 |
|---|---|---|
| `earnings-presentation.pptx` | アイビスの決算説明会資料の英語版（FY2026/12 3Q、2026-11-10、32 スライド、24,418,919 バイト）。2026-12-24 に 2Q 版から替えた。GitHub Pages の playground の見本と同じファイル。README の「速さ」の表は、替える前の 2Q 版（31 スライド、35.9MB）で計った値 | 公開済みの資料から、人や端末を特定できるメタ情報とグラフの元データのブックを取り除いた（`scripts/benchmark-data/scrub_ooxml.py --drop-chart-data`）。アンケートの枠・QR コード・リンクを外した（スライド 32）。使われていないレイアウトの古い表紙の画像を今の表紙に替えた。大きい画像 3 つ（スライド 10・11、表紙のレイアウト）を縮め、埋め込みの書体のうち游ゴシックとヒラギノ角ゴ Pro W3 を外した。スライドの文面にある役員の名前と、公開の URL は資料の内容なので残してある |
| `coffee-chain-sales-report.xlsx` | 架空のコーヒーチェーン「Nimbus Coffee」の日次の売上。商品の分類 4 つ × 地域 8 つ × 販売経路 2 つ（店舗・オンライン）の売上・注文数・客単価のシート 17 枚（2020-01-01〜2026-07-31、2,404 行）と、生データのシート 4 枚（日付 × 販売経路、4,808 行）、日次のシートを参照する重いグラフ 29 個（折れ線と、最大 16 系列の 100% 積み上げ面、各 2,404 点）の「Overview」シート。日次のシートは、生データから列全体を参照する SUMIFS で集計する数式と、シートをまたいで割る客単価の数式（計 58.9 万個、計算済みの値つき）。計算エンジンの版（calcId）は 191028 | `scripts/benchmark-data/gen_xlsx.py` |
| `securities-registration-statement.docx` | 架空のコーヒーチェーン「Nimbus Coffee, Inc.」の英文の有価証券届出書（Securities Registration Statement）。証券情報、事業の概要・リスク・経営者による分析、店舗と焙煎所、役員、ストックオプション、財務諸表（貸借対照表・損益計算書・キャッシュ・フロー計算書と注記を 7 期分、単位は千ドル）など。本文 Times New Roman 10.5pt・見出し Arial、A4 で 140 ページ（ibisOffice のレイアウト）、罫線の表が 159 個 | `scripts/benchmark-data/gen_docx.py` |
| `kpi-max-rows.csv` | Excel の最大行数の CSV：見出し 1 行と 1,048,575 行（計 1,048,576 行）× 20 列。1 列目は日付（yyyy/mm/dd、2000/01/01 から 1 日ずつ、最後は 4870/11/24）、残り 19 列は架空の KPI（Sessions・Revenue・CTR (%) など）の数値。約 122MB なので **git に入れない**（`.gitignore`）。使う前に作る | `scripts/benchmark-data/gen_csv.py` |

xlsx・docx・csv は、生成のたびに同じファイルになる（乱数の種を固定している）。作り直すとき：

```sh
python3 scripts/benchmark-data/gen_xlsx.py test/benchmark/coffee-chain-sales-report.xlsx
python3 scripts/benchmark-data/gen_docx.py test/benchmark/securities-registration-statement.docx
python3 scripts/benchmark-data/gen_csv.py test/benchmark/kpi-max-rows.csv   # 約 10 秒、122MB
```
