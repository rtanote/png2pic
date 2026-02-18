# X68000 PICフォーマット PNG変換ツール — requirements.md

## 概要

PNG画像をX68000のデファクト標準画像形式であるPIC（柳沢PIC）に変換するツールの要件定義。
PICフォーマットの完全な理解に基づき、PNG→PIC変換パイプラインを実現する。

---

## FR-1: PICファイルの読み書き

### FR-1.1: PICヘッダの解析と生成

**AS A** 変換ツール開発者
**I WANT TO** PICファイルのヘッダを正しく読み書きできること
**SO THAT** 既存のPIC画像との完全な互換性を確保できる

**Acceptance Criteria:**

- WHEN PICファイルを読み込む
  THE SYSTEM SHALL 識別子 "PIC" (0x50, 0x49, 0x43) を検証する
- WHEN PICファイルを読み込む
  THE SYSTEM SHALL コメント領域（SJIS、0x1A終端）を正しくスキップまたは読み取る
- WHEN PICファイルを読み込む
  THE SYSTEM SHALL 0x1A の後の 0x00 をヘッダ開始として認識する
- WHEN ヘッダを解析する
  THE SYSTEM SHALL 以下のフィールドを正しく読み取る:
  - モード (2bytes, uint16 Big-Endian, 通常 0x0000)
  - 色数情報 (2bytes, uint16 Big-Endian: 4=16色, 8=256色, 15=32768色, 16=65536色)
  - 画像幅 (2bytes, Big-Endian)
  - 画像高さ (2bytes, Big-Endian)
- WHEN PICファイルを生成する
  THE SYSTEM SHALL Big-Endian (MC68000ネイティブ) バイトオーダーで出力する

### FR-1.2: カラーモード対応

**AS A** X68000ユーザー
**I WANT TO** X68000の全カラーモードに対応したPICファイルを生成できること
**SO THAT** 様々な画面モードで画像を表示できる

**Acceptance Criteria:**

- WHEN 65536色モードで出力する
  THE SYSTEM SHALL X68000のGRBI形式 (G:5bit, R:5bit, B:5bit, I:1bit) で色を格納する
- WHEN 32768色モードで出力する
  THE SYSTEM SHALL GRB各5bit + I=0 (合計16bit) で色を格納する
- WHEN 256色モードで出力する
  THE SYSTEM SHALL 256色パレット + パレットインデックスデータを格納する
- WHEN 16色モードで出力する
  THE SYSTEM SHALL 16色パレット + パレットインデックスデータを格納する

---

## FR-2: 圧縮・展開エンジン

### FR-2.1: PIC圧縮アルゴリズムの実装

**AS A** 変換ツール開発者
**I WANT TO** PICの圧縮アルゴリズムを正しく実装すること
**SO THAT** X68000上の既存PICローダー(pic.r, APICG等)で表示できるファイルを生成できる

**Acceptance Criteria:**

- WHEN 画像データを圧縮する
  THE SYSTEM SHALL 二次元拡張ランレングス法を使用する
- WHEN 連鎖情報を記録する
  THE SYSTEM SHALL 同一色の水平ラン開始座標を縦方向にリンクする（連鎖構造）
- WHEN ラン長を符号化する
  THE SYSTEM SHALL Elias gamma風可変長ビット符号を使用する
- WHEN 色キャッシュを管理する
  THE SYSTEM SHALL 128エントリのLRU（Least Recently Used）カラーキャッシュを使用する
- WHEN 圧縮データを出力する
  THE SYSTEM SHALL ビットストリームをMSBファーストで出力する

### FR-2.2: PIC展開（デコード）

**AS A** 変換ツール開発者
**I WANT TO** 既存PICファイルを正しく展開できること
**SO THAT** 変換結果の検証やPIC→PNG逆変換が可能になる

**Acceptance Criteria:**

- WHEN PICファイルを展開する
  THE SYSTEM SHALL 連鎖情報を辿って各ピクセルの色を復元する
- WHEN 展開結果を検証する
  THE SYSTEM SHALL 元画像と1ピクセルの差異もなく一致する（可逆圧縮のため）
- WHEN 不正なPICファイルを読み込む
  THE SYSTEM SHALL バッファオーバーランを起こさずエラーを報告する

---

## FR-3: PNG入力パイプライン

### FR-3.1: PNG読み込み

**AS A** X68000で画像を使いたいユーザー
**I WANT TO** 現代のPNG画像をPIC形式に変換できること
**SO THAT** 現代の画像素材をX68000で利用できる

**Acceptance Criteria:**

- WHEN PNGファイルを読み込む
  THE SYSTEM SHALL 8bit/16bit RGB, RGBA, グレースケール, パレットPNGに対応する
- WHEN アルファチャンネル付き画像を読み込む
  THE SYSTEM SHALL アルファを破棄するか、指定背景色で合成するオプションを提供する
- WHEN インターレースPNGを読み込む
  THE SYSTEM SHALL 正しくデインターレースして処理する

### FR-3.2: リサイズ

**AS A** X68000ユーザー
**I WANT TO** 画像をX68000の画面解像度に合わせてリサイズできること
**SO THAT** 画面モードに最適な画像を得られる

**Acceptance Criteria:**

- WHEN リサイズを指定する
  THE SYSTEM SHALL 以下のターゲット解像度をプリセットとして提供する:
  - 512×512（標準）
  - 256×256（ゲーム/スプライト用）
  - 768×512（高解像度）
  - 1024×1024（仮想画面最大）
- WHEN リサイズする
  THE SYSTEM SHALL Lanczos3またはバイキュービック補間を使用する
- WHEN アスペクト比を保持する設定の場合
  THE SYSTEM SHALL レターボックスまたはピラーボックスで余白を埋める
- WHEN X68000の非正方ピクセル表示を考慮する場合
  THE SYSTEM SHALL 15:9 または 3:2 のアスペクト比補正オプションを提供する

### FR-3.3: 減色

**AS A** X68000ユーザー
**I WANT TO** フルカラー画像をX68000の色数に減色できること
**SO THAT** 各カラーモードに適した画像を生成できる

**Acceptance Criteria:**

- WHEN 65536色に減色する
  THE SYSTEM SHALL RGB各8bit → GRB各5bit+I(1bit) への量子化を行う
- WHEN 256色/16色に減色する
  THE SYSTEM SHALL メディアンカット法またはオクツリー量子化でパレットを生成する
- WHEN ディザリングを適用する
  THE SYSTEM SHALL 以下のアルゴリズムから選択可能とする:
  - なし（ニアレストカラー）
  - Floyd-Steinberg（誤差拡散）
  - Bayer行列（組織的ディザ）
- WHEN X68000のGRBI色空間で量子化する
  THE SYSTEM SHALL I(輝度)ビットを適切に活用して色精度を最大化する

---

## FR-4: コマンドラインインターフェース

### FR-4.1: 基本操作

**AS A** ユーザー
**I WANT TO** コマンドラインから変換を実行できること
**SO THAT** スクリプトやバッチ処理に組み込める

**Acceptance Criteria:**

- WHEN `png2pic input.png -o output.pic` を実行する
  THE SYSTEM SHALL デフォルト設定（512×512, 65536色, ディザなし）でPICファイルを生成する
- WHEN `--colors 16|256|32768|65536` を指定する
  THE SYSTEM SHALL 指定色数で減色・出力する
- WHEN `--resize WxH` を指定する
  THE SYSTEM SHALL 指定解像度にリサイズする
- WHEN `--dither none|floyd|bayer` を指定する
  THE SYSTEM SHALL 指定ディザリングアルゴリズムを適用する
- WHEN `--info input.pic` を指定する
  THE SYSTEM SHALL PICファイルのヘッダ情報を表示する

---

## NFR: 非機能要件

### NFR-1: 互換性

- THE SYSTEM SHALL X68000実機上のpic.r v1.00以降で表示可能なPICファイルを生成する
- THE SYSTEM SHALL APICG (Advanced PIC Loader/Saver) で読み込み可能なファイルを生成する
- THE SYSTEM SHALL Big-Endianバイトオーダーを厳守する（MC68000ネイティブ）

### NFR-2: 開発環境

- Python 3.10以上（プロトタイプ実装）
- Pillow (PIL Fork) + NumPy（画像処理）
- C++17 以上（本番実装、xdev68k互換を見据える）

### NFR-3: 品質

- THE SYSTEM SHALL 可逆圧縮の性質を保証し、PIC→展開→PIC再圧縮で同一画像を得られること
- THE SYSTEM SHALL 既知のPICテスト画像との相互運用性テストを通過すること

---

## 用語集

| 用語 | 定義 |
|------|------|
| PIC | やなぎさわ（柳沢明）氏考案のX68000用可逆画像圧縮フォーマット |
| GRBI | X68000の16bitカラー形式。Green 5bit, Red 5bit, Blue 5bit, Intensity 1bit |
| 長さ符号化 | Elias gamma風可変長ビット符号。ラン長を効率的に表現する |
| 連鎖構造 | 色変化点を縦方向に追跡するPIC固有のデータ構造（稲妻符号化） |
| LRUキャッシュ | 最近使われた128色を双方向連結リングバッファで管理。7bitインデックスで参照 |
| APICG | GORRYさん開発のAdvanced PIC Loader/Saver。X68000上の代表的PIC対応ツール |
| pic.r | やなぎさわ氏本人が開発したオリジナルのPICローダー/セーバー |
