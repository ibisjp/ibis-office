# GJS 異体字クラスタ 完全版 (CC BY-SA 2.1 JP) — dict20261129d

- 収録: 34,312 文字・9,657 クラスタ
- ファイル: `clusters.csv` (member_codepoint, cluster_id, representative_codepoint)、`variant-clusters.zst` (ibis-variant-bitmap/1+zstd)、
  `confusables.csv` / `confusables.zst` (異体字ではないが混同されやすい字の組: GJS の判断 (通用字・分化字・字形類似、CC0 1.0) と
  Unihan の kSpecializedSemanticVariant・kSpoofingVariant (Unicode License V3))
- クラスタへの所属は「確認が必要な候補」を示すもので、同一人物や安全な置換を意味しない。
- GJS が通用字・分化字・字形類似などと判断した組 (449 組) には辺を張らない。
  名寄せでは、異体字のほかに混同されやすい字 (`confusables.csv`) も確認が必要な候補として扱える。
- 配布元: https://moji.sorane.dev/datasets/variant-clusters/
- 作成手順・評価: GJS リポジトリの `docs/legal/variant-cluster-data-sources.md`

## 出典と利用条件 (基本版)

| 出典 | 内容 | 条件 |
| --- | --- | --- |
| Unicode Unihan Database 17.0 (kSemanticVariant 等, kJinmeiyoKanji, kJoyoKanji, kJis0, kJIS0213, kMojiJoho) | 異体字関係、代表字の選定 | Unicode License V3 (LICENSE-Unicode.txt) |
| Mozc `src/data/single_kanji/variant_rule.txt` (「別字」区分は除外) | 旧字体・俗字・正字など | BSD-3-Clause, Copyright Google Inc. (LICENSE-Mozc.txt) |
| OpenCC `data/dictionary/JPShinjitaiCharacters.txt` | 常用・人名用・表外漢字字体表の新旧字体 | Apache License 2.0 (LICENSE-OpenCC.txt) |
| 国文学研究資料館 国書データベース異体字リスト (kokubunken/kokusho-itaiji-search) のうち他の資料と一致する組 | 異体字関係 | MIT, Copyright 2023 国文学研究資料館 (LICENSE-NIJL.txt) |
| 常用漢字表 (平成22年内閣告示第2号) の括弧内康熙字典体、人名用漢字、誤字俗字・正字一覧表など | 新旧字体・俗字 | 告示・法令・通達 (著作権法第13条) |
| デジタル庁「JIS X 0213への代替マップ 1.0版」のうちデジタル庁が独自に定義した区分1 | 行政事務標準文字 (GJ) と MJ 文字の代替 | デジタル庁 事務連絡 |
| GJS 追記分と判断 (GJS の `gjs-unihan-variants.txt`) | 氏名で問題になるのに上記の資料に無かった組、混同されやすい字の組 (`confusables.csv`) | CC0 1.0 |

基本版は上記の各条件に従って再配布できる (SA 条件はない)。再配布時はこの NOTICE.md と LICENSE-*.txt を同梱すること。

## 完全版の追加分と利用条件

この版は、下記の著作物を加工して作成した二次的著作物で、
**クリエイティブ・コモンズ 表示 - 継承 2.1 日本 (CC BY-SA 2.1 JP)** の下で提供する。
<https://creativecommons.org/licenses/by-sa/2.1/jp/legalcode>

- 原著作物: 「MJ縮退マップ 一意な変換表」(MJSU.1.2.0, 2018-01-26)
  著作者: 独立行政法人情報処理推進機構 (IPA)。配布元: 一般社団法人 文字情報技術促進協議会 <https://moji.or.jp/>
  ライセンス: CC BY-SA 2.1 JP
- 加工内容: MJ 文字図形名を Unihan kMojiJoho で UCS 符号位置に引き直し、変換元と変換先を同じクラスタに入れた。
  IVS の字形に当たる行、変換先が「＿」(U+FF3F, 該当なし) の行、字形の似た別字の組 (巿/市・杮/柿・玉/王・汩/汨・皂/皀・豖/豕) は除いた。
  上記の基本版の関係と合わせ、seeded Kruskal 法でクラスタにまとめた。
- 加工者: GJS (Universal Kanji Database)
- この版を改変して配布する場合は、同じ条件 (CC BY-SA 2.1 JP またはその後継版) で提供すること。
  基本版の各出典の表示も維持すること。
