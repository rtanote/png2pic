# X68000 PICフォーマット PNG変換ツール — design.md

## 1. PICバイナリフォーマット仕様

### 1.1 ファイル全体構造

```
+------------------+
| 識別子 "PIC"     |  3 bytes: 0x50 0x49 0x43
+------------------+
| コメント領域     |  可変長, SJIS, 0x1A で終端
+------------------+
| ヘッダ           |  0x00 開始マーカー + 固定長フィールド
+------------------+
| 圧縮データ       |  可変長ビットストリーム
+------------------+
```

### 1.2 ヘッダ構造（コメント領域直後）

```
Offset  Size  Description
------  ----  -----------
0       1     開始マーカー: 常に 0x00
1       1     モードバイト (通常 0x00)
2       1     色数/ビット深度
              0x04 = 16色 (4bit)
              0x08 = 256色 (8bit)
              0x0F = 32768色 (15bit)
              0x10 = 65536色 (16bit)
3       2     画像幅 (Big-Endian, pixels)
5       2     画像高さ (Big-Endian, pixels)
```

注意: Pi形式と異なり、PIC形式の65536色/32768色モードではヘッダにパレットデータは含まれない。
16色/256色モードではヘッダ直後にパレットが続く。

全てのマルチバイト値はBig-Endian（MC68000ネイティブ）。

### 1.3 コメント領域の詳細

```
識別子 "PIC" の直後から開始
- SJIS エンコードのテキスト
- 作者名、ツール名、コメント等を含む
- 0x1A (EOF マーカー) で終端
- 0x1A の直後の 0x00 がヘッダの開始マーカー

例:
50 49 43                         ; "PIC"
83 65 83 58 83 67 8D EC 95 69   ; "テスト作品" (SJIS)
0D 0A                            ; CR LF
1A                               ; EOF marker
00                               ; ヘッダ開始
```

### 1.4 X68000 16bitカラー形式（GRBI）

```
MSB                                              LSB
Bit: 15  14  13  12  11  10   9   8   7   6   5   4   3   2   1   0
     G4  G3  G2  G1  G0  R4  R3  R2  R1  R0  B4  B3  B2  B1  B0  I

G[4:0] = Green (0-31)
R[4:0] = Red   (0-31)
B[4:0] = Blue  (0-31)
I      = Intensity (0: 通常, 1: 半段階明るく)
```

Intensityビットの効果:
- I=0: GRB各5bitそのまま → 32768色
- I=1: GRB各成分を半段階明るく補正 → 残り32768色
- 合計65536色

RGB888からGRBIへの変換:
```python
def rgb888_to_grbi(r, g, b):
    r5 = (r >> 3) & 0x1F
    g5 = (g >> 3) & 0x1F
    b5 = (b >> 3) & 0x1F
    # 各チャンネルの下位3bitの残差からIビットを決定
    residual = ((r & 0x07) + (g & 0x07) + (b & 0x07)) / 3.0
    i = 1 if residual >= 4.0 else 0
    return (g5 << 11) | (r5 << 6) | (b5 << 1) | i
```

GRBIからRGB888への逆変換:
```python
def grbi_to_rgb(grbi):
    g5 = (grbi >> 11) & 0x1F
    r5 = (grbi >> 6) & 0x1F
    b5 = (grbi >> 1) & 0x1F
    i  = grbi & 0x01
    # 5bit→8bit拡張 + Intensity補正
    r8 = min(255, (r5 << 3) | (r5 >> 2) + (i * 4))
    g8 = min(255, (g5 << 3) | (g5 >> 2) + (i * 4))
    b8 = min(255, (b5 << 3) | (b5 >> 2) + (i * 4))
    return (r8, g8, b8)
```

---

## 2. 圧縮アルゴリズム詳細

### 2.1 概念: 二次元拡張ランレングス + 連鎖

PIC圧縮は2つの概念の組み合わせ:

1. **水平ラン**: 同一色が横方向に連続する区間
2. **連鎖**: 同一色のランの開始座標を縦方向にリンクリスト構造で接続

```
画像イメージ（色番号）:
行0: AAABBBBCCCC
行1: AAAAABBCCCC
行2: AABBBBBBCCC

連鎖構造（色Aのラン開始x座標の縦リンク）:
行0:x=0 → 行1:x=0 → 行2:x=0

色Bの連鎖:
行0:x=3 → 行1:x=5 → 行2:x=2
```

展開時に連鎖情報（色境界線）が先に処理されるため、画面上を稲妻のように描画される。
これがPIC展開の視覚的特徴「稲妻走る」の正体。

### 2.2 Wyle符号化テーブル

デルタコード（色インデックス差分）の可変長ビット符号化:

```
【16色（4bit）モード】
Binary        Delta Code Range
1x            0-1
00x           2-3
010xx         4-7
011xxx        8-15

【256色（8bit）モード / 65536色の上位・下位バイト】
Binary            Delta Code Range
1x                0-1
00x               2-3
010xx             4-7
0110xxx           8-15
01110xxxx         16-31
011110xxxxx       32-63
0111110xxxxxx     64-127
0111111xxxxxxx    128-255
```

ビットはMSBファースト（0x80→0x01の順）で読み書きする。

### 2.3 Move-to-Frontデルタテーブル

色予測のための動的テーブル。直前の出力色に対して、次に来やすい色ほど
小さいデルタコードで表現する。

初期化:
```
table[a][b] = (num_colors + a - b) % num_colors
```

8色の場合の初期テーブル例:
```
a\b   0  1  2  3  4  5  6  7
  0:  0  7  6  5  4  3  2  1
  1:  1  0  7  6  5  4  3  2
  2:  2  1  0  7  6  5  4  3
  3:  3  2  1  0  7  6  5  4
  4:  4  3  2  1  0  7  6  5
  5:  5  4  3  2  1  0  7  6
  6:  6  5  4  3  2  1  0  7
  7:  7  6  5  4  3  2  1  0
```

参照と更新:
```
1. a = 直前の出力色（画像先頭では0）
2. b = ビットストリームから読んだデルタコード
3. output_color = table[a][b]
4. table[a] の行で output_color をインデックス0に移動（MTF操作）
   → 残りの要素はひとつずつ後ろにシフト
```

これにより、画像中で頻出する色遷移パターンは自動的に小さいデルタコード
（=短いビット列）で表現されるようになる。

### 2.4 繰り返しコマンド

デルタコードと交互に処理される。位置コード + 長さコードの組。

**位置コード（2-3ビット）:**
```
00  : 直前4バイトを繰り返す（直前2バイトが同一なら2バイト繰り返し）
01  : 1行上からコピー
10  : 2行上からコピー
110 : 1行上 + 1バイト先からコピー
111 : 1行上 + 1バイト前からコピー
```

バッファ先頭より前を参照する場合は、バッファ先頭の2バイトを繰り返しコピーする。
110/111の場合は先頭2バイトの逆順を使用。

**長さ符号化（可変長）:**
```
Binary        Length（バイトペア単位）
0             1  (= 2 bytes)
10x           2-3
110xx         4-7
1110xxx       8-15
11110xxxx     16-31
...           ...（同パターンで拡張）
```

**繰り返しシーケンスのルール:**
- 繰り返しコマンドは連続して処理される
- 次の位置コードが直前の位置コードと同一の場合、繰り返しシーケンス終了
- 終了後はデルタコード処理に戻る

### 2.5 展開ステートマシン

```
START:
  1. デルタコードを2つ処理（2ピクセル出力）
  2. 繰り返しシーケンス処理（最初の繰り返しは長さ-2バイト）

MAIN LOOP (バッファが満たされるまで):
  1. デルタコードを2つ処理（2ピクセル出力）
  2. 1ビット読む:
     - 1 → ステップ1に戻る（さらにデルタコード）
     - 0 → 繰り返しシーケンス処理、その後ステップ1に戻る
```

---

## 3. システムアーキテクチャ

```
┌──────────────────────────────────────────────────────┐
│                   png2pic CLI                        │
│  --colors, --resize, --dither, --info, -o            │
└──────────┬───────────────────────────────┬────────────┘
           │                               │
           ▼                               ▼
┌─────────────────────┐       ┌─────────────────────────┐
│   PNG Reader        │       │   PIC Reader (--info)   │
│   (Pillow/stb_image)│       │   Header parser         │
│   → RGB888 buffer   │       │   Decompressor          │
└──────────┬──────────┘       └─────────────────────────┘
           │
           ▼
┌─────────────────────┐
│   Resizer           │
│   Lanczos3/Bicubic  │
│   Aspect correction │
└──────────┬──────────┘
           │
           ▼
┌─────────────────────┐
│   Color Reducer     │
│   Median cut        │
│   Octree quantize   │
│   Floyd-Steinberg   │
│   Bayer dither      │
│   RGB→GRBI convert  │
└──────────┬──────────┘
           │
           ▼
┌─────────────────────┐
│   PIC Encoder       │
│   Header writer     │
│   Chain builder     │
│   Wyle encoder      │
│   MTF delta table   │
│   Bitstream writer  │
└──────────┬──────────┘
           │
           ▼
     output.pic (Big-Endian)
```

---

## 4. モジュール設計

```
png2pic/
├── main.py              # CLI エントリーポイント
├── pic_format.py        # PICバイナリ読み書き
│   ├── PicHeader       # ヘッダ解析/生成
│   ├── PicEncoder      # 圧縮エンジン
│   ├── PicDecoder      # 展開エンジン
│   └── BitStream       # ビット単位I/O
├── color.py             # 色空間変換
│   ├── rgb_to_grbi()   # RGB888→GRBI変換
│   ├── grbi_to_rgb()   # GRBI→RGB888変換
│   └── intensity_calc() # Iビット最適化
├── quantize.py          # 減色
│   ├── MedianCut       # メディアンカット
│   ├── OctreeQuant     # オクツリー量子化
│   └── Ditherer        # ディザリング
├── resize.py            # リサイズ処理
└── tests/
    ├── test_header.py
    ├── test_codec.py
    ├── test_roundtrip.py  # PIC→decode→encode→PIC一致テスト
    └── fixtures/          # テスト用PICファイル
```

---

## 5. データフロー: エンコード処理

```mermaid
sequenceDiagram
    participant User
    participant CLI
    participant PNGReader
    participant Resizer
    participant ColorReducer
    participant PICEncoder
    participant File

    User->>CLI: png2pic input.png -o out.pic --colors 65536
    CLI->>PNGReader: load(input.png)
    PNGReader-->>CLI: RGB888 buffer (W×H)

    CLI->>Resizer: resize(buffer, 512, 512)
    Resizer-->>CLI: resized RGB888 buffer

    CLI->>ColorReducer: reduce(buffer, 65536, dither=none)
    ColorReducer->>ColorReducer: RGB888 → GRBI per pixel
    ColorReducer-->>CLI: GRBI buffer (512×512 × 16bit)

    CLI->>PICEncoder: encode(grbi_buffer, width, height)
    PICEncoder->>PICEncoder: Build horizontal runs
    PICEncoder->>PICEncoder: Build vertical chains
    PICEncoder->>PICEncoder: Init MTF delta table
    PICEncoder->>PICEncoder: Encode via Wyle codes + repetition
    PICEncoder-->>CLI: PIC binary data

    CLI->>File: write(out.pic)
    File-->>User: output.pic (Big-Endian PIC file)
```

---

## 6. 設計上の判断事項

### 6.1 65536色モードのエンコード単位

65536色（16bit/pixel）の場合、色値は16bitだがPICの連鎖・デルタ処理は
バイト単位で行う。つまり16bitピクセルを上位バイト・下位バイトに分割して
それぞれ独立に圧縮する（各バイトに対して256エントリのMTFテーブルを使用）。

### 6.2 Iビット最適化戦略

Iビットの単純な閾値判定では、グラデーション画像でバンディングが発生する
可能性がある。以下の戦略を検討:

- **方式A（単純閾値）**: RGB下位3bitの平均が4以上でI=1
- **方式B（誤差最小化）**: I=0とI=1の両方で復元RGB888を計算し、元のRGB888
  との距離が小さい方を選択
- **方式C（ディザ併用）**: Iビット判定にもFloyd-Steinbergの誤差拡散を適用

プロトタイプでは方式Bを推奨。

### 6.3 Python vs C++ の分界点

| 処理 | Python | C++ |
|------|--------|-----|
| PNG読み込み | Pillow | stb_image / libpng |
| リサイズ | Pillow.resize() | 自前実装 or stb_image_resize |
| 減色 | NumPy + 自前実装 | 自前実装 |
| PICエンコード | 自前実装 | 自前実装（xdev68k互換） |
| BitStream | 自前実装 | 自前実装 |

Pythonプロトタイプで正確性を検証後、パフォーマンスクリティカルなPICエンコーダ
からC++に移植する。

---

## 7. 参考資料

- やなぎさわ（柳沢明）氏: PIC_FMT — PICフォーマット仕様書・サンプルソースコード
  https://www.vector.co.jp/soft/data/art/se003198.html
- GORRYさん: APICG ソースコード
  http://retropc.net/x68000/software/graphics/pic/apicg/
- mooncore.eu: Pi and PIC graphics formats（英語仕様解説）
  https://mooncore.eu/bunny/txt/pi-pic.htm
- Qiita tomotaco氏: Unityで柳沢PIC形式の画像を読込む（C#実装解説）
  https://qiita.com/tomotaco/items/705f79ae59368417aef8
- Wikipedia: PIC (画像圧縮)
  https://ja.wikipedia.org/wiki/PIC_(画像圧縮)
- GitHub: YanagisawaPicLoaderLib ソースコード
  https://github.com/doga-cganime/PlayAnimationImporter/tree/master/TotekanReader/YanagisawaPicLoaderLib
- Recoil Project: ブラウザベースPIC/Pi表示
  http://recoil.sourceforge.net/html5recoil.html
