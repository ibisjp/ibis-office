# Noto Sans（ヒンディー・タイ・アラビア・ヘブライ）

UI の文字の代わり（OS に書体が無いとき）として、Linux・Web・Android で UI の言語が hi・th・ar・he のときに字が欠けない（豆腐にならない）ようにする書体（K0129 Q3、2026-12-01 ユーザー決定）。
`crates/ibis-office-app/src/ui_fonts.rs` が、UI の書体（IBM Plex Sans）と同じ道でテキスト システムに足す。Windows・macOS は OS の書体（Nirmala UI・Leelawadee UI・Segoe UI・SF など）を使うので足さない。

- 出典：Google の Noto プロジェクトの公式の GitHub（https://github.com/notofonts/<文字>）の Releases の zip の `unhinted/ttf/`。改変していない。
- ライセンス：SIL Open Font License 1.1（各フォルダーの `OFL.txt`、同じ zip のもの）。著作権：Copyright 2022 The Noto Project Authors。

| 文字 | リリース（タグの指すコミット） | ファイル | SHA-256 |
|---|---|---|---|
| ヒンディー（デーヴァナーガリー） | NotoSansDevanagari-v2.007（e123d230c160ebe949d731cc19017cdb354180d1） | devanagari/NotoSansDevanagari-Regular.ttf | 9c7d935139ea6a1e6ad9dbac4f6d27ece1e04bca8123c8888d00a0f9df4724cd |
| | | devanagari/NotoSansDevanagari-Bold.ttf | ff2f76a23aad41e0608c2d7dbc4bacd247ff3bec78f0ec2a8fb106b561636e58 |
| タイ | NotoSansThai-v2.002（f8b482c158650260bba5d5edba9da3e8bb7185b4） | thai/NotoSansThai-Regular.ttf | d4303fe9c63ebb72759ca8b6d2040c8ae81689f7d08d7b91c656154382b49313 |
| | | thai/NotoSansThai-Bold.ttf | 5227602d7f9108252cfb7d75d6f7b2a26bdb2fc2fa89a702f9063758fb2f86c7 |
| アラビア | NotoSansArabic-v2.013（1b2b7e5c6ce3ab4d50681c854892325530084c35） | arabic/NotoSansArabic-Regular.ttf | bd86ca02f087d7f3c3788ba458fb6b73744c7639ed276b8d870dba6def6c40d0 |
| | | arabic/NotoSansArabic-Bold.ttf | f4cb79f842a07d1bcf597879574358fb7010f73761396d1d0f2445dfedb4d2ca |
| ヘブライ | NotoSansHebrew-v3.001（036f3206f67caac235cf8546a7751d3440771a7e） | hebrew/NotoSansHebrew-Regular.ttf | 04272f5600d0ec816d31d0df73b23aa8d3501ea359ebe820da31c11ffcf00853 |
| | | hebrew/NotoSansHebrew-Bold.ttf | dfdb3056de1f4542b888c77a1a8a750548a802e271479f56e52152423b64dde8 |

`scripts/gen-web-licenses.py` では自動で集まらないので、表と本文の節を手で足している。
