# ibisOffice の既定のテンプレート（Normal）

`w:linkStyles`（文書のスタイルを自動で更新する）がある文書を開くとき、ibisOffice は利用者の PC の Normal.dotm を読まない。代わりに、ここにあるデータを既定のテンプレートとして使い、文書の docDefaults と既定の段落スタイル（Normal）をこの値で上書きする（K0192、#400。ユーザーの指示 d-400-linkstyles、2026-12-20）。

## ファイル

| ファイル | 使う所 | 状態 |
| --- | --- | --- |
| `win-ja.xml` | Windows など（macOS・iOS 以外）で、文書の Normal の id が `a`（日本語の Word の文書） | あり |
| `win-en.xml` | Windows など、ほかの id（英語の Word の文書） | あり（`mac-en.xml` と同じ実測最小値＋Windows 英語 Word 16.0.20625 実測の Normal 定義。下の「win-en.xml」） |
| `mac-ja.xml` | macOS・iOS で、Normal の id が `a` | まだ無い。無い間は上書きしない |
| `mac-en.xml` | macOS・iOS で、ほかの id | あり（Normal.dotm からではなく、Word for Mac の PDF で確かめた値だけ。下の「mac-en.xml」） |

言語の選び方は `crates/ibis-formats/src/builtin_styles.rs`（Normal の id が `a` なら日本語）と同じ。

## 中身

1 つのファイルに、Normal.dotm の次の 3 つを Word が書いたとおりに入れている（値は変えていない）。

- `word/styles.xml` の `w:docDefaults`
- `word/styles.xml` の既定の段落スタイル（Normal）の `w:style`
- `word/theme/theme1.xml` の `a:fontScheme`（文書にテーマが無いときだけ、書体のテーマとして使う）

Normal.dotm のファイルそのものは同梱しない。Normal.dotm にあるほかのスタイル（Default Paragraph Font・Normal Table・No List）は、Word が上書きしても文書の見え方が変わらないので入れていない。

## 出どころ

`win-ja.xml`

- Word：Microsoft 365 のデスクトップ版、16.0.20625、日本語の UI（Windows 11）
- Normal.dotm：Word を入れたときに作られたままのもの（更新日 2026-11-25、SHA-256 `cb9ce74d8168a989b7a1e8d4103df73a71d976058d120b39d4f306aa84d1117c`）
- 取った日：2026-12-20

作り直し方（Normal.dotm は読むだけ）：

```
python -X utf8 scripts/gen-normal-template.py <Normal.dotm> crates/ibis-formats/data/normal-template/win-ja.xml
```

`mac-en.xml`

- Normal.dotm のファイルからではなく、bench（neurotic_docx_bench）の Word for Mac（en-US、macOS 26.6.2）の PDF で確かめた値だけを入れている（2026-12-22、#400）。値は Word が Normal.dotm に書く形で書いた。
- docDefaults の大きさ 12pt（`w:sz` 24）：c997f74452（Normal が 11pt、docDefaults に大きさが無い）の本文が Calibri 12pt。12d245d664（Normal が 11pt）の本文も 12pt。どちらも文書の Normal の 11pt が使われていない（Normal が置き換わる）。
- 段落の後の間隔 8pt と行 278/240：12d245d664（文書の Normal は後 160・行 259）の本文の行が Arial 12pt の 1 行 13.8pt に対して 16.0pt（278/240）、段落の間が 24pt（16＋8）。
- 書体：c997f74452（docDefaults が Times New Roman）の本文が文書のテーマの minor の Calibri。docDefaults の書体もテーマの minor（`asciiTheme`・`hAnsiTheme`）に置き換わる。テーマの無い文書のための minor の書体は、`no-doc-defaults-en.xml` と同じ Aptos。
- Normal：何も持たない（大きさ・間隔は docDefaults から）。`w:kern`・`w:lang`・東アジアの書体など、PDF で確かめられないものは入れていない。

`win-en.xml`

- Normal.dotm のファイルからではなく、`mac-en.xml` と同じ手順で PDF で確かめた英語 Word 365 既定の最小値だけを入れている（2026-12-22、#400）。
- docDefaults の大きさ 12pt（`w:sz` 24）、段落の後の間隔 8pt（`w:after` 160）と行 278/240（`w:line` 278）、テーマの minor（`asciiTheme`・`hAnsiTheme`、テーマ無し時の minor 書体は Aptos）は `mac-en.xml` と同一。
- Normal スタイルが空定義（`<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>`）であることは、Windows の Word 365（Microsoft 365 desktop 16.0.20625、英語 en-US UI、2026-12-12 実測）の `crates/ibis-formats/data/builtin_styles_en.xml`（`BUILTIN-STYLES-EN-SOURCE.txt`）でも裏付け済み。

## Word で確かめたこと

Windows の Word 16.0.20625（日本語の UI）で、`w:linkStyles` のある文書を PDF にした（2026-12-20）。

- 上書きされるのは docDefaults と Normal だけで、Normal.dotm に無いスタイル（Heading 1・Title・利用者のスタイル）は文書の定義のまま。
- 書体のテーマは文書のテーマ。文書にテーマが無いときは、Normal.dotm のテーマ（游明朝）。

## docDefaults の無い文書（#400）

`styles.xml` が無い文書、または `styles.xml` に `w:docDefaults` が無い文書は、`w:linkStyles` が無くても、開いた Word の既定の値で描かれる。ibisOffice は、表示の言語の Word の値を使う（Windows・Mac とも同じ）。上書きするのは docDefaults だけで、文書の Normal とほかのスタイルは文書の定義のまま。文書にテーマが無いときは、データの書体のテーマを使う。

| 言語 | データ | 出どころ |
| --- | --- | --- |
| 日本語 | `win-ja.xml` | Windows の Word 365（日本語の UI）で、docDefaults の無い文書 4 本（Normal が無い、Normal の id が `a` で `w:default` がある・無い、Normal が Segoe UI 11pt）を PDF にした（2026-12-21）。Normal が何も言わない字は游明朝 10.5pt、行は 1 行、段落の後の間隔は 0 で、`win-ja.xml` の値と同じ |
| 英語 | `no-doc-defaults-en.xml` | bench（neurotic_docx_bench）の、Word for Mac（en-US、macOS 26.6.2）の PDF。AIHW の METEOR の文書（16e531d5a8 など）で、間隔を持たない段落は後の間隔が 8pt、行は 278/240（Segoe UI 11pt の 1 行 14.63pt に対して 16.9pt）、`hAnsi` の字（©）は Aptos。`styles.xml` も `theme1.xml` も無い文書（5d848a2e1c）で、大きさ・書体の指定が無い字は Aptos 12pt（ラテン・数字）と Arial 12pt（アラビア文字、`cstheme="minorBidi"` + `<a:cs typeface="Arial"/>`）、行は 278/240、段落の後の間隔は 8pt |

`no-doc-defaults-en.xml` は、PDF で確かめられた値だけを入れている（後の間隔 160、行 278、大きさ `w:sz` / `w:szCs` 24、`asciiTheme`・`hAnsiTheme`・`cstheme="minorBidi"` と、テーマの minor の書体 Aptos および cs の Arial）。Windows の英語の Word と、Mac の日本語の Word は、まだ測っていない。
