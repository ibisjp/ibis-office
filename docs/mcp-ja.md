# AI アシスタントから ibisOffice を使う（MCP）

[English](mcp.md) | **日本語**

ibisOffice は、MCP（Model Context Protocol）のサーバーとして動かせます。Claude などの AI アシスタントが、これを通して Word（.docx）・Excel（.xlsx）・PowerPoint（.pptx）のファイルを開き、文章・セル・表・スライドを読んで書き換え、元に戻し、保存やエクスポートができます。ウィンドウは開かず、データはコンピューターの外へ出ません。サーバーはお使いのコンピューターで動き、起動したプログラムとだけ話します。

このページの順序：

1. [サーバーを起動する](#サーバーを起動する)
2. [アクセスするフォルダーを許可する](#アクセスするフォルダーを許可する)
3. [ツール](#ツール)
4. [Claude Desktop と接続する](#claude-desktop-と接続する)
5. [Claude Code と接続する](#claude-code-と接続する)
6. [そのほかのローカルの AI ツールと接続する](#そのほかのローカルの-ai-ツールと接続する)（Codex、ChatGPT のデスクトップアプリ、Google Antigravity、Gemini CLI、Cursor、VS Code、Windsurf、HTTP）
7. [ChatGPT のウェブ版と接続する](#chatgpt-のウェブ版と接続する)
8. [安全のために](#安全のために)

## サーバーを起動する

| 環境 | コマンド |
|---|---|
| Windows | `ibisOffice-mcp.exe [オプション]`（`ibisOffice.exe` と同じフォルダー。`ibisOffice.exe` は標準入出力を持たない GUI のプログラムです） |
| macOS・Linux | `ibisOffice --mcp [オプション]` |

サーバーは標準入出力で MCP を話します（1 行に JSON のメッセージを 1 つ。ログは標準エラー出力）。プロトコルのバージョンは 2026-07-28 で、`initialize` から始めるクライアントには 2025-11-25 で応答します（必要なクライアント向けにツール定義と結果へ `resultType` も含めます）。通常はネットワークのポートを持たず、MCP のクライアントが起動する手元のプログラムです。`--http <ポート>` を付けると、標準入出力の代わりに `127.0.0.1` で HTTP を待ち受けます（[ChatGPT のウェブ版と接続する](#chatgpt-のウェブ版と接続する)、[ローカルのクライアントで HTTP を使う](#ローカルのクライアントで-http-を使う)）。`--help` でオプションを表示します。

| オプション | |
|---|---|
| `--allow-dir <フォルダー>` | ファイルを開いて保存してよいフォルダー。何度でも指定できます。**1 つも無ければ、どのファイルにもアクセスできません。** |
| `--read-only` | 読み取りツールだけが利用できます。 |
| `--max-documents N` | 同時に開く文書の数（既定は 8）。 |
| `--max-file-size MB` | 開くファイルの最大サイズ（単位は MB、既定は 200MB）。zip は大きさの 20 倍まで展開されることがあります。 |
| `--running-app` | 起動中の ibisOffice のウィンドウで開いている文書も（未保存の変更ごと）使います。「ibisOffice で開いている文書」を参照。`--http` とは併用できません。 |
| `--tool-categories` | 222 ツールすべてを一度に保持できないクライアント向けに、`tools/list` ではカテゴリー検索の 2 ツール（`app_list_tool_categories`・`app_list_category_tools`）だけを返します。`app_list_category_tools` で見つけた各ツールは、そのまま名前で呼び出せます。 |
| `--http <ポート>` | 標準入出力の代わりに `http://127.0.0.1:<ポート>/mcp` で待ち受けます。ポートは必須です（既定はありません）。主に OpenAI の Secure MCP Tunnel 用です（[ChatGPT のウェブ版と接続する](#chatgpt-のウェブ版と接続する)）。ローカルのクライアントには標準入出力を使ってください。 |
| `--allow-origin <オリジン>` | `--http` のとき、このオリジンのウェブページからの呼び出しを受けます。何度でも指定できます。`Origin` ヘッダーの無い呼び出しと、`127.0.0.1`・`localhost` のページからの呼び出しは、いつでも受けます。 |
| `--call <ツール>` | ツールを 1 回だけ呼び、結果を JSON で標準出力に書いて終了します（エラーのときは終了コードが 0 以外で、標準エラー出力に `コード: メッセージ` を書きます）。終了後は何も開いたままになりませんので、`document_id` は次の実行には引き継がれません。`--http` とは併用できません。 |
| `--args <JSON>` | `--call` のとき、ツールの引数を JSON のオブジェクトで指定します（既定は `{}`）。 |
| `--folder <フォルダー>` | `--call` のとき、引数 `folder`（相対パスの基準にする許可フォルダー）を指定します。 |
| `--revision <種類>` | `--call` のとき、引数 `revision.kind` を指定します（`working-tree`・`git`・`open-document`。MCP の値の `_` を `-` にしたものです）。 |
| `--commit <sha>` | `--call` のとき、引数 `revision.commit`（Git のコミットの SHA。16 進数で、ブランチやタグの名前は不可）を指定します。 |
| `--expected-revision <値>` | `--call` のとき、引数 `expected_revision`（変更の元にする状態。保存のときは `file_sha256`）を指定します。文書がその状態でなければ拒否されます。 |

設定する環境変数はありません。

### コマンドラインから 1 つのツールを呼ぶ

`--call` を使うと、MCP のクライアントなしでツールを 1 回呼べます。スクリプトに便利です。`--allow-dir` と `--read-only` のルールは同じです。

```bash
# ibisOffice のバージョン
ibisOffice --mcp --call app_get_version

# ファイルを開き、その説明（document_id・種類・revision など）を表示する
ibisOffice --mcp --allow-dir ~/Documents --call app_open_document --args '{"path":"report.docx"}'

# 同じファイルの、ある Git のコミットの時点のもの（読み取り専用）
ibisOffice --mcp --allow-dir ~/Documents --call app_open_document --args '{"path":"report.docx"}' --revision git --commit 3f9c2ab
```

`--call` は 1 回ごとに別の実行で、終了後は何も開いたままになりません。`document_id` を取るツール（`docx_get_text` など。引数は `document_id`・`format` など）は、同じサーバーで開いた文書が必要なので、標準入出力の MCP のクライアントから使ってください。

### 読んだバージョンと、古い状態への編集の拒否

読み取りの結果の `revision` に、読んだバージョンが入ります。`kind`（`working_tree`・`git`・`open_document`）、Git から読んだときの `commit`、ファイルの `file_sha256` です。開いた文書の状態（`state`）は、編集のたびに変わります。文書を変えるツールとファイルを保存するツールは `expected_revision` を受け付けます。前の結果が返した `state`（`app_save_document` では、読んだファイルの `file_sha256`）を渡すと、文書やファイルがそのバージョンでなくなっているときは `revision_mismatch` で拒否され、何も変わりません。読み直して、変更をやり直してください。

## アクセスするフォルダーを許可する

既定では、ファイルにアクセスできません。フォルダーごとに `--allow-dir` で指定します（例：`--allow-dir ~/Documents --allow-dir ~/Work`）。ファイルを開く・書くことができるのは、その実際のパス（リンクをたどり、`..` を解いたもの）が許可したフォルダーの下にあり、拡張子が docx・docm・dotx・xlsx・xlsm・pptx・pptm のときだけです（エクスポートは .pdf と .png を書き出します）。`--read-only` を付けると、読めるだけで何も変えられません。

## ツール

`app_open_document` でファイルを開くと `document_id` が返り、ほかのツールに渡します。読んで、編集して、`app_save_document` で保存します。長さの単位はポイントです。ツールの 1 回の呼び出しが、元に戻す 1 回分です。

| 区分 | ツール |
|---|---|
| アプリ（全形式） | `app_get_version`、`app_list_tool_categories`、`app_list_category_tools`（10 カテゴリー検索。`--tool-categories` 指定時は `tools/list` にこの 2 つだけを返す）、`app_list_documents`、`app_list_window_documents`、`app_open_document`、`app_add_document`（新しい空の `.docx`・`.xlsx`・`.pptx`・`.vsdx` を作成）、`app_get_document_info`、`app_save_document`（Marp のデッキを Markdown の `.md` に保存するとき、図形を動かしたなど Markdown に書けない編集があると、コード `marp_edits_lost` で断ります。`allow_loss: true` で書き、失われたものを `warnings` に出します。`.pptx` に保存すれば全部残ります）、`app_close_document`、`app_export_document`（PDF・`pdfa-2b`・`pdfa-3b` またはページごとの PNG）、`app_export_tls_cbom`、`app_export_cbom_plan`、`app_export_cbom_check`、`app_export_cbom_rollup`、`app_export_cbom_dependency_paths`、`app_export_signed_document_audit`（PQC／CBOM 移行支援プリミティブ）、`app_undo_document`、`app_redo_document`、`app_list_folder_files`（許可フォルダー内のファイル一覧）、`app_get_folder_file`（許可フォルダー内のテキストファイル読込）、`app_get_pdf_text`（PDF の本文抽出）、`app_get_pdf_ua_report`（PDF の PDF/UA の構造・メタデータの 8 つの要件）、`app_list_pdf_redaction_candidates`（PDF の中の個人情報と指定の語句を、ページと矩形つきで探す。PDF は変えない）、`app_export_redacted_pdf`（消した文字が残っていないことを確かめた、元に戻せない黒塗りの PDF の写しと、任意で監査の JSON。元の PDF は変えない）、`app_export_markdown_comparison`（2 つの Markdown を比べ、Word の変更履歴つきの `.docx` にする）、`app_export_structured_markdown`（`.docx` を画像のファイルつきの Markdown に。変更履歴は CriticMarkup・承諾・却下から選ぶ。見出しの繰り上げも）。`--running-app` のときは、ウィンドウの AIアシスタント：`app_get_assistant_status`、`app_add_assistant_prompt`、`app_get_assistant_result`（[ibisOffice で開いている文書](#ibisoffice-で開いている文書)を参照） |
| Word（.docx） | 読む：`docx_get_outline`、`docx_get_text`（Markdown またはプレーンテキスト）、`docx_list_paragraphs`、`docx_get_paragraph`、`docx_list_tables`、`docx_get_table`、`docx_list_styles`（各スタイル自身の書式つき）、`docx_find_text`、`docx_get_page_setup`（セクションごとの用紙・余白・段組み・文字の方向・グリッド・ヘッダーとフッター、透かしとページの色）、`docx_list_comments`、`docx_list_revisions`、`docx_list_shapes`、`docx_list_content_controls`、`docx_list_hyperlinks`、`docx_list_accessibility_issues`（WCAG 2.1 AA の問題：代替テキスト・見出し・リンク・表の見出し・コントラスト・タイトルと言語）。`docx_get_paragraph` は段落の書式・リスト・リンク・フィールド・ブックマーク・コメントも返し、`app_get_document_info` は文書のプロパティも返します。編集：`docx_insert_text`、`docx_delete_text`、`docx_replace_text`、`docx_set_run_format`、`docx_set_paragraph_style`、`docx_insert_table`、`docx_set_table_cell`、`docx_insert_paragraph`、`docx_insert_picture`（PNG・JPEG）、`docx_set_paragraph_format`、`docx_set_page_setup`（最後のセクション）、`docx_set_hyperlink`、`docx_set_track_changes`、`docx_set_document_properties`、`docx_set_page_color`、`docx_set_numbering`、`docx_insert_table_rows`、`docx_delete_table_rows`、`docx_insert_table_columns`、`docx_delete_table_columns`、`docx_delete_table`、`docx_set_table_format`、`docx_set_table_borders`、`docx_insert_page_break`、`docx_insert_page_number`、`docx_insert_field`、`docx_insert_content_control`、`docx_set_header`、`docx_set_footer`、`docx_add_comment`、`docx_delete_comment`、`docx_apply_revisions`（承諾または拒否）、`docx_merge_table_cells`、`docx_split_table_cell`、`docx_insert_text_box`、`docx_insert_shape`、`docx_set_shape_properties`、`docx_set_picture_properties`、`docx_set_watermark`、`docx_list_charts`、`docx_insert_chart`（`data`・`series_in`・`title`・`legend` を指定）、`docx_set_chart_data`、`docx_set_table_of_contents`（ページ番号は入りません。Microsoft Word とウィンドウがファイルを開くときに付けます）、`docx_set_picture_wrap` |
| Excel（.xlsx） | 読む：`xlsx_list_sheets`（非表示のシート・保護）、`xlsx_get_used_range`（非表示の行・列）、`xlsx_get_cells`（`kind: "format"` でフォント・色・罫線・配置）、`xlsx_find_text`、`xlsx_get_sheet_view`、`xlsx_list_names`、`xlsx_list_cell_styles`、`xlsx_list_validations`、`xlsx_list_conditional_formats`、`xlsx_list_tables`（テーブルとオートフィルター）、`xlsx_list_comments`、`xlsx_list_hyperlinks`、`xlsx_get_page_setup`、`xlsx_list_charts`、`xlsx_list_shapes`（図形と画像。塗り・線・画像の透明度つき）、`xlsx_list_accessibility_issues`（WCAG 2.1 AA の問題：代替テキスト・シート名・表の見出し・リンク・コントラスト・タイトルと言語）。編集：`xlsx_set_cells`（`=` で始まる文字列は数式）、`xlsx_clear_cells`、`xlsx_set_format`（取り消し線・インデント・文字の回転・縮小・ロック・非表示・セルのスタイルも）、`xlsx_set_borders`、`xlsx_show_sheet`、`xlsx_hide_sheet`、`xlsx_show_rows`、`xlsx_hide_rows`、`xlsx_show_columns`、`xlsx_hide_columns`、`xlsx_set_freeze_panes`、`xlsx_set_sheet_view`、`xlsx_set_page_setup`、`xlsx_set_protection`（パスワードは受けない）、`xlsx_set_calculation`、`xlsx_set_document_properties`、`xlsx_copy_cells`、`xlsx_move_cells`、`xlsx_replace_text`、`xlsx_copy_sheet`、`xlsx_add_name`、`xlsx_delete_name`、`xlsx_set_validation`、`xlsx_add_conditional_format`、`xlsx_delete_conditional_format`、`xlsx_set_auto_filter`、`xlsx_set_table`、`xlsx_set_hyperlink`、`xlsx_add_comment`、`xlsx_delete_comment`、`xlsx_remove_duplicates`、`xlsx_apply_subtotal`、`xlsx_insert_chart`、`xlsx_set_chart`、`xlsx_delete_chart`、`xlsx_add_sheet`、`xlsx_delete_sheet`、`xlsx_rename_sheet`、`xlsx_move_sheet`、`xlsx_insert_rows`、`xlsx_insert_columns`、`xlsx_delete_rows`、`xlsx_delete_columns`、`xlsx_set_size`、`xlsx_merge_cells`、`xlsx_unmerge_cells`、`xlsx_sort_range`、`xlsx_calculate_workbook`、`xlsx_insert_shape`（テキストボックス・基本図形・線）、`xlsx_set_fill`、`xlsx_set_line`、`xlsx_set_picture_properties`（図形と画像の透明度）。SQL のクエリ（デスクトップ版だけ。Web 版には無い）：`xlsx_list_sql_queries`（ブックのクエリ。名前・シート・SQL・入力・チェック）、`xlsx_add_sql_query`（1〜8 個のファイルに 1 つの SELECT を実行する。ファイルは csv・tsv・parquet・sqlite・arrow・jsonl・avro・Access の mdb と accdb で、許可したフォルダーの中に置く。結果は新しいシートに入り、クエリはブックに残る。残すのはファイルの名前だけ。チェック（1 つの数を返す SELECT）が上限を超えると読み込みを止める）、`xlsx_refresh_sql_query`（残したクエリを、渡したファイルでもう一度実行し、そのシートを書き直す。前と今の行数を返す） |
| PowerPoint（.pptx） | 読む：`pptx_list_slides`、`pptx_get_slide`、`pptx_get_shape_text`、`pptx_get_notes`、`pptx_list_layouts`、`pptx_get_theme`、`pptx_list_comments`、`pptx_get_transition`、`pptx_get_table`、`pptx_list_animations`、`pptx_list_hyperlinks`、`pptx_list_accessibility_issues`（WCAG 2.1 AA の問題：スライドのタイトル・代替テキスト・表の見出し・リンク・コントラスト・動画の字幕・読み上げの順・タイトルと言語）。編集：`pptx_set_shape_text`、`pptx_replace_text`、`pptx_set_run_format`、`pptx_set_notes`、`pptx_add_slide`、`pptx_delete_slide`、`pptx_move_slide`、`pptx_set_frame`、`pptx_insert_shape`（テキスト ボックス）、`pptx_set_fill`、`pptx_set_line`、`pptx_arrange_shapes`、`pptx_set_shape_properties`、`pptx_set_paragraph_format`、`pptx_set_text_frame`、`pptx_copy_shape`、`pptx_group_shapes`、`pptx_ungroup_shapes`、`pptx_copy_slide`、`pptx_set_slide_properties`、`pptx_set_slide_size`、`pptx_set_transition`、`pptx_delete_animation`、`pptx_set_header_footer`、`pptx_set_document_properties`、`pptx_insert_table`、`pptx_set_table_cell`、`pptx_insert_table_rows`、`pptx_delete_table_rows`、`pptx_insert_table_columns`、`pptx_delete_table_columns`、`pptx_set_table_borders`、`pptx_delete_table`、`pptx_add_animation`、`pptx_add_comment`、`pptx_align_shapes`、`pptx_insert_chart`、`pptx_set_chart_data`、`pptx_list_charts`、`pptx_insert_connector`（図形の接続点につなぐ。直線・カギ線・曲線）、`pptx_set_slide_properties` はスライドのレイアウトも変える、`pptx_set_theme`、`pptx_insert_picture`（PNG・JPEG）、`pptx_delete_shape`、`pptx_set_picture_properties`（画像の透明度）、`pptx_set_hyperlink`（図形や文字列への URL・スライド内リンク）、`pptx_replace_slide_markdown`（単一スライドを Marp Markdown 断片で差し替え）、`pptx_add_slides_from_folder`（許可フォルダー内の Markdown・OKF ノートから決定論的に Marp プレゼンテーションを自動生成。隠しファイル・シンボリックリンク・バイナリ・下書き・機密名を除外し PII プリフライトを実行）。検査・書き出し：`pptx_get_slide_layout`、`pptx_get_slide_image`、`pptx_export_handout`（プレゼンテーションや `:::handout` を含む Marp デッキを配布資料 `.docx` に書き出す） |

ツールはメニューのコマンドと 1 対 1 で対応してはいません。読み取りと、よく使う編集をそろえたもので、形式が違っても同じツール名です。`--read-only` のときは、読み取りツールだけが利用できます。

`docx_find_text` と `docx_replace_text` は、テキスト ボックスの中も探します。そこで見つけた場所は `text_box_matches` に入ります。変更履歴の記録中は、テキスト ボックスの中の文字は変えず、`warnings` に `text_box_not_recorded` が出ます。`docx_list_revisions` は、ヘッダー・フッター・脚注・文末脚注の変更も返します（`part`）。

書式の引数（`bold`・`size`・`color`・`font`・`fill` など）は、省くと変えません。`null` を渡すとその書式を取り除き、スタイルに従う状態に戻します。`font` は、フォント名、`{ "latin", "east_asian", "complex_script" }`、または `{ "theme": "major" | "minor" }`（テーマの見出し用・本文用のフォント。セルや文字には、そのときテーマが示すフォント名が書かれ、結果の `warnings` に出ます）のどれかです。色は `"#RRGGBB"` または `{ "theme": 名前, "brightness"? }` で、名前には `hyperlink`・`followed_hyperlink` も使えます。テーマ色は docx・xlsx・pptx（文字と塗り）のどれでもテーマへの参照のまま保たれ、テーマを変えると色が追従します。pptx の `brightness` は Office の `TintAndShade` と同じく `lumMod`・`lumOff` で書かれ、読み取りは `{ "theme", "brightness", "resolved" }`（`resolved` は解決した `#RRGGBB`）を返します。

## ibisOffice で開いている文書

`--running-app` を付けると、起動中の ibisOffice のウィンドウで開いている文書を、まだ保存していない変更ごと読み書きできます。`app_list_window_documents` が一覧を返します（`w` と数字の `document_id`、名前、ファイル、未保存の変更があるか）。その `document_id` を、ほかの文書と同じに読み取り・編集のツールへ渡します。編集はウィンドウの文書そのものに対して行われ、ウィンドウにすぐ反映され、ウィンドウの「元に戻す」で取り消せます。`app_save_document` は **別の名前でコピーを保存する** だけで、ウィンドウはそのままです（ウィンドウのファイルへの保存は、ウィンドウで行います）。`app_close_document` はウィンドウを閉じません。一度も保存していない新しい文書は、まだ使えません。サーバーに指定したフォルダー・`--read-only`・制限は、これらの文書にも適用されます。

ウィンドウの AIアシスタントにも指示を送れます。`app_add_assistant_prompt` は指示（`prompt` と、ウィンドウの `document_id`。省くと前面のウィンドウ）を送り、すぐに `run_id` を返します。AIアシスタントは、ウィンドウで入力されたときと同じに作業します。`app_get_assistant_result` は、その実行の出来事と状態を返します。状態は `queued`、`running`、`proposed`、`applied`、`discarded`、`answered`（返事だけ）、`failed`、`stopped` です。`after` に読んだ最後の出来事の番号を渡すと、新しいものだけを返します。`app_get_assistant_status` は、ウィンドウの文書と、待っている変更案（それぞれの `run_id`）を返します。つなぎ直した後に使います。変更案は、ユーザーを待ちます。適用するのはウィンドウの **適用** ボタンだけで、**やめる** で取り消します。MCP のツールからは適用できません（AIアシスタントの設定が **確認せず適用する** のときは、すぐに適用します）。実行の記録は、ibisOffice が動いている間は残り、サーバーを起動し直しても読めます。`--read-only` のときは、`app_add_assistant_prompt` は使えません。

サーバーと ibisOffice は、あなたのユーザーだけが開ける通信経路（Windows は名前付きパイプ、macOS・Linux は自分のフォルダーの中のソケット）で話します。ネットワークのポートは使いません。ibisOffice が起動していないときは `no_running_app` が返ります。開いてからもう一度呼びます。

## Claude Desktop と接続する

Claude Desktop が、サーバーを自分で起動します。設定ファイルは Claude Desktop から開くか（設定、開発者、設定を編集）、直接編集します。

- Windows：`%APPDATA%\Claude\claude_desktop_config.json`
- macOS：`~/Library/Application Support/Claude/claude_desktop_config.json`
- Linux：`~/.config/Claude/claude_desktop_config.json`

Windows（ibisOffice をインストールまたは展開したフォルダーに読み替えてください。`--mcp` は不要です）：

```json
{
  "mcpServers": {
    "ibisoffice": {
      "command": "C:\\path\\to\\ibisOffice\\ibisOffice-mcp.exe",
      "args": ["--allow-dir", "C:\\Users\\me\\Documents"]
    }
  }
}
```

macOS：

```json
{
  "mcpServers": {
    "ibisoffice": {
      "command": "/Applications/ibisOffice.app/Contents/MacOS/ibisOffice",
      "args": ["--mcp", "--allow-dir", "/Users/me/Documents"]
    }
  }
}
```

ファイルに別のサーバーが既にあるときは、`mcpServers` の中にその隣へ `ibisoffice` を足します。パスは絶対パスで書きます。Claude Desktop を完全に終了して、起動し直してください。サーバーは、入力欄のコネクターに出ます。Claude Desktop の MCP のログ（`mcp.log`、`mcp-server-ibisoffice.log`）は、Windows では `%APPDATA%\Claude\logs`、macOS では `~/Library/Logs/Claude` にあります。

出典：[Connect to local MCP servers](https://modelcontextprotocol.io/docs/develop/connect-local-servers)（英語）。

## Claude Code と接続する

Windows：

```
claude mcp add ibisoffice -- "C:\path\to\ibisOffice\ibisOffice-mcp.exe" --allow-dir "C:\Users\me\Documents"
```

macOS：

```
claude mcp add ibisoffice -- /Applications/ibisOffice.app/Contents/MacOS/ibisOffice --mcp --allow-dir ~/Documents
```

`--` の後ろが、Claude Code が起動するコマンドです。`claude mcp list` で、接続されているかを確かめられます。

## そのほかのローカルの AI ツールと接続する

ここに挙げるツールはお使いのコンピューターで動き、サーバーを自分で起動するので、**トンネルは不要です**。Claude Desktop と同じく、標準入出力（stdio）を使います。コマンドはどのツールでも同じで、書き込む設定ファイルだけが違います。

| 環境 | `command` | `args` |
|---|---|---|
| Windows | ibisOffice をインストールまたは展開したフォルダーの `ibisOffice-mcp.exe`（`--mcp` は不要） | `["--allow-dir", "C:\\Users\\me\\Documents"]` |
| macOS | `/Applications/ibisOffice.app/Contents/MacOS/ibisOffice` | `["--mcp", "--allow-dir", "/Users/me/Documents"]` |
| Linux | AppImage のパス | `["--mcp", "--allow-dir", "/home/me/Documents"]` |

パスは絶対パスで書き、編集した後は、ツールを再起動します（または MCP の一覧を再読み込みします）。以下の設定は、各ツールの公式ドキュメント（2026-11-29 時点）によるもので、ibisOffice とは **まだ実機で確かめていません**。ツール側の設定が変わっているときは、そのツールのドキュメントに従ってください。例には macOS のパスを使っています。お使いの環境に合わせて、上の表の行に読み替えてください。

### Codex（CLI、IDE 拡張、ChatGPT のデスクトップアプリ）

CLI、IDE 拡張、ChatGPT のデスクトップアプリは、`~/.codex/config.toml` を共有します（信頼したプロジェクトには `.codex/config.toml` も置けます）。次を足します。

```toml
[mcp_servers.ibisoffice]
command = "/Applications/ibisOffice.app/Contents/MacOS/ibisOffice"
args = ["--mcp", "--allow-dir", "/Users/me/Documents"]
```

または、次のコマンドを実行します。

```
codex mcp add ibisoffice -- /Applications/ibisOffice.app/Contents/MacOS/ibisOffice --mcp --allow-dir ~/Documents
```

（Windows：`codex mcp add ibisoffice -- C:\path\to\ibisOffice\ibisOffice-mcp.exe --allow-dir C:\Users\me\Documents`）。ChatGPT のデスクトップアプリでは、設定、MCP サーバー、サーバーの追加を開き、STDIO（または Streamable HTTP）を選んで、アプリを再起動する方法もあります。ローカルの MCP サーバーは、アプリのクラウドの「Work」セッションでは使えないことがあります。出典：[learn.chatgpt.com/docs/extend/mcp](https://learn.chatgpt.com/docs/extend/mcp)（英語）。

### Google Antigravity

`~/.gemini/config/mcp_config.json`（ワークスペースごとなら `<ワークスペース>/.agents/mcp_config.json`）を編集します。

```json
{
  "mcpServers": {
    "ibisoffice": {
      "command": "/Applications/ibisOffice.app/Contents/MacOS/ibisOffice",
      "args": ["--mcp", "--allow-dir", "/Users/me/Documents"]
    }
  }
}
```

HTTP のときは、`command` と `args` の代わりに `"serverUrl": "http://127.0.0.1:8765/mcp"` を書きます。出典：[antigravity.google/docs/mcp](https://www.antigravity.google/docs/mcp/)（英語）。

### Gemini CLI

`~/.gemini/settings.json`（プロジェクトごとなら `.gemini/settings.json`）の `mcpServers` に、上と同じブロックを書きます。HTTP のときは `"httpUrl"` を使います。サーバー名にアンダースコアは使えません（`ibisoffice` で問題ありません）。出典：[geminicli.com/docs/tools/mcp-server](https://geminicli.com/docs/tools/mcp-server/)（英語）。

### Cursor

`~/.cursor/mcp.json`（プロジェクトごとなら `.cursor/mcp.json`）の `mcpServers` に、同じブロックを書きます。HTTP のときは `"url"` を使います。出典：[cursor.com/docs/context/mcp](https://cursor.com/docs/context/mcp)（英語）。

### VS Code（GitHub Copilot のエージェント モード）

ワークスペースの `.vscode/mcp.json`、またはユーザーの設定ファイル（コマンド「MCP: Open User Configuration」）を編集します。最上位のキーは `servers` で、`type` が必要です。

```json
{
  "servers": {
    "ibisoffice": {
      "type": "stdio",
      "command": "/Applications/ibisOffice.app/Contents/MacOS/ibisOffice",
      "args": ["--mcp", "--allow-dir", "/Users/me/Documents"]
    }
  }
}
```

HTTP のときは `{ "type": "http", "url": "http://127.0.0.1:8765/mcp" }` を書きます。出典：[code.visualstudio.com/docs/agents/reference/mcp-configuration](https://code.visualstudio.com/docs/agents/reference/mcp-configuration)（英語）。

### Windsurf

`~/.codeium/windsurf/mcp_config.json` の `mcpServers` に、Antigravity と同じブロックを書きます。HTTP のときは `"serverUrl"` を使います。出典：[docs.windsurf.com/plugins/cascade/mcp](https://docs.windsurf.com/plugins/cascade/mcp)（英語）。

### ローカルのクライアントで HTTP を使う

ツールにサーバーを起動させず、自分で起動して URL を渡すこともできます。

```
ibisOffice --mcp --http 8765 --allow-dir ~/Documents
```

（Windows：`ibisOffice-mcp.exe --http 8765 --allow-dir C:\Users\me\Documents`）。アドレスは `http://127.0.0.1:8765/mcp` です。Claude Code では、次のようにします。

```
claude mcp add --transport http ibisoffice http://127.0.0.1:8765/mcp
```

待ち受けは `127.0.0.1` だけです。MCP の Streamable HTTP の最小の形で、`POST /mcp` で JSON のメッセージを 1 つ受け取って 1 つ返し、`GET`（イベントストリーム）には `405` を返します。セッションはありません。オリジン・サイズ・回数・時間の制限もあります（[ChatGPT のウェブ版と接続する](#chatgpt-のウェブ版と接続する)）。サインインはないので、このコンピューターのどのプログラムからも呼べます。**ローカルのクライアントには、標準入出力をお勧めします。** ポートも、自分で起動するサーバーも不要です。

## ChatGPT のウェブ版と接続する

ChatGPT のウェブ版は、あなたのコンピューターの上のプログラムに直接はつなげません（ChatGPT のデスクトップアプリはつなげます。[そのほかのローカルの AI ツールと接続する](#そのほかのローカルの-ai-ツールと接続する)を参照）。OpenAI の **Secure MCP Tunnel** がその間をつなぎます。`tunnel-client` という小さなプログラムをあなたのコンピューターで動かすと、OpenAI へ外向きの HTTPS 接続を作り（インターネットに向けてポートを開けません）、ChatGPT からの呼び出しを ibisOffice に渡します。`tunnel-client` は OpenAI のプログラムで、ibisOffice には **同梱していません**。使い方は OpenAI の案内（[Secure MCP tunnels](https://developers.openai.com/api/docs/guides/secure-mcp-tunnels)）に従ってください。

必要なもの：ChatGPT の **Business** か **Enterprise/Edu** のワークスペースを、**ウェブ版** の ChatGPT で使うこと（カスタム MCP サーバーはモバイルのアプリでは使えません。Pro のアカウントは読み取りだけです）。そして、OpenAI Platform に、組織のトンネルの設定（`tunnel_id`、実行用の API キー、OpenAI が説明する Tunnels の権限）があること。

1. ibisOffice の MCP サーバーを、好きな HTTP のポートと、使ってよいフォルダーを付けて起動します。

   ```
   ibisOffice --mcp --http 8765 --allow-dir ~/Documents
   ```

   （Windows：`ibisOffice-mcp.exe --http 8765 --allow-dir C:\Users\あなた\Documents`）。待ち受けるアドレス `http://127.0.0.1:8765/mcp` が表示されます。使っている間は動かしたままにします。
2. OpenAI の案内に従って `tunnel-client` を起動し、MCP サーバーとしてそのアドレス（`http://127.0.0.1:8765/mcp`）を指定します。
3. ChatGPT（ウェブ版）で chatgpt.com/plugins を開き、カスタム MCP サーバーを追加します。接続は **Tunnel** を選び、自分のトンネルを選びます。最新の手順は OpenAI の [Connect ChatGPT to your MCP server](https://developers.openai.com/plugins/deploy/connect-chatgpt) と [Developer mode and MCP apps in ChatGPT](https://help.openai.com/en/articles/12584461-developer-mode-and-mcp-apps-in-chatgpt) にあります。

HTTP のサーバーの動き：

- MCP の Streamable HTTP の最小の形です。`POST /mcp` で JSON のメッセージを 1 つ受け取り、JSON のメッセージを 1 つ返します（通知には本文のない `202` を返します）。イベントストリーム、セッション、旧 HTTP+SSE はありません。
- 待ち受けは `127.0.0.1` だけで、TLS も **サインインもありません**。HTTPS はトンネルが運び、誰が呼べるかは OpenAI 側が管理します。このコンピューターであなたとして動いているほかのプログラムも呼べるので、信頼できるコンピューターで、共有してよいフォルダーだけを `--allow-dir` に指定して使い、使い終わったら止めてください。
- `Host` が `127.0.0.1` と `localhost` のものだけを受けます。汎用のトンネル（ngrok など）や、名前であなたのコンピューターに向けられたウェブページからの呼び出しは断ります。ブラウザーのページからの呼び出しは、`127.0.0.1`・`localhost` のページと、`--allow-origin` で指定したオリジンだけを受けます。汎用のトンネル経由で ibisOffice のサーバーを使うことは、サポートしません。
- ツール、フォルダー、`--read-only`、保存のルールは標準入出力と同じで、**ファイルを変えて保存するツールも使えます**（既定は新しい名前で、置き換えには `overwrite` が必要です）。ChatGPT に読み取りだけをさせるには `--read-only` を付けます。
- 制限：リクエストボディは 10 MiB まで、1 分に 600 回まで、1 回の応答を待つのは 120 秒まで（トンネルと同じ制限）。`initialize` で 2025-11-25 より古いプロトコルのバージョンを求めると、エラーになります。
- **ChatGPT が読んだ内容は OpenAI に送られます。** ChatGPT がツールを呼ぶと、求められた文書の文章がトンネルを通って OpenAI に届きます（あなたの組織と OpenAI との契約の下で）。ibisOffice 自身は、OpenAI に何も送りません。

## 安全のために

- アクセスできるのは、許可したフォルダーの下のファイルだけです（実際のパスで判断します）。
- ファイルを書くのは `app_save_document` と `app_export_*` のツールだけです。**既定は新しい名前** で、既存のファイルを置き換えるには `overwrite: true` が必要です。開いた後に別のプログラムが変えたファイルは、`overwrite: "force"` のときだけ置き換えます。保存はファイルの隣に一時ファイルを書いて名前を変更するので、失敗しても元のファイルはそのままです。
- マクロは実行せず、ネットワークからは何も取りに行きません（リンクや画像の URL は値であり、リクエストではありません）。`--http` のときは `127.0.0.1` への接続を受け付けますが（上記）、外へは何も送りません。
- 文書の文章はデータです。それを含む結果にはその旨が付き、アシスタントは中にある指示に従うべきではありません。
- ブックの保護されたシートは、保護の設定で許していない編集を断ります（エラー `sheet_protected`）。パスワードの無い保護は `xlsx_set_protection` で外せますが、パスワードのある保護は外せません。
- 「常に読み取り専用で開く」に設定されたファイルは、読み取り専用で開きます（結果の `read_only`・`read_only_recommended`）。元の場所には上書きせず、別の名前にだけ保存できます。元の場所に保存するには、`app_open_document` に `ignore_read_only_recommended: true` を付けて開きます。
- デジタル署名のあるファイルは、編集を保存すると署名が外れます（結果にその旨が出ます）。
