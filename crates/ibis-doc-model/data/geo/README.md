# Natural Earth 地図境界データ（世界 242 国・地域 ＋ 日本 47 都道府県）

ibisOffice の地図グラフ（`chartEx` `layoutId="regionMap"`、`K0242`）を描画するための軽量境界データです。

## 出典・ライセンス

- **出典**：Natural Earth v5.1.1（https://www.naturalearthdata.com/）
- **ライセンス**：Public Domain（`LICENSE` 参照、商用利用・改変・再配布可）
- **取得元アーカイブ（公式 CDN）**：
  - `ne_50m_admin_0_countries.zip`（v5.1.1）
    - URL：`https://naciscdn.org/naturalearth/50m/cultural/ne_50m_admin_0_countries.zip`
    - SHA-256：`5fed433373581fa648920435f937d95f2d3c0200e067409c6478dcdf1b853139`
  - `ne_10m_admin_1_states_provinces.zip`（v5.1.1、`iso_a2 == "JP"` の 47 都道府県のみ抽出）
    - URL：`https://naciscdn.org/naturalearth/10m/cultural/ne_10m_admin_1_states_provinces.zip`
    - SHA-256：`efc59726337323058f9446210adc96673179cd344e053666ee3d28cb58ba2b05`

## GADM 由来列の除外

Natural Earth Terms of Use に従い、Admin 1 の属性表に含まれる GADM 由来列（`gadm_level` 等）は一切読み取らず除外しています。抽出した列は以下の標準識別子・名称・ラベル座標および純粋なポリゴン座標のみです。

- **Admin 0（世界 242 地域）**：`ISO_A2`, `ISO_A2_EH`, `ISO_A3`, `ISO_A3_EH`, `ADMIN`, `NAME`, `NAME_LONG`, `NAME_EN`, `NAME_JA`, `FORMAL_EN`, `GEOUNIT`, `NAME_CIAWF`, `NAME_ALT`, `LABEL_X`, `LABEL_Y`
- **Admin 1（日本 47 都道府県、`iso_a2 == "JP"`）**：`iso_a2`, `iso_3166_2`, `name`, `name_en`, `name_ja`, `name_local`, `name_alt`, `latitude`, `longitude`

## 加工・生成手順

`scripts/build-geo-data.py` で上記 2 アーカイブから `world-and-japan.geo.zst` を生成します。

- ポリゴン簡略化（Douglas-Peucker）：世界 `0.14°`（小島嶼面積閾値 `0.015 deg²`、最大 24 リング）、日本 47 都道府県 `0.025°`（小島嶼面積閾値 `0.003 deg²`、経度 `122.0°E..146.5°E` 外の遠隔極小岩礁除外、最大 16 リング。各地域とも最大リングは必ず保持）。
- 座標量子化：経度 `round(lon * 180.0)`・緯度 `round(lat * 360.0)` の 16 ビット符号付き整数（`IBISGEO1` バイナリ形式）。
- 圧縮：zstd レベル 19（`world-and-japan.geo.zst`：`70,812` バイト）。
- `world-and-japan.geo.zst` SHA-256：`93abcf916410a2da8906f3c9253ee5b9b7d437f8132020a8f3ee919396e36919`

```bash
python3 -X utf8 scripts/build-geo-data.py <Natural Earth zip の配置フォルダ>
```
