# Reporting Security Issues

[English](#reporting-security-issues) | [日本語](#セキュリティの問題の報告日本語)

If you find a security issue (vulnerability) in ibisOffice, **do not post it in a public issue or pull request**. Please report it privately through one of the following:

1. **GitHub private vulnerability reporting** (recommended): use "Report a vulnerability" on this repository's [Security](https://github.com/ibisjp/ibis-office/security) tab.
2. **ibis inc. contact form**: <https://ssl.ibis.ne.jp/support/Entry?svid=30> (please put "ibisOffice security" in the subject)

## What to include

- What the issue is, and its possible impact
- Steps to reproduce (and the file that triggers it, if any)
- The ibisOffice version, and your OS or browser and its version

Please make sure the file that triggers the issue contains no personal or confidential information.

## Scope

- The latest release, and the latest code on `main`
- Issues triggered by opening document files (.docx, .xlsx, .pptx, .docm, .xlsm, .pptm and so on): arbitrary code execution, memory corruption, reading or writing files outside the app, files that crash the app, and the like
- In the web edition, issues that affect other sites or other users' data

For issues in components we depend on (such as GPUI), please also notify their authors.

## How we respond

- We will acknowledge your report and look into it.
- Please do not disclose the issue until a release with the fix is out.
- When we publish the fix, we will credit you by name (unless you prefer not to be named).

## About macros

Opening a file never runs its macros. What happens after that depends on the file and the platform:

- **Workbooks (.xlsm) on Windows, macOS and Linux** (experimental): the VBA macros of a workbook run only after you press **Enable Macros** on the bar above that workbook. Enabling them also runs the workbook's own start macros (`Workbook_Open`, `Auto_Open`). Enable macros only in workbooks you trust: a macro can change the workbook, and it can read any text file (such as .csv) that you can read, in any folder, shared network folders included.
- The engine that runs macros is our own. It does not start other programs (`Shell`). `CreateObject` makes only a few kinds of object, all of them ibisOffice's own, and `Declare` reaches only a few read-only functions of Windows' kernel32. Files are read and written only directly in the folder of the workbook, not in its subfolders, except the text files that `Workbooks.Open` and `Workbooks.OpenText` read. The engine itself has no function that connects to an outside database or a website.
- **Documents and presentations** (.docm, .pptm), and every file in the browser and on phones: macros are never run. They are kept as they are when the file is saved.

A way to run a macro before **Enable Macros** is pressed, or to get past these limits, is a security issue: please report it as described above.

---

# セキュリティの問題の報告（日本語）

ibisOffice のセキュリティの問題（脆弱性）を見つけたときは、**公開の Issue やプル リクエストには書かず**、次のどちらかで非公開で知らせてください。

1. **GitHub の非公開の報告**（おすすめ）：このリポジトリの [Security](https://github.com/ibisjp/ibis-office/security) タブの「Report a vulnerability」から送ってください。
2. **株式会社アイビスのお問い合わせ窓口**：<https://ssl.ibis.ne.jp/support/Entry?svid=30>（件名に「ibisOffice セキュリティ」と書いてください）

## 報告に書いてほしいこと

- 問題の内容と、起こりうる影響
- 再現の手順（問題の起きるファイルがあれば、それも）
- ibisOffice の版と、OS・ブラウザの種類と版

問題の起きるファイルに、個人の情報や秘密の情報が入らないように気をつけてください。

## 対象

- 最新のリリースと、`main` の最新のコード
- 文書ファイル（.docx・.xlsx・.pptx・.docm・.xlsm・.pptm など）を開いたときに起きる問題（任意のコードの実行、メモリの破壊、アプリの外のファイルの読み書き、強制終了を引き起こすファイルなど）
- Web 版で、ほかのサイトや利用者のデータに影響する問題

依存している部品（GPUI など）の問題は、その部品の作者にも知らせてください。

## 対応

- 報告を受けたら、受け取ったことを知らせ、内容を確かめます。
- 修正したリリースを出すまで、問題の内容は公開しないでください。
- 修正を公開するときに、報告者のお名前を記載します（希望されない場合は記載しません）。

## マクロについて

ファイルを開いただけでは、マクロは動きません。その後は、ファイルと環境で違います。

- **Windows・macOS・Linux のブック（.xlsm）**（試験的な機能）：ブックの上に出るバーの **マクロを有効にする** を押した後だけ、そのブックの VBA マクロが動きます。有効にすると、ブックの開始時のマクロ（`Workbook_Open`・`Auto_Open`）も動きます。信頼できるブックだけで有効にしてください。マクロは、ブックを変えられます。また、あなたが読めるテキスト ファイル（.csv など）を、ネットワークの共有フォルダーも含めて、どのフォルダーからでも読めます。
- マクロを動かすエンジンは、ibisOffice 自身のものです。ほかのプログラムの起動（`Shell`）はできません。`CreateObject` で作れるのは、ibisOffice が自分で用意した数種類だけです。`Declare` で呼べるのは、Windows の kernel32 の、読み取りだけの一部の関数だけです。ファイルの読み書きは、ブックと同じフォルダーの直下だけで、その下のフォルダーは含みません。例外は、`Workbooks.Open` と `Workbooks.OpenText` で読むテキスト ファイルです。エンジンには、外部のデータベースやウェブサイトに接続する機能がありません。
- **文書とプレゼンテーション**（.docm・.pptm）と、ブラウザーとスマートフォンでのすべてのファイル：マクロは実行しません。保存するときに、そのまま残します。

**マクロを有効にする** を押す前にマクロが動く方法や、これらの制限を越える方法は、セキュリティの問題です。上の方法で知らせてください。
