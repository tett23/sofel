# ADR 0157: フォントファイルの検証とレイアウト損傷まとめの公開 API を追加する

Status: accepted-pending

## 文脈

外部の Rust ライブラリ利用者（ktav など）が `sofel-cli` の終了コードや標準出力の JSON Lines に頼らずにフォントファイルを検証するには、レイアウト損傷の集計構造と、入れ物展開から各フォント形式の検証振り分けまでを行う型付きの公開 API が要る。
現状では `DamageSummary` も形式振り分けも `sofel-cli` の内部にあり、ライブラリクレートからは利用できない。

## 調査した事項

現行 `HEAD`（`fd528cfa`）のソースコードを確認したところ、rev `84ffe6d9` から当該ファイル群への差分は無く、次の構造になっている。

- レイアウト損傷の集計構造 `DamageSummary`（`locations: BTreeMap<(Tag, u32), Vec<Kind>>`、`unchecked: BTreeMap<(Tag, u32), Vec<Kind>>`、`limits: BTreeSet<Tag>`）、単一フェイス検証 `validate_face`、コレクション集計 `total_text` と `total_json` は `sofel-cli` の非公開実装である（[validate.rs](../../crates/sofel-cli/src/validate.rs#L285-L574)）。
- 入れ物展開 `unpack`（[font_input.rs](../../crates/sofel-cli/src/font_input.rs#L20-L22)）から、Windows Bitmap (`FON ` と `FNT `)、`BDF `、`PCF `、`PFA `、`PFB `、裸 CFF (`version 1`)、Type 42、`PFR `、CID Type 1、CEF、`sfnt`、TTC と OTC コレクション、dfont までの振り分けは `validate::run`（[validate.rs](../../crates/sofel-cli/src/validate.rs#L111-L275)）の中に直書きされている。
- `sofel-read` は [scripts/deps.txt](../../scripts/deps.txt#L135) で `!no_alloc sofel-read` と定められている（[ADR 0094](0094-allocation-in-type1-and-bitmapfont.md)）。そのため、`BTreeMap`、`BTreeSet`、および `Vec` を保持する `DamageSummary` は `sofel-read` に置けない。
- `sofel-font` は `alloc` を使え、既に `sofel-read`、`sofel-type1`、`sofel-pfr`、`sofel-bitmapfont` に依存している（[scripts/deps.txt](../../scripts/deps.txt#L39-L43)）が、[ADR 0107](0107-container-unwrapping-outside-sofel-font.md) により圧縮入れ物展開の `sofel-container` へは依存しない。

## 実装すること

### クレートの配置と形式の範囲

レイアウト損傷のまとめと、展開済みバイト列に対する全形式検証の公開 API を **`sofel-font` の `validate` モジュール**（`#![no_std]`、`alloc`、`#![forbid(unsafe_code)]`）に置く。
そして、入れ物の展開（gzip、LZW、bzip2、WOFF、WOFF2）を含めて生バイト列一つをそのまま検証する入口として、新しいライブラリクレート **`sofel-validate`**（`#![no_std]`、`alloc`、`#![forbid(unsafe_code)]`、依存は `sofel-container` と `sofel-font`）を追加する。

検証の対象形式は `sfnt` とコレクションだけに絞らず、**CLI の `validate::run` と同じ全形式**（入れ物展開、Windows Bitmap、BDF、PCF、PFA、PFB、裸 CFF、Type 42、PFR、CID Type 1、CEF、sfnt、TTC と OTC、dfont）とする。
これは、`sofel-font` が既にすべての形式の検証器クレートへ依存しており追加の依存が増えないことと、CLI から形式振り分けの重複を完全に取り除けるためである。

### 公開する型と関数の署名

`crates/sofel-font/src/validate.rs`（`pub mod validate`）に次の型と関数を公開する。

```rust
use alloc::{collections::{BTreeMap, BTreeSet}, vec::Vec};
use sofel_read::{Diagnostic, Kind, Severity, Tag, sfnt::Sfnt};

/// One face's GDEF, GSUB and GPOS structural damage summary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayoutDamageSummary {
    /// Distinct `(table, offset)` pairs with layout warnings or errors and their reasons.
    pub locations: BTreeMap<(Tag, u32), Vec<Kind>>,
    /// Distinct `(table, source_offset)` pairs where traversal stopped early.
    pub unchecked: BTreeMap<(Tag, u32), Vec<Kind>>,
    /// Layout tables that reached the walk budget.
    pub limits: BTreeSet<Tag>,
}

impl LayoutDamageSummary {
    /// Returns `true` when neither `unchecked` nor `limits` is populated.
    pub fn complete(&self) -> bool;
    /// Returns the number of distinct damaged locations recorded.
    pub fn damage_count(&self) -> usize;
}

/// A validation diagnostic paired with an optional 0-based collection face index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontDiagnostic {
    pub font: Option<u32>,
    pub diagnostic: Diagnostic,
}

/// One face's layout damage summary paired with its collection face index when inside a collection or dfont.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceLayoutDamage {
    pub font: Option<u32>,
    pub summary: LayoutDamageSummary,
}

/// Validation result for one font file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileValidation {
    /// Diagnostics in emission order.
    pub diagnostics: Vec<FontDiagnostic>,
    /// Layout damage summaries for faces that have GDEF, GSUB, or GPOS tables.
    pub layout_damage: Vec<FaceLayoutDamage>,
    /// Total layout damage across `layout_damage` when validated as a collection or dfont with at least one layout summary.
    pub total_layout_damage: Option<CollectionLayoutDamage>,
}

/// Aggregated layout damage across faces of a TTC, OTC, or dfont container.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CollectionLayoutDamage {
    pub face_count: usize,
    pub damage_count: usize,
    pub complete: bool,
}

impl FileValidation {
    pub fn has_errors(&self) -> bool;
    pub fn error_count(&self) -> usize;
    pub fn warning_count(&self) -> usize;
}

/// Validates a single sfnt face and returns its diagnostics and layout damage summary if layout tables exist.
pub fn validate_sfnt(sfnt: &Sfnt<'_>) -> (Vec<Diagnostic>, Option<LayoutDamageSummary>);

/// Validates already-unwrapped font file bytes across all supported formats.
pub fn validate_unwrapped(bytes: &[u8]) -> FileValidation;
```

`crates/sofel-validate/src/lib.rs` に次の再公開と入口関数を置く。

```rust
pub use sofel_font::validate::{
    CollectionLayoutDamage, FaceLayoutDamage, FileValidation, FontDiagnostic,
    LayoutDamageSummary, validate_sfnt, validate_unwrapped,
};

/// Unwraps outer compression/WOFF containers up to the FreeType stream limit (`0x7fff_ffff`) and validates all supported formats.
pub fn validate(data: &[u8]) -> FileValidation;

/// Same as [`validate`], with an explicit unwrapped byte limit.
pub fn validate_with_limit(data: &[u8], max_bytes: usize) -> FileValidation;
```

### CLI と検査の更新

`crates/sofel-cli/src/validate.rs` は `font_input::unpack` を呼び出した後に（または直接 `sofel_validate::validate` を呼んで）`FileValidation` を受け取り、テキスト形式と `--json` 形式のフォーマットだけを受け持つ形に書き換える。
終了コードのルール（ファイル読み込み失敗やコマンド引数誤りのみ `2`、診断に `Severity::Error` が 1 件以上なら `1`、それ以外は `0`）と標準出力および標準エラー出力の全バイト列を従来の `sofel validate` と一致させる。

`crates/sofel-cli/Cargo.toml` の `[[bin]] name = "sofel-validate"` に `doc = false` を付け、`scripts/deps.txt` に `sofel-validate` の行（`sofel-container`、`sofel-font`、`!no_std`）と `sofel-cli` および `sofel-conformance` の依存、ならびに CI の `wasm32-unknown-unknown` と `wasm32-wasip1` 対象へ `sofel-validate` を追加する。

## 実装しないこと

ファイルシステムの読み込み（`&[u8]` のみを扱う）と JSON や人間向けテキストの整形を `sofel-font` や `sofel-validate` へ入れること。
`sofel-font` から `sofel-container` へ直接依存すること（[ADR 0107](0107-container-unwrapping-outside-sofel-font.md) を保つ）。
診断の `kind` ID、文言、作業上限値、および既に存在する `sofel_read::validate` の検査内容の変更。

## 不変条件

- I1: 有効および損傷したすべての `sfnt`、`TTC`/`OTC`、`dfont`、Type 42、CEF、裸 CFF、PFA/PFB、CID、PFR、BDF/PCF/FNT/FON、および外装圧縮入力において、`sofel-cli` の `validate::run` が標準出力に書くバイト列と終了コードは変更前と完全に一致する。
- I2: `LayoutDamageSummary` において `locations` は同じ `(table, offset)` の `Kind` を重複なく保持し、`complete()` は `unchecked` と `limits` がともに空のときのみ `true` を返し、`damage_count()` は `locations.len()` に等しい。
- I3: コレクションと `dfont` の各診断と `FaceLayoutDamage` の `font` は 0 始まりのフェイス番号 `Some(i)` になり、単一フォントと入れ物展開エラーの診断では `font` が `None` になる。`total_layout_damage` はコレクションまたは `dfont` でレイアウト表を持つフェイスが 1 つ以上のときのみ `Some` になる。
- I4: `sofel_validate::validate` と `sofel_font::validate` は任意の破損バイト列に対してパニックせず、`wasm32-unknown-unknown` と `wasm32-wasip1` で動作し、`#![forbid(unsafe_code)]` と `#![no_std]` を満たす。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 空バイト列、10 バイトの切り詰めデータ、壊れた gzip | 展開または読み取りエラーの `FontDiagnostic`（`font: None`）1 件を返し、パニックしない | I1, I3, I4 |
| 健全な単一 `sfnt`（レイアウト表なし、およびあり） | 後者のみ `layout_damage` が 1 件（`font: None`）、`total_layout_damage` は `None` | I1, I3 |
| 同一オフセットに同じ `Kind` が重複し別オフセットが `WorkLimit` に達する `GPOS` | 重複除去された `locations`、`limits` に `GPOS`、`complete() == false` | I2 |
| 2 フェイス以上の `TTC` で 2 フェイスが共に `GSUB` を持つ入力 | `FaceLayoutDamage` が 2 件（`Some(0)`, `Some(1)`）、`total_layout_damage` が `Some` | I1, I3 |
| `TTF`、`WOFF2`、`CEF`、`PFA`、`PFB`、`CID`、`PFR`、`BDF`、`PCF`、`FNT`、および `FON` | 各形式に対応する検証器へ振り分けられ、CLI の出力バイト列が変わらない | I1, I4 |

## 受けいれ条件

- A1: `sofel-cli` の `validate` が `sofel_validate::validate` を使う形になり、既存の全 CLI 検証テストおよび全コーパスに対する変更前後の標準出力と終了コード比較が一致する。
- A2: `scripts/check-deps.sh` が通り、`sofel-validate` と `sofel-font` の `wasm32-unknown-unknown` ビルドおよび `wasm32-wasip1` 単体テストが通る。

## テスト設計

- I1：`adr0157_i1_cli_validate_bytes_and_exit_code_match_before` で、単一 `sfnt`、コレクション、外装圧縮、各旧形式、損傷フォントに対する `validate::run` のテキストおよび `--json` 出力がフィクスチャ／旧出力と 1 バイトも違わないことを確かめる。
- I2：`adr0157_i2_damage_summary_deduplicates_and_tracks_completeness` で、重複理由の排除、`unchecked`、`WorkLimit`、`complete()`、`damage_count()` を確かめる。
- I3：`adr0157_i3_collection_and_single_face_damage_indices` で、単一フォント、レイアウト無しフェイス混在コレクション、`dfont` における `font` 番号と `total_layout_damage` の有無を確かめる。
- I4：`adr0157_i4_validate_never_panics_on_truncated_or_corrupt_containers` で、空、短スライス、壊れた gzip、壊れた WOFF2、壊れた `sfnt` を確かめる。
- A1、A2：`scripts/check-deps.sh`、既存の `sofel-cli` と `sofel-conformance` テスト、および `wasm32` テストを実行する。

## トレードオフ

`sofel-validate` クレートを 1 つ増やすことになるが、[ADR 0107](0107-container-unwrapping-outside-sofel-font.md) が定めた「`sofel-font` を圧縮展開器から切り離す」境界を破らずに、利用側へ 1 関数の検証入口を渡せる。
一方、`sofel-container` に `validate` を置く案は `sofel-container` に検証責務と `sofel-font` 依存を混ぜるため採らなかった。
もし外装展開の不要な呼び出し側であれば `sofel-validate` を入れずに `sofel_font::validate` だけを使うこともできる。

## 参考文献

- [クレートの層と依存の向き](0003-crate-layers.md)
- [フォント検証と損傷集計の CLI](0065-legacy-faces-and-webfonts.md)
- [入れ物展開の分離](0107-container-unwrapping-outside-sofel-font.md)
- [CLI の validate 実装](../../crates/sofel-cli/src/validate.rs)
