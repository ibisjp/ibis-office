# GJS 異体字クラスタ 基本版（SA 条件なし）

氏名・住所の名寄せで「確認が必要な異体字の候補」を引くための辞書。`IBIS.FIELDMATCH` が `Book::name_variant_cluster`（`crates/ibis-doc-model/src/variant_clusters.rs`）を通して使う。
GJS（行政事務標準文字検索）のファイルを、改変せずにそのまま置いている。

- 出典：https://moji.sorane.dev/datasets/variant-clusters/
- 版：`dict20261129d`（`basic/`）。収録 21,819 文字・8,476 クラスタ、混同されやすい字の組 775 組。取得：2026-11-29（#257、ユーザー許可済み）。
- ライセンス：Unicode-3.0 AND BSD-3-Clause AND Apache-2.0 AND MIT AND CC0-1.0（出典ごとの条件は `NOTICE.md`、上流の本文は `LICENSE-*.txt`）。再配布のときは `NOTICE.md` と `LICENSE-*.txt` を同梱する。
- 完全版（CC BY-SA 2.1 JP）は同梱しない。

## ファイルと SHA-256（配布ページの表と一致を確かめた）

| ファイル | SHA-256 |
|---|---|
| variant-clusters.zst（`ibis-variant-bitmap/1` を zstd 圧縮） | 433ef11ef16b741cd9aef154a24010d28212874267cb58fdba46f813de3ed38a |
| confusables.zst（`ibis-variant-pairs/1` を zstd 圧縮） | 1af9e59f6023a5d9e74baa8e987bf6101b872a8ce3f755606298dca29bf498d4 |
| NOTICE.md | bb2f8454e91c9b5810134be7dd5297fd173845014ec4da7406df945c2b9e87c4 |
| LICENSE-Mozc.txt | 44cdd923b91ea9199293abecc2762c70c87dbf1e581c027a94c416368d1a648c |
| LICENSE-NIJL.txt | 236c7c46417e1d8c23bdc6d01b017ccfe53a155471359564b1b052df03bc5d06 |
| LICENSE-OpenCC.txt | b534e465949558eec2597b04f5092b5e161236a68dfbfd04d547592ac3964308 |
| LICENSE-Unicode.txt | e7a93b009565cfce55919a381437ac4db883e9da2126fa28b91d12732bc53d96 |

手を加えた点：無い（ファイルはそのまま）。更新するときは `manifest.json`（版ごとの目録）の `size`・`sha256` を確かめる。
