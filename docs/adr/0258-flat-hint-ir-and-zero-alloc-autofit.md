# ADR 0258: TrueType バイトコードのフラット IR 化と autofit のゼロ確保化

Status: discarded {"depends":["docs/adr/0250-reuse-tt-hint-and-autohint-work-buffers.md"]}

## 文脈

[ADR 0250](0250-reuse-tt-hint-and-autohint-work-buffers.md) の実装により、TrueType ネイティブヒンティング（`tt_hint`）のグリフ毎 `self.clone()` と `Vec<HintPoint>` 再確保は解消し、`hint_other/tt_hint_warm_16px/roboto` は `50.11 ms`（`29,847` 回確保）から `2.76 ms`（`34` 回確保）へ短縮した（[post-adr0252-bench-and-speedups.md](../research/2026-12-18-post-adr0252-bench-and-speedups.md)）。
しかし、FreeType `2.15.0` と比べて `0.50x` 以下（2 倍以上の速度差）を目指す観点では、`tt_hint` と自動ヒンタ（`autofit`）の両方に依然として構造的なオーバーヘッドが残っている（[beating-hb-ft-by-2x.md](../research/2026-12-18-beating-hb-ft-by-2x.md)）。

実測の比較を見ると、`diverse` ベンチマークの `sofel_hint_native_v40` は FreeType 比 `0.580x`（`N=100`）から `0.807x`（`N=100000`）にあり、同 `sofel_hint_auto` は `0.911x`（`N=10000`）から `1.052x`（`N=100`）に留まっている（[diverse-post-adr0252.txt](../research/2026-12-18-post-adr0252-bench/raw/diverse-post-adr0252.txt)）。
さらに `bench` スイートの `autohint 16px normal` および `light` では、多くのフォントで FreeType 比 `1.07x` から `2.02x` の遅れが残り（[bench-post-adr0252.tsv](../research/2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv)）、`autofit_warm_16px_normal` でも依然として `158` から `233` 回（`205` から `376 KB`）のヒープ確保が起きている（[post-adr0252-alloc-summary.tsv](../research/2026-12-18-post-adr0252-bench/raw/post-adr0252-alloc-summary.tsv)）。

本 ADR は、`tt_hint` における事前展開済みフラット IR 化と `autofit` における `AutofitScratch` 統合および座標変換とメトリクスのゼロ確保化によって、FreeType との完全一致および `#![no_std]` と既存の `unsafe` 禁止境界を保ったまま両経路を高速化する設計を定める。
あわせて、TrueType バイトコード VM 単体には C 版 `ttinterp.c` と同等の逐次実行限界がある点を踏まえ、実測ベンチマークで明確な短縮が得られない場合の切り戻しおよび `discarded` 判定基準を定める。

## 調査した事項

対象とした両モジュールの現実装には、以下の実行時オーバーヘッドとヒープ確保が残っている。

- `crates/sofel-outline/src/tt_hint.rs`:
  - `Definitions<K>`（`L17-L55`）が `Bodies<K> = BTreeMap<K, Box<[u8]>>` を用いており、`CALL`（`0x2b`）と `LOOPCALL`（`0x2a`）（`L2043-L2066`）および `IDEF` 呼び出し（`L2217-L2226`）のたびに `def_body`（`L59-L68`）で `BTreeMap` を探索し、ローカル定義時は `body.to_vec()` で複製している。
  - `execute_frame`（`L1391-L2231`）は、`fpgm` で定義済みでキャッシュされている関数本体に対しても、実行ごとに `next(&mut code)`（`L248-L271`）で生バイト列から命令長とプッシュ長を復号し、`0x40`/`0x41`/`0xb0..=0xbf`（`L2067-L2087`）で毎回ビッグエンディアン `i16` 変換を実行している。
  - `IF`（`0x58`、`L2184-L2188`）の偽分岐と `ELSE`（`0x1b`、`L2215`）は `skip_block(&mut code, ...)`（`L274-L285`）を呼び、スキップ区間内の命令を毎回逐次デコードしている。
  - `Interpreter::prepare_programs`（`L966-L999`）がサイズキャッシュ構築時に `fpgm` と `prep` を 1 回実行しており、この時点で `fpgm` の `FDEF` と `IDEF` および `prep` 本体をフラット IR へ変換する余地がある。
  - `State`（`L589-L618`）は [ADR 0250](0250-reuse-tt-hint-and-autohint-work-buffers.md) 後も `instructions: Bodies<u8>` と `functions: Bodies<u16>`（いずれも `BTreeMap`）を保持し、`reset_work`（`L1151-L1162`）で検査している。
- `crates/sofel-outline/src/autofit/mod.rs` および `crates/sofel-outline/src/autofit/hints.rs`:
  - `AutoHintCache`（`mod.rs:216-239`）がグリフ単位の作業領域である `hints: GlyphHints`（`L226`）と `coords: (Vec<i64>, Vec<i64>)`（`L233`）を所有し、`hint`（`L1204-L1205, L1312, L1325`）が毎グリフ `core::mem::take` で出し入れしている。
  - `hint`（`mod.rs:1252-1255, L1277, L1319-L1324`）では、`scratch.points`（`Point { x: i32, y: i32 }`）から `coords`（`Vec<i64>`）へ複製し、`hints.reload` で `GlyphHints::points` へ再複製し、`hints.save` で `coords` へ書き戻した後、`pp1x` を減算して `scratch.points` へ再書き出しする 3 重の配列コピーが発生している。
  - `GlyphHints::reload`（`hints.rs:294-368`）は毎グリフ `self.points.resize(n, HintPoint::default())`（`L301`）で全点（`13` フィールド）をゼロ初期化した直後に主要フィールドを上書きし、さらに Latin のチルダ調整でしか使わない `contour_y_minima` と `contour_y_maxima`（`L306-L307`）も毎回 `resize(nc, 0)` でゼロ初期化している。
  - `Axis::new_edge`（`hints.rs:271-289`）は `self.edges.insert(at, Edge::default())`（`L287`）を呼び、新しいエッジ挿入ごとに後続の `Edge` 要素をシフトしている。
  - `autofit::load`（`mod.rs:1135-L1142`）は、`lib.rs:1015` の `Outlines::load_auto_hinted` で既に判定済みの `VARC` テーブル存在と `Varc::new` を再実行し、さらに `cache.shaping.clone()`（`L1142`）で毎グリフ `Arc` 参照カウントを増減させている。
  - `scaled_slot`（`mod.rs:1045-1076`）はキャッシュミス時に `StyleMetrics` を `.cloned()`（`L1060`）し、満杯時の追い出し（`L1073`）で `ScaledSlot` ごと `LatinMetrics`（`widths`、`blues`、`reverse_charmap` の各 `Vec`）または `CjkMetrics` を破棄して再確保している。
- `crates/sofel-outline/src/autofit/latin.rs` および `crates/sofel-outline/src/autofit/cjk.rs`:
  - `latin::init_widths`（`latin.rs:149-154`）がスタイル初期化ごとに新しい `GlyphHints::default()` を確保している。
  - `latin::init_blues`（`latin.rs:211-212, L518`）がブルー文字列ごとに `flats: Vec::new()`、`rounds: Vec::new()`、および `sorted: Vec<usize>` を確保し、`cjk::init_blues`（`cjk.rs:90-91`）も `fills` と `flats` を毎回確保している。
  - `latin::reverse_character_map`（`latin.rs:620-652`）は `map.insert`（`L639, L647`）による線形シフトで構築している。
- 制約の確認（`crates/sofel-outline/src/lib.rs`、`Cargo.toml`）：
  - `crates/sofel-outline/src/lib.rs:62-64` は `#![no_std]` と `#![deny(unsafe_code)]` を課しており、`unsafe` は [ADR 0144](0144-cache-native-truetype-size-preparation.md) の `tt_prepared.rs` のみに限定されている（`lib.rs:93-94`、`Cargo.toml:16`）。

## 実装すること

### 1. TrueType バイトコードのフラット IR 化（`tt_hint.rs`）

`fpgm` の `FDEF` と `IDEF` および `prep` を事前復号済みのフラット命令列 `HintProgramIr` へ変換し、実行時の逐次バイト復号、プッシュ数値の再パース、`skip_block` 走査、および `BTreeMap` 検索を廃止する。

第一に、`DecodedOp` と `HintProgramIr` を導入する。
各命令は固定幅の `DecodedOp`（オペコード `u8`、元のバイトオフセット `u32`、および即値または分岐先を表すペイロード）として連続配列へ展開する。
`0x40`（`NPUSHB`）、`0x41`（`NPUSHW`）、`0xb0..=0xbf`（`PUSHB`/`PUSHW`）の即値はコンパイル時に符号拡張済みの `i64` 値へ展開して連続配列 `push_values` に格納し、`DecodedOp` には `(start, len)` の範囲だけを保持する。
`IF`（`0x58`）には偽時に飛び越す `ELSE` 直後または `EIF` 直後の命令インデックス `false_pc` を、`ELSE`（`0x1b`）には `EIF` 直後の命令インデックス `end_pc` を事前計算して埋め込み、`skip_block` を廃止する。

第二に、動的相対ジャンプと未到達バイトへのフォールバック境界を保つ。
`JMPR`（`0x1c`）、`JROT`（`0x78`）、`JROF`（`0x79`）は実行時スタック値からジャンプ先バイトオフセット `target` を求めるため、`DecodedOp::byte_offset` の昇順配列に対する二分探索（または小規模プログラム用の直接索引）で命令インデックス `pc` へ解決する。
もし悪意あるフォントまたは異常フォントで命令境界の途中にジャンプした場合に備え、元バイト列へのフォールバック復号（または `InvalidArgument`/FreeType 同一動作の境界処理）を残す。
さらに、プログラム末尾や未実行分岐に切れた `PUSH` や不正命令列が含まれる場合に事前コンパイル全体が失敗すると FreeType と挙動が食い違うため、復号エラーは `DecodedOp::DecodeError(Error)` として IR 末尾に埋め込み、実行がその命令に到達した時点でのみエラーを返す。

第三に、`BTreeMap` ベースの `Bodies<K>` と `Definitions<K>` をフラット表へ置き換える。
`Interpreter` が共有する `fpgm` と `prep` 由来の関数定義は、連続添字配列 `dense: Box<[u32]>`（例として ID `0..256` 相当の密配列、未定義は `u32::MAX`）と希少な大 ID 用のソート済み配列 `sparse: Box<[(u16, u32)]>` および `Box<[HintProgramIr]>` で保持し、通常の `CALL`/`LOOPCALL` を $O(1)$ で参照する。
`IDEF` 命令（`0x89`）は `[u32; 256]`（未定義は `u32::MAX`）の固定長配列で $O(1)$ 引きし、グリフ内で関数または命令を局所上書きした場合のみ `Work` 側の `local_defs: LocalDefs`（通常空で確保ゼロ）へ追加して `reset_work` でクリアする。

第四に、グリフ毎のプログラム（`glyf` バイト列）も `Work::glyph_ir: HintProgramIrBuf` に高速復号して再利用する。
`Work::glyph_ir` は `Vec<DecodedOp>` と `Vec<i64>` の容量をグリフ間で保持するため、ウォームアップ後の定常状態ではヒープ確保が 0 回となり、`execute_frame` を単一の `ops: &[DecodedOp]` ループに統一できる。
なお、ループも分岐も持たない単純なグリフ命令列では、IR バッファへの事前書き込みコストが実行短縮を上回る可能性もあるため、ベンチマーク計測で直接バイト実行との差を検証する。

### 2. `autofit` のゼロ確保化と 3 重配列コピーの排除

`autofit` のグリフ単位作業状態と初期化一時バッファを `sofel_outline::Scratch` 内の `AutofitScratch` へ移し、座標配列の多重コピー、毎グリフのゼロ初期化、および `AutoHintCache` スロット更新時のヒープ確保を排除する。

第一に、`AutofitScratch` を定義して `sofel_outline::Scratch` に保持させる（[ADR 0250](0250-reuse-tt-hint-and-autohint-work-buffers.md) の `tt_hint::Work` と同じ配置方針）。
`AutofitScratch` は `GlyphHints`、エッジとセグメントの作業容量、およびメトリクス初期化用の再利用ベクタ群（`flats`、`rounds`、`fills`、`sorted`）を保持する。
これにより `AutoHintCache` から `hints: GlyphHints` と `coords: (Vec<i64>, Vec<i64>)` を削除でき、`hint` 関数での `core::mem::take` の往復と、キャッシュなし呼び出し（`HintMode::Auto`）を含む連続処理での `GlyphHints` 容量の再確保がなくなる。

第二に、`coords: (Vec<i64>, Vec<i64>)` と 3 重座標コピーを廃止する。
`GlyphHints::reload_points` が `scratch.points`（`&[Point]`）、`&[u8]`（`tags`）、および `&[usize]`（`ends`）を直接読み取って `HintPoint` を初期化し、`orientation_is_postscript_points` も `&[Point]` を直接走査する。
ヒンティング完了後は `GlyphHints::save_points` が `pp1x` 減算と `scratch.points` および `scratch.tags` への書き戻しを 1 パスで直接実行する。
同じ仕組みを `UnscaledWork` にも適用し、`Unscaled::fill` での `Vec<i64>` 複製を省く。

第三に、`GlyphHints::reload_points` の全点ゼロ初期化と `Axis::new_edge` の `Vec::insert` を改める。
`reload_points` は `self.points` の長さを調整する際、既存容量内の要素へ全フィールドを直接代入し（`resize(n, HintPoint::default())` の事前ゼロ埋めを行わない）、`contour_y_minima` と `contour_y_maxima` はチルダ調整が有効な `compute_vertical_extrema` 到達時にのみ長さを設定する。
`Axis::new_edge` は `edges.push(edge)` と `edges[at..].rotate_right(1)`（または `copy_within`）へ置き換えて `Vec::insert` の重複構築を省き、さらに `HintPoint`、`Segment`、`Edge` の点およびセグメント参照インデックスを `usize`（8 バイト）から `u32`（4 バイト、未設定は `u32::MAX` センチネル）へ縮小して構造体サイズと移動量を減らす。

第四に、`AutoHintCache` 側の定常確保と重複チェックを除く。
`AutoHintCache::scaled` を固定長配列 `[Option<ScaledSlot>; SCALED_SLOTS]`（`SCALED_SLOTS = 8`）へ改め、キャッシュ置換時は既存スロットの `StyleMetrics` 内部 `Vec` 容量を `clone_from` で上書き再利用する。
`LatinMetrics::reverse_charmap` はスケール不変のデータであるため `Arc<[(u32, u32)]>` として共有し、`scaled_slot` での複製コストとヒープ確保を完全にゼロにする。
加えて、`autofit::load` における `cache.shaping.clone()`（`Arc` 参照カウント操作）と `Outlines::load_auto_hinted` 経由の二重 `Varc::new` 検査を整理し、`latin::reverse_character_map` の `map.insert` を `push` と `sort_unstable_by_key` へ置き換える。

## 実装しないこと

- 非ヒント時の `Outlines::draw` の 1 パス化、CFF `PrivateDict` キャッシュ、および `gvar` タプル走査の高速化（これらは [ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md) の対象とする）。
- `Outlines` 構造体内部への `AutoHintCache` の暗黙キャッシュ（[ADR 0003](0003-crate-layers.md) および [ADR 0172](0172-autohint-cache-for-property-loads.md) の不変条件を維持する）。
- TrueType バイトコード命令（v35 と v40）および自動ヒンタの数値丸め仕様と座標計算仕様の変更（[ADR 0064](0064-freetype-hinting-and-render-modes.md) および [ADR 0180](0180-truetype-loop-and-jump-limits.md) の FreeType 完全一致を維持する）。
- JIT コンパイルや `unsafe` コードの追加（`crates/sofel-outline` の `#![no_std]` および `tt_hint` と `autofit` の `unsafe` ゼロ制約を維持する）。

## 型とデータ構造

`crates/sofel-outline/src/tt_hint.rs` に追加および変更する主要型は次のとおりである。

```rust
#[derive(Clone, Copy, Debug)]
enum DecodedOp {
    /// 通常命令（`opcode` と元プログラム中のバイト位置 `byte_offset`）。
    Op { opcode: u8, byte_offset: u32 },
    /// `NPUSHB` / `NPUSHW` / `PUSHB` / `PUSHW` の事前展開済みスライス。
    Push {
        byte_offset: u32,
        start: u32,
        len: u16,
    },
    /// `IF (0x58)`: 条件偽時のジャンプ先命令インデックス（`ELSE` 直後または `EIF` 直後）。
    If { byte_offset: u32, false_pc: u32 },
    /// `ELSE (0x1b)`: `EIF` 直後の命令インデックス。
    Else { byte_offset: u32, end_pc: u32 },
    /// 末尾の切れた命令列など、実行到達時にのみ報告する復号エラー。
    DecodeError(Error),
}

#[derive(Clone, Debug, Default)]
struct HintProgramIr {
    ops: Box<[DecodedOp]>,
    push_values: Box<[i64]>,
    /// 非線形ジャンプ（`JMPR` 等）時のバイトオフセット解決用元スライス長。
    raw_len: usize,
}

#[derive(Clone, Debug, Default)]
struct HintProgramIrBuf {
    ops: Vec<DecodedOp>,
    push_values: Vec<i64>,
    raw_len: usize,
}

/// `BTreeMap<u16, Box<[u8]>>` を置き換える共有関数表。
#[derive(Clone, Debug, Default)]
struct FunctionTable {
    programs: Box<[HintProgramIr]>,
    dense: Box<[u32]>,
    sparse: Box<[(u16, u32)]>,
}

/// `BTreeMap<u8, Box<[u8]>>` を置き換える 256 エントリ直接参照表（未定義は `u32::MAX`）。
#[derive(Clone, Debug)]
struct InstructionTable {
    programs: Box<[HintProgramIr]>,
    by_opcode: [u32; 256],
}

#[derive(Clone, Debug, Default)]
struct LocalDefs {
    functions: Vec<(u16, HintProgramIrBuf)>,
    instructions: Vec<(u8, HintProgramIrBuf)>,
}

pub(crate) struct Work {
    state: State,
    stack: Vec<i64>,
    glyph_ir: HintProgramIrBuf,
    local_defs: LocalDefs,
}
```

あわせて `crates/sofel-outline/src/autofit/mod.rs`、`hints.rs`、`latin.rs`、および `crates/sofel-outline/src/lib.rs` の関連型を次のように改める。
`sofel_outline::Scratch` 内では、`AutofitScratch` は既存の `tt_hint::Work` および [ADR 0254](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md) の `DarkeningTape` と独立したフィールドとして並存する。

```rust
/// `sofel_outline::Scratch` が保持する自動ヒンタのグリフ毎および初期化用作業領域。
#[derive(Clone, Debug, Default)]
pub(crate) struct AutofitScratch {
    hints: GlyphHints,
    flats: Vec<i64>,
    rounds: Vec<i64>,
    fills: Vec<i64>,
    sorted: Vec<usize>,
}

pub struct Scratch {
    // 既存フィールド群（`DarkeningTape` 等、ADR 0254）...
    tt_hint: tt_hint::Work,
    autofit: autofit::AutofitScratch,
}

pub struct AutoHintCache {
    glyph_styles: Vec<u16>,
    fallback_style: u16,
    default_style: u16,
    metric_slots: [u8; STYLES.len()],
    metrics: Vec<StyleMetrics>,
    italic: bool,
    fixed_width: bool,
    shaping: Option<Arc<AutoHintShapingData>>,
    /// 固定長インラインスロット（`clone_from` で既存 `Vec` 容量を再利用）。
    scaled: [Option<ScaledSlot>; SCALED_SLOTS],
    scaled_len: u8,
    next_slot: usize,
    unscaled: UnscaledWork,
    script_variant: Option<Box<ScriptVariant>>,
}
```

## 不変条件

- I1: 任意の `fpgm`、`prep`、および `glyf` バイトコード（`IF`/`ELSE`/`EIF` の入れ子、`JMPR`/`JROT`/`JROF` の前後ジャンプ、`CALL`/`LOOPCALL`、`FDEF`/`IDEF` の局所再定義、および未到達分岐や末尾の不正バイトを含む）を `HintProgramIr` 経由で実行した結果（輪郭点座標、タグ、進行幅、およびエラー種別）は、従来の生バイト逐次デコード実行および FreeType の結果とビット一致する。
- I2: `HintProgramIr` の実行は、従来の `Budget` 規則（[ADR 0180](0180-truetype-loop-and-jump-limits.md) の `MAX_RUNNABLE_OPCODES`、負ジャンプ上限、`LOOPCALL` 回数上限、`MAX_CALL_DEPTH`、および `ENDF` 命令カウント）を一切緩めず同一の箇所で停止する。
- I3: 同一サイズと同一準備済み `Interpreter` のもと、ウォームアップ済みの `Scratch` を再利用して `load_truetype_v35_with_advance` と `load_truetype_v40` を連続実行する際（グリフ本体が局所 `FDEF` または `IDEF` を含まない限り）、`tt_hint` 起因のヒープ確保回数は 0 回、確保バイト数は 0 バイトである。
- I4: 任意の有効なフォント、スクリプト（Latin、CJK、Indic、Dummy）、ターゲット（`Normal`、`Light`、`Mono`、`Lcd`、`VerticalLcd`）、およびチルダ等のアクセント調整対象グリフに対し、`AutofitScratch` と直接座標読み書き経路を用いた `load_auto_hinted` の輪郭点座標、タグ、および進行幅は、従来の `coords` 経由実行および FreeType とビット一致する。
- I5: 対象スタイルの初期メトリクスが構築済みで `Scratch` がピーク容量へウォームアップされた後、`load_auto_hinted` を連続実行する際、`SCALED_SLOTS`（8 スロット）を超えるサイズやターゲットや `increase_x_height` の切り替えによるスロット追い出し時を含め、`autofit` 起因のヒープ確保回数は 0 回、確保バイト数は 0 バイトである。
- I6: `crates/sofel-outline` は `#![no_std]` を維持し、`tt_hint` および `autofit` の実装に新たな `unsafe` を一切導入しない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 入れ子の `IF`/`ELSE`/`EIF`、負の `JMPR`、および `FDEF`/`IDEF` 局所上書きを含むバイトコード | 従来デコーダおよび FreeType と輪郭とエラーがビット一致し、命令数上限で同一に停止する | I1, I2 |
| 実行されない `ELSE` ブロック内や `JMPR` 先の後ろに切れた `PUSH` バイト列があるプログラム | 到達しない限り失敗せず、到達したときだけ `CodeOverflow` 相当のエラーで停止する | I1 |
| ウォームアップ済み `Scratch` で Roboto 等の `tt_hint`（`v35`/`v40`）を連続読み込み | グリフ本体に局所 `FDEF` がない限りヒープ確保が 0 回、0 バイトになる | I3 |
| Latin（チルダ調整あり）、CJK、Indic、Dummy の各グリフを単一 `Scratch` と `AutoHintCache` で交互実行 | 輪郭座標、タグ、進行幅が FreeType と完全一致し、前グリフの `contour_y_minima` や `Edge` が残留しない | I4 |
| `SCALED_SLOTS`（8 個）を超える 12 通りの ppem と `HintTarget` を交互に `load_auto_hinted` で実行 | スロット追い出し時もヒープ確保が 0 回、0 バイトで、座標が個別キャッシュ時と一致する | I4, I5 |

## 受けいれ条件

- A1: `cargo test -p sofel-outline -p sofel-conformance` が全件通過すること（既存の [ADR 0064](0064-freetype-hinting-and-render-modes.md)、[ADR 0144](0144-cache-native-truetype-size-preparation.md)、[ADR 0167](0167-reuse-autohint-face-data-and-work-area.md)、[ADR 0172](0172-autohint-cache-for-property-loads.md)、[ADR 0180](0180-truetype-loop-and-jump-limits.md)、[ADR 0250](0250-reuse-tt-hint-and-autohint-work-buffers.md) の適合テストおよび新規 `adr0258_*` テストを含む）。
- A2: 計数アロケータを用いたテストで、ウォームアップ後の連続 `load_truetype_v35_with_advance` / `load_truetype_v40` および `load_auto_hinted`（スロット追い出し含む）の両方でヒープ確保が 0 回、0 バイトであることを検証すること。
- A3: `scripts/bench-compare.sh --subject hint-autohint --base <rev> --head <rev> --harness bench --filter autohint`、`scripts/bench-compare.sh --subject hint-native --base <rev> --head <rev> --harness bench --filter "native hint"`、および `scripts/bench-compare.sh --subject hint-diverse --base <rev> --head <rev> --harness diverse`（[ADR 0187](0187-compare-benchmarks-on-ci-arm-runner.md)）で以下を満たすこと。
  - `autofit` 系: `bench` の `autohint 16px normal` と `autohint 16px light` で変更前比 `head / base <= 0.85`（`15%` 以上短縮）、かつ `diverse` の `sofel_hint_auto`（`N=1000..100000`）で FreeType 比 `<= 0.75x`（長期目標 `<= 0.50x` へ向かう有意な改善）を達成すること。
  - `tt_hint` 系: `bench` の `native hint 16px normal` で変更前比 `head / base <= 0.90`（`10%` 以上短縮）かつ `native hint 16px first load` に退行がないこと、および `diverse` の `sofel_hint_native_v40`（`N=100..100000`）で FreeType `freetype_hint_default` 比 `<= 0.65x`（VM ループ限界を考慮した退行なし改善）を達成すること。
  - 切り戻しと `discarded` 判定: `HintProgramIr` または `AutofitScratch` のいずれかで、変更前比の改善が誤差範囲（`head / base > 0.95`、すなわち `5%` 未満の改善または退行）に留まった場合、あるいは `native hint 16px first load` の初期準備コストが悪化して連続実行でも回収できない場合は、該当変更を切り戻し本 ADR のステータスを `discarded` へ更新する。
- A4: `scripts/check-deps.sh` および `#![no_std]` の検証ビルドが通り、新規 `unsafe` がゼロであること。

## テスト設計

- `adr0258_i1_i2_hint_ir_matches_freetype_and_budget`: 入れ子 `IF`/`ELSE`/`EIF`、前後 `JMPR`/`JROT`/`JROF`、未到達の切れた `PUSH` 末尾、命令境界外ジャンプ、および `FDEF`/`IDEF` 局所再定義を含むプログラムで、座標とタグと進行幅と予算停止エラーが FreeType および従来デコーダと一致することを検証する（`crates/sofel-outline/tests/tt_hint.rs`）。
- `adr0258_i3_warm_tt_hint_ir_allocates_zero_bytes`: Roboto および複合グリフ群をウォームアップ後、計数アロケータ下で `load_truetype_v35_with_advance` と `load_truetype_v40` を連続実行して確保回数 0、確保バイト数 0 を検証する（1 ファイル 1 グローバルアロケータテスト規約に従い専用ファイル `crates/sofel-outline/tests/adr0258_tt_hint_allocation.rs` に配置）。
- `adr0258_i4_autofit_scratch_matches_freetype_across_scripts`: Latin（チルダ分離調整対象グリフを含む）、CJK、Indic、Dummy、および全 `HintTarget` を単一の `Scratch` と `AutoHintCache` で連続実行し、グリフ毎の独立実行および FreeType とビット一致することを検証する（`crates/sofel-outline/tests/autohint_cache.rs`）。
- `adr0258_i5_warm_autofit_including_slot_eviction_allocates_zero_bytes`: Roboto の全対象スタイル初期化と `Scratch` ウォームアップ後、計数アロケータ下で `SCALED_SLOTS`（8 スロット）を超える 12 通りのサイズとターゲットを切り替えながら `load_auto_hinted` を連続実行し、確保回数 0、確保バイト数 0 を検証する（専用ファイル `crates/sofel-outline/tests/adr0258_autofit_allocation.rs` に配置）。

## トレードオフ

`fpgm` と `prep` の全命令を `DecodedOp` 配列（1 命令あたりおおよそ 12 から 16 バイト）へ事前展開すると、キャッシュ済み `Interpreter` が保持するメモリ量は生のバイト列比で数倍（代表的なフォントで数 KB から十数 KB）に増える。
さらに `AutoHintCache::scaled` を `Vec` から固定長配列 `[Option<ScaledSlot>; 8]` へ変え、`AutofitScratch` を `sofel_outline::Scratch` に持たせることで、`Scratch` とキャッシュの基底サイズも数百バイト増加する。

しかし、`Interpreter` は `NativeSizeCache`（[ADR 0144](0144-cache-native-truetype-size-preparation.md)）によりフォントサイズ当たり 1 回だけ構築されて全グリフで共有され、`Scratch` も呼び出し側が 1 本保持して全グリフで使い回す前提である。
一方、TrueType VM の命令ディスパッチ本体自体は C 版 FreeType の `ttinterp.c` と同じ逐次命令実行ループであるため、IR 化だけでは VM 命令実行が支配的なフォントで `0.50x` に届かない可能性が残る。
そのため、定常確保の完全ゼロ化とデコード除去の利得を実測で検証し、効果の乏しい施策を切り戻せる `discarded` 基準を受けいれ条件に組み込んだ。

## 参考文献

- [beating-hb-ft-by-2x.md](../research/2026-12-18-beating-hb-ft-by-2x.md)
- [post-adr0252-bench-and-speedups.md](../research/2026-12-18-post-adr0252-bench-and-speedups.md)
- [bench-post-adr0252.tsv](../research/2026-12-18-post-adr0252-bench/raw/bench-post-adr0252.tsv)
- [diverse-post-adr0252.txt](../research/2026-12-18-post-adr0252-bench/raw/diverse-post-adr0252.txt)
- [post-adr0252-alloc-summary.tsv](../research/2026-12-18-post-adr0252-bench/raw/post-adr0252-alloc-summary.tsv)
- [crates/sofel-outline/src/tt_hint.rs](../../crates/sofel-outline/src/tt_hint.rs)
- [crates/sofel-outline/src/autofit/mod.rs](../../crates/sofel-outline/src/autofit/mod.rs)
- [crates/sofel-outline/src/autofit/hints.rs](../../crates/sofel-outline/src/autofit/hints.rs)
- [crates/sofel-outline/src/autofit/latin.rs](../../crates/sofel-outline/src/autofit/latin.rs)
- [crates/sofel-outline/src/autofit/cjk.rs](../../crates/sofel-outline/src/autofit/cjk.rs)
- [crates/sofel-outline/src/lib.rs](../../crates/sofel-outline/src/lib.rs)
- [ADR 0064: FreeType のヒンティングと描画モードを実装する](0064-freetype-hinting-and-render-modes.md)
- [ADR 0144: TrueType のネイティブサイズの準備をキャッシュする](0144-cache-native-truetype-size-preparation.md)
- [ADR 0167: 自動ヒンタのキャッシュ構造と作業領域を再利用する](0167-reuse-autohint-face-data-and-work-area.md)
- [ADR 0172: スクリプトの設定の違う自動ヒンティングの読み込みで、作ったキャッシュを使い回す](0172-autohint-cache-for-property-loads.md)
- [ADR 0180: TrueType バイトコードのループ回数とジャンプ回数を制限する](0180-truetype-loop-and-jump-limits.md)
- [ADR 0187: CI ARM ランナーでベンチマークを比較する](0187-compare-benchmarks-on-ci-arm-runner.md)
- [ADR 0250: tt_hint の作業領域再利用と AutoHintCache の共有経路拡大](0250-reuse-tt-hint-and-autohint-work-buffers.md)
- [ADR 0254: ゼロ確保 gvar と 1 パス輪郭出力および CFF アクセラレータで可変と CFF の輪郭と幅を 0.50x 以下にする](0254-zero-alloc-gvar-streaming-outline-and-cff-accel.md)
