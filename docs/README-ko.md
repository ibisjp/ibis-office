<p align="center"><a href="README-id.md">Indonesia</a> | <a href="README-de.md">Deutsch</a> | <a href="../README.md">English</a> | <a href="README-es.md">Español</a> | <a href="README-fr.md">Français</a> | <a href="README-it.md">Italiano</a> | <a href="README-nl.md">Nederlands</a> | <a href="README-pl.md">Polski</a> | <a href="README-pt.md">Português</a> | <a href="README-ru.md">Pусский</a> | <a href="README-vi.md">Tiếng Việt</a> | <a href="README-tr.md">Türkçe</a> | <a href="README-he.md">עברית</a> | <a href="README-ar.md">العربية</a> | <a href="README-hi.md">हिन्दी</a> | <a href="README-th.md">ภาษาไทย</a> | <a href="README-ja.md">日本語</a> | <a href="README-zh-CN.md">简体中文</a> | <a href="README-zh-Hant.md">繁體中文</a> | <b>한국어</b></p>

<p align="center">
  <img src="../asset/ibisOffice_svg_logo_for_light.svg" alt="ibisOffice" width="480">
</p>

<p align="center">
  <b>Rust와 GPU로 만든 차세대 오피스 제품군으로, Microsoft Office에 표시되는 그대로 문서를 열어 줍니다.</b><br>
  Word(.docx), Excel(.xlsx), PowerPoint(.pptx) — 빠르고 정확하며 어디서든 사용할 수 있습니다.
</p>

---

<p align="center">
  <img src="../asset/screenshots.png" alt="ibisOffice에서 열린 Word, Excel, PowerPoint 문서" width="100%">
</p>

## ibisOffice란?

ibisOffice는 Word, Excel, PowerPoint 문서를 보고, 편집하고, 저장하는 오피스 제품군입니다. 전부 Rust로 작성되었으며, 모든 요소를 GPU에서 그립니다. 같은 하나의 코드베이스가 macOS, Windows, Linux의 데스크톱 앱으로 실행되며 웹 브라우저에서도 동작합니다.

우리의 목표는 간단합니다. Microsoft Office에서 만든 문서는 ibisOffice에서 열어도 똑같이 보여야 합니다. 줄 바꿈, 페이지 나누기, 표 테두리, 심지어 차트의 눈금선까지, 우리는 모든 부분이 Office와 같은 결과를 내도록 만듭니다.

## 시작하기

### 데스크톱 앱 다운로드

<table>
  <tr>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip">
        <img src="../asset/download-windows.svg" alt="Windows용 다운로드" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows.zip"><code>ibisOffice-0.8.14-Windows.zip</code></a><br>
      <small>Windows 10 / 11 (64비트)</small><br>
      <small>ARM64: 아래 링크를 참고하세요</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip">
        <img src="../asset/download-mac.svg" alt="Mac용 다운로드" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-macOS.zip"><code>ibisOffice-0.8.14-macOS.zip</code></a><br>
      <small>macOS 11 이상 (Apple silicon)</small>
    </td>
    <td align="center" valign="top">
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage">
        <img src="../asset/download-linux.svg" alt="Linux용 다운로드" height="54">
      </a><br>
      <a href="https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Linux.AppImage"><code>ibisOffice-0.8.14-Linux.AppImage</code></a><br>
      <small>Linux x86_64</small>
    </td>
  </tr>
</table>

- **Windows**: `ibisOffice-0.8.14-Windows.zip`을 내려받아 압축을 풀고, `ibisOffice` 폴더의 `ibisOffice.exe`를 실행하세요. Windows on ARM PC(Snapdragon 등)에서는 같은 방법으로 [`ibisOffice-0.8.14-Windows-arm64.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Windows-arm64.zip)을 사용하세요.
- **macOS**: `ibisOffice-0.8.14-macOS.zip`을 내려받아 압축을 풀고, `ibisOffice.app`을 응용 프로그램(Applications) 폴더로 옮기세요.
- **Linux**: `ibisOffice-0.8.14-Linux.AppImage`를 내려받아 프로그램으로 실행할 수 있도록 허용(`chmod +x`)한 뒤 더블 클릭하세요. 주요 데스크톱 Linux 배포판에서 실행됩니다(glibc 2.31 이상: Ubuntu, Debian, Fedora, Arch Linux 등). 설치나 FUSE는 필요하지 않습니다.
  NixOS에서는 [ibisOffice on NixOS](nixos.md)(영문)를 참고하세요.
- **웹 버전 사용해 보기**: 브라우저에서 [playground](https://ibisjp.github.io/ibis-office/)를 여세요. 설치가 필요 없습니다(WebGPU를 지원하는 브라우저 필요). 샘플 Word, Excel, PowerPoint 문서를 열어 바로 사용해 볼 수 있습니다.
- **변경 로그**: 릴리스 노트와 최근 업데이트는 [CHANGELOG.md](../CHANGELOG.md)를 참고하세요.
- **동영상 보기**: ibisOffice 소개 영상(YouTube)입니다.

  [![ibisOffice 소개 동영상](../asset/video-en.jpg)](https://www.youtube.com/watch?v=nk2BRzMC2vw)

- **명령줄 인터페이스**: 창 없이 PDF/PNG로 일괄 변환하거나, 인쇄 설정과 성능 벤치마크를 하려면 [명령줄 옵션](cli-options.md)(영문)을 참고하세요.
- **MCP**: ChatGPT, Claude Code, Codex, Antigravity, Visual Studio Code 같은 AI 도구에서 ibisOffice를 제어할 수 있습니다. 설정 방법은 [MCP](mcp.md)(영문)를 참고하세요.
- **브라우저 버전 삽입**: 자신의 웹 서버에 두고 시스템의 문서를 열 수 있습니다. 페이지에 이벤트를 전달하는 선택적 닫기 및 다운로드 버튼도 사용할 수 있습니다. [브라우저 버전 삽입](web-embedding.md)(영문)을 참고하세요.

## 목표

ibisOffice는 세계적 수준의 오픈 소스 오피스 제품군이 되는 것을 목표로 합니다.

- **속도와 안정성**: 메모리 안전한 Rust 코드로 대용량 문서를 빠르게 열고, 충돌하지 않습니다.
- **Microsoft Office와 같은 모습**: 텍스트 위치, 줄 바꿈, 페이지 나누기, 표, 차트, 도형을 Office와 똑같이 그립니다.
- **Microsoft Office 파일 그대로 유지**: 열고 저장한 뒤 Office에서 다시 열어도 내용과 레이아웃이 잃어버려지지 않습니다.
- **모든 운영체제**: 데스크톱 앱은 macOS, Windows, Linux에서 똑같이 동작하고 똑같이 보입니다.
- **브라우저에서의 네이티브 속도**: WebAssembly와 WebGPU를 사용하므로 설치가 필요 없습니다.
- **실시간 공동 작업**: 서버 버전을 사용하면 여러 사람이 같은 문서를 동시에 편집할 수 있습니다.

## 기능

### 세 가지 형식, 하나의 앱

- **문서(.docx)**: 단락과 스타일, 글머리 기호와 번호 매기기, 표, 단, 세로쓰기, 루비 및 동아시아 조판, 각주와 미주, 머리글과 바닥글, 필드(쪽 번호, 목차, 색인, 상호 참조), 수식(OMML, LaTeX, UnicodeMath), 도형, 이미지, 차트, SmartArt, 잉크 주석, 변경 내용 추적과 메모, 메일 병합, 콘텐츠 컨트롤, 문서 보호, 그리고 형식 변환(.doc, .rtf, .odt, .html, .txt, .pdf).
- **스프레드시트(.xlsx)**: 500개 이상의 워크시트 함수, 동적 배열과 spill, `LET`과 `LAMBDA`, 구조적 참조와 3D 참조, 조건부 서식(데이터 막대, 색 배율, 아이콘 집합), 숫자 서식(일본 연호와 사용자 지정 서식 포함), 셀 안의 서식 있는 텍스트와 후리가나(furigana), 자동 필터, 다중 열 정렬, 표, 피벗 테이블과 피벗 차트, 슬라이서와 타임라인, 2D/3D 차트 및 Office 2016 이후의 차트(폭포, 트리맵, 선버스트, 히스토그램, 파레토, 상자 수염, 깔때기), 스파크라인, 양식 컨트롤, 잉크 주석, 데이터 유효성 검사, 빠른 채우기, 통합, 부분합, 가상 분석(목표값 찾기, 데이터 표, 시나리오 관리자, 예측 시트, 해 찾기), Power Query 데이터 표, 스레드 메모와 메모, 시트와 통합 문서 보호, 그리고 형식 변환(.xls, .ods, .csv, .tsv, .txt, .html, .dif, .slk, .pdf).
- **프레젠테이션(.pptx)**: 슬라이드 마스터, 레이아웃, 테마와 변형, 사용자 지정 슬라이드 크기, 구역, 머리글과 바닥글, 발표자 노트와 유인물; 도형(ECMA-376의 프리셋 도형 187종 전부, 부울 병합 연산, 꼭짓점 편집, 3D 회전, 베벨과 돌출), WordArt와 텍스트 효과, 수식, 표, 차트, SmartArt, 그림(도형에 맞춰 자르기, 예술 효과, 배경 제거), 3D 모델, 동영상과 오디오(자르기, 페이드, 책갈피, 자막), 잉크 주석, 실행 단추와 확대/축소 링크; 애니메이션(나타내기, 강조하기, 내보내기, 모션 경로, 트리거, 차트/SmartArt 단계별 구성), 슬라이드 전환(Morph와 효과음 포함), 슬라이드 쇼와 발표자 보기(이중 디스플레이, 프롬프터, 레이저와 펜 주석), 사용자 지정 쇼, 리허설과 녹화 미리 보기, 메모, 프레젠테이션 비교, 접근성 검사기, 암호 암호화, 형식 변환 및 내보내기(.ppt, .odp, .ppsx, .potx, .pdf, .png, 애니메이션 .gif).
- **매크로 사용 파일**(.docm, .xlsm, .pptm)도 열고 저장할 수 있습니다. Windows, macOS, Linux에서는 **매크로 사용** 을 누른 후 통합 문서의 VBA 매크로를 실행, 편집, 디버그할 수 있으며, 그 전에는 어떤 매크로도 실행되지 않습니다. 이 기능은 실험적입니다. 문서와 프레젠테이션의 매크로, 그리고 브라우저와 휴대폰에서의 모든 매크로는 실행되지 않고 있는 그대로 보존됩니다.

### 호환성은 눈대중이 아니라 측정으로

시각적 호환성은 측정으로 검증합니다. 기능마다 테스트 문서를 만들고, 실제 Word, Excel, PowerPoint가 만든 PDF와 ibisOffice가 그린 결과를 픽셀 단위로 비교합니다. ibisOffice가 저장한 파일은 Office에서 복구 없이 열리는지 확인합니다.

### GPU로 그리는 빠른 화면

화면은 GPU에서 그려집니다(macOS는 Metal, Windows는 DirectX, Linux는 Vulkan, 브라우저에서는 WebGPU). 그래서 스크롤, 확대/축소, 시트 전환이 매끄럽습니다. UI는 고성능 Zed 편집기를 위해 만들어진 UI 프레임워크인 GPUI로 구축되었습니다.

### 데스크톱과 브라우저

같은 Rust 코드가 네이티브 앱으로 실행되고, WebAssembly로 브라우저 안에서도 실행됩니다.

## 강점

- **Rust로 처음부터 새로 구현**: 오래된 오피스 제품군에서 물려받은 레거시 코드가 없습니다. 메모리 안전하고, 병렬로 동작하며, 빠릅니다.
- **렌더링 호환성을 절차로 보장**: 70,000개가 넘는 테스트가 ibisOffice의 출력을 Office의 출력과 픽셀 단위로 지속적으로 비교합니다.
- **모든 편집은 "명령"**: 모든 변경은 ID와 최종 값만 담은 명령을 거칩니다. 이것이 실행 취소와 다시 실행의 단위이며, 공동 편집에서 서버와 주고받는 단위이기도 합니다.
- **표준에 충실**: Office Open XML 국제 표준(ECMA-376 / ISO/IEC 29500 / JIS X 4191)에 따라 파일을 읽고 씁니다. 도형 윤곽선 같은 내장 정의는 Ecma가 배포하는 공식 ECMA-376 데이터를 수정 없이 사용합니다.
- **AI 네이티브, MCP 지원**: `ibisOffice --mcp`(Windows에서는 `ibisOffice-mcp.exe`)를 실행하면 ibisOffice가 MCP(Model Context Protocol) 서버로 동작합니다([AI 어시스턴트에서 ibisOffice 사용하기](mcp.md) 참고, 영문). Claude 같은 AI 어시스턴트가 Word, Excel, PowerPoint 파일을 열고, 텍스트, 셀, 표, 슬라이드를 읽고 편집하고, 편집을 취소하고, 저장하거나 내보낼 수 있습니다. 허용한 폴더에만 접근할 수 있습니다.
- **상업적 이용에 안전한 구성 요소만 사용**: 우리가 의존하는 모든 라이브러리는 Apache-2.0, MIT, BSD처럼 상업적 이용을 허용하는 라이선스를 따릅니다. copyleft 라이브러리는 사용하지 않습니다(모든 변경마다 `cargo deny`로 확인합니다).

## 동기

우리는 Google Drive와 같은 파일 저장 및 공유 서비스인 ibisStorage를 제공합니다. 이 서비스는 Office 파일을 온라인에서 미리 보고 편집해야 하며, 그것도 빠르고 정확하게, 서버에 부담을 주지 않고 해야 합니다. 그래서 ibisOffice를 만들고 있습니다.

## 속도

작을수록 빠릅니다. 괄호 안의 숫자는 각 제품이 ibisOffice보다 몇 배 오래 걸렸는지를 나타냅니다.

### 파일을 열고 첫 화면이 나올 때까지

앱이 이미 실행된 상태에서, 파일을 열라고 지시한 순간부터 첫 페이지(pptx는 첫 슬라이드, xlsx는 첫 시트의 첫 화면)가 완전히 표시될 때까지의 시간입니다.

<p align="center">
  <img src="../asset/benchmark-open-en.svg" alt="Opening Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| 파일 | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| 프레젠테이션(.pptx)<br>슬라이드 31장, 35.9 MB | **0.59초** | 2.16초 (3.7×) | 4.40초 (7.5×) | 4.75초 (8.1×) |
| 문서(.docx)<br>영문 140–154쪽, 0.12 MB | **0.45초** | 1.11초 (2.5×) | 1.70초 (3.8×) | 3.15초 (7.0×) |
| 스프레드시트(.xlsx)<br>시트 22개, 차트 29개, 수식 589,000개, 13.7 MB | **0.52초** | 14.07초 (27.0×) | 6.82초 (13.1×) | 9.36초 (17.9×) |

앱 창을 녹화(초당 최대 60프레임)하고, 영상에서 파일 열기 요청부터 화면이 더 이상 바뀌지 않을 때까지의 시간을 측정했습니다. 마지막 프레임은 눈으로 확인했습니다.

### 100만 행 CSV: 첫 화면 표시 시간

앱이 이미 실행된 상태에서, 100만 행 CSV 파일을 열라고 지시한 순간부터 첫 화면이 표시되어 보기, 스크롤, 확대/축소가 가능해질 때까지의 시간입니다.

<p align="center">
  <img src="../asset/benchmark-csv-en.svg" alt="1,000,000-Row CSV First View Speed Benchmark: ibisOffice vs Microsoft Excel, LibreOffice, ONLYOFFICE" width="100%">
</p>

| 파일 | ibisOffice | LibreOffice | Microsoft Excel | ONLYOFFICE |
|---|---:|---:|---:|---:|
| 대용량 CSV(.csv)<br>1,048,576행, 20열, 116 MB<br>*(첫 화면 표시 시간)* | **0.78초** | 11.30초 (14.5×) | 19.04초 (24.4×) | 137.3초* (176.0×) |

\* ONLYOFFICE는 100만 행 파일을 열지 못했습니다(5분 후 시간 초과). 30만 행 로드 시간(41.60초)의 3.3배로 추정한 값입니다.

### PDF로 변환

명령줄에서 변환을 시작한 순간부터 PDF가 완전히 기록될 때까지의 시간입니다.

<p align="center">
  <img src="../asset/benchmark-pdf-en.svg" alt="PDF Export Speed Benchmark: ibisOffice vs Microsoft Office, LibreOffice, ONLYOFFICE" width="100%">
</p>

| 파일 | ibisOffice | Microsoft Office | LibreOffice | ONLYOFFICE |
|---|---:|---:|---:|---:|
| 프레젠테이션(.pptx)<br>슬라이드 31장, 35.9 MB | **1.42초** | 8.40초 (5.9×) | 32.26초 (22.8×) | 5.87초 (4.1×) |
| 문서(.docx)<br>영문 140–154쪽, 0.12 MB | **0.69초** | 12.49초 (18.1×) | 3.45초 (5.0×) | 4.19초 (6.1×) |
| 스프레드시트(.xlsx)<br>시트 22개, 차트 29개, 수식 589,000개, 13.7 MB | **7.26초** | 42.94초 (5.9×) | 19.46초 (2.7×) | 24.89초 (3.4×) |

변환 방법: ibisOffice는 `ibisOffice --export pdf`, Microsoft Office는 AppleScript로 열어 PDF로 저장, LibreOffice는 `soffice --headless --convert-to pdf`, ONLYOFFICE는 앱에 포함된 x2t 변환기를 사용했습니다.

### 테스트 조건

- 환경: Apple M2 Pro, 메모리 16 GB, macOS 26.5.1. 버전: ibisOffice 0.1.0(개발 빌드), Microsoft Office 16.113.2, LibreOffice 26.8.0.3, ONLYOFFICE 9.4.0. 2026년 9월 29일~30일에 측정했습니다.
- 각 수치는 한 번 실행한 결과입니다. 모든 실행은 앱의 모든 프로세스를 종료한 상태에서 시작했습니다.
- 파일은 가상의 데이터와 메타데이터를 제거한 공개 문서로 만들었으며, `test/benchmark/`에 공개되어 있습니다.

## 사용 사례

### 데스크톱 앱(macOS, Windows, Linux)

- **일상에서 쓰는 오피스 소프트웨어**: Word, Excel, PowerPoint 문서를 만들고 편집하며, Office와 같은 형식으로 저장합니다.
- **받은 문서를 즉시 확인**: 이메일이나 채팅으로 받은 파일을 기다리지 않고 열어, Office에서 만든 그대로 읽을 수 있습니다. 대용량 통합 문서와 긴 프레젠테이션도 빠르게 열립니다.
- **PDF와 이미지로 내보내기**: 창을 열지 않고 명령줄에서 PDF나 PNG로 내보낼 수 있어, 서버에서 일괄 변환하고 자동으로 처리하기에 적합합니다.

### 웹 버전(WebAssembly + WebGPU)

- **아무것도 설치하지 않고 사용**: 브라우저에서 열기만 하면 데스크톱 앱과 같은 화면, 같은 렌더링으로 문서를 보고 편집할 수 있습니다. 소프트웨어를 설치할 수 없는 PC나 공용 PC에서도 동작합니다.
- **웹 시스템에 문서 보기와 편집 기능 넣기**: 업무 시스템, SaaS 제품, 포털 안에서 첨부된 Word, Excel, PowerPoint 문서를 그 자리에서 보고 편집할 수 있으며, Office에서 보는 것과 똑같이 보입니다.
- **문서를 서버로 보내지 않고 처리**: 렌더링과 편집이 브라우저 안에서 이루어지므로, 로컬 파일을 열어도 그 내용이 외부 서버로 전송되지 않습니다.

## 웹 시스템에 ibisOffice 추가하기

가장 빠른 방법은 npm입니다. 명령 한 줄이면 브라우저 버전이 프로젝트에 들어옵니다:

```sh
npm install @ibisjp/ibis-office
```

[`@ibisjp/ibis-office`](https://www.npmjs.com/package/@ibisjp/ibis-office) 패키지에는 편집기와, 페이지에서 가져와 사용하는 로더가 들어 있습니다. `npx ibis-office-copy public/ibisoffice`는 편집기를 서버가 제공하는 폴더에 복사하고, `npm update`는 다음 릴리스를 받아옵니다. npm을 쓰지 않는다면 아래의 압축 파일을 사용하세요.

브라우저 버전은 정적 파일 묶음입니다. [`ibisOffice-0.8.14-Web.zip`](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip)([v0.8.14](https://github.com/ibisjp/ibis-office/releases/tag/v0.8.14)의 브라우저 버전)을 내려받아 [SHA-256](https://github.com/ibisjp/ibis-office/releases/download/v0.8.14/ibisOffice-0.8.14-Web.zip.sha256)으로 검증한 뒤, 자신의 웹 서버에 두세요. 페이지는 `iframe`으로 이것을 불러오고, ibisOffice에 몇 가지 함수(파일 목록, 열기, 저장)를 제공합니다. 파일, 로그인, 권한은 시스템이 계속 관리하고, 편집기는 방문자의 브라우저에서 실행됩니다.

[브라우저 버전 삽입](web-embedding.md)(영문)에는 다운로드와 검증, 최소 설정(파일을 둘 위치, 서버 설정, 문서를 여는 가장 작은 페이지), 그리고 모든 옵션, 함수, 이벤트가 나와 있습니다.

## 빌드

```bash
git clone --recurse-submodules https://github.com/ibisjp/ibis-office.git
cd ibis-office
cargo build --release
```

- Windows에서는 `cargo build --release -p ibis-office-app`로 빌드하세요(전체 워크스페이스에는 Linux 전용 crate가 포함되어 있습니다). 앱은 `target\release\ibisOffice.exe`입니다.
- macOS에서는 `scripts/bundle-macos.sh --release`가 `target/release/ibisOffice.app`에 앱을 빌드합니다.
- Linux에서는 `scripts/bundle-linux.sh --release`가 `target/dist/ibisOffice-<version>-Linux.AppImage`에 AppImage를, `scripts/bundle-flatpak.sh --release`가 `target/dist/ibisOffice-<version>-Linux-<arch>.flatpak`에 Flatpak 번들을 빌드합니다(`flatpak-builder` 필요).
- 브라우저 버전은 `scripts/build-web.sh --release`로 빌드하고 `www/`를 서비스하세요(WebGPU 지원 브라우저: Chrome, Edge, Safari 26 이상).

## 구현된 기능

ibisOffice는 Word(.docx), Excel(.xlsx), PowerPoint(.pptx) 문서를 위한 포괄적인 기능을 구현하며, ECMA-376 사양을 엄격히 준수합니다.

세 가지 형식에 걸쳐 구현된 기능의 전체 목록(1,800여 항목)은 다음을 참고하세요(영문):

<p align="center">
  <b><a href="implemented-feature.md">Implemented Features</a></b>
</p>

## 라이선스

ibisOffice는 **AGPL-3.0-only와 상업용 라이선스로 이중 라이선스** 가 적용됩니다.

- **AGPL-3.0**: 오픈 소스로서 자유롭게 사용, 수정, 배포할 수 있습니다. 수정한 버전을 네트워크를 통해 서비스로 제공한다면, 그 소스 코드도 AGPL-3.0으로 공개해야 합니다. [LICENSE](../LICENSE)를 참고하세요.
- **상업용 라이선스**: ibisOffice를 AGPL-3.0 조건(소스 공개)을 충족할 수 없는 제품이나 서비스에 포함하려면 상업용 라이선스를 사용하세요. [COMMERCIAL-LICENSE.md](../COMMERCIAL-LICENSE.md)를 참고하세요.

ibisOffice의 모든 저작권은 ibis inc.가 보유하고 있으며, 이 때문에 두 가지 라이선스로 제공할 수 있습니다.

우리가 사용하는 구성 요소와 그 라이선스가 요구하는 고지 사항은 [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md)에 나열되어 있습니다(빌드별: [www/license.md](../www/license.md), [crates/ibis-office-app/macos/license.md](../crates/ibis-office-app/macos/license.md), [crates/ibis-office-app/linux/license.md](../crates/ibis-office-app/linux/license.md)). 우리가 수정한 GPUI(Apache-2.0) 포크는 [gpui-pre](https://github.com/ibisjp/gpui-pre), [gpui-pre-macos](https://github.com/ibisjp/gpui-pre-macos), [gpui-pre-windows](https://github.com/ibisjp/gpui-pre-windows), [gpui-pre-linux](https://github.com/ibisjp/gpui-pre-linux), [gpui-pre-wgpu](https://github.com/ibisjp/gpui-pre-wgpu), [gpui-pre-web](https://github.com/ibisjp/gpui-pre-web)으로 공개되어 있습니다.

## 기여하기

버그 보고, 요청, 수정 제안은 Issues에서 환영합니다(현재는 Pull Request를 받지 않습니다). 코드가 포함된 Issue는 [CLA](CLA.md)에 한 줄로 답변해 주시면 사용할 수 있습니다. 자세한 내용은 [CONTRIBUTING.md](CONTRIBUTING.md)(영문)를 참고하세요. 보안 문제는 Issues가 아니라 [SECURITY.md](SECURITY.md)에 나온 경로로 보고해 주세요.

## 상표

Microsoft, Microsoft Office, Microsoft 365, Word, Excel, PowerPoint는 미국 및 기타 국가에서 Microsoft Corporation의 등록 상표 또는 상표입니다. LibreOffice는 The Document Foundation의, ONLYOFFICE는 Ascensio System SIA의 등록 상표 또는 상표입니다. 그 밖의 모든 회사명과 제품명은 각 소유자의 등록 상표 또는 상표입니다. ibisOffice는 이들 회사와 관련이 없으며, 이들 회사의 승인이나 후원을 받지 않았습니다.

ibisOffice의 이름과 로고는 ibis inc.의 상표입니다. 사용 방법은 [TRADEMARK.md](TRADEMARK.md)(영문)를 참고하세요. ibisOffice를 기반으로 한 제품은 반드시 "Powered by ibisOffice"를 표시해야 합니다.

---

© ibis inc.
