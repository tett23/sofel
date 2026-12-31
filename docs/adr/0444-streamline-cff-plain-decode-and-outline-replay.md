# ADR 0444: CFF 短縮解釈器のループ統合、サブルーチン参照の単一ウィンドウ化、および輪郭再生の単一走査統合

Status: accepted-pending

## 文脈

[ADR 0436](0436-streamline-cff-plain-program-plainpath-and-charset-cursor.md) の実装を取り込んだ基準版（`f833c168`、現在の `origin/main` `041ca53f` に継承）においても、CFF の輪郭描画 5 項目が HarfBuzz 比 `0.50` をわずかに上回って残っている。
`fat` LTO ペア計測（`adr0436-cff.tsv`、`SOFEL_PAIRED_MS=250`）における HarfBuzz 比は、`SourceHanSans-Regular_subset` の `outline 48px` が `0.562`（`36,774,514` サイクル、目標 `0.50` 以下へ `11.05%` 削減が必要）と `outline unscaled` が `0.522`（`34,120,709` サイクル、`4.19%` 削減が必要）である。
同様に `SourceSansPro-Regular` は `outline 48px` が `0.539`（`2,714,522` サイクル、`7.19%` 削減が必要）と `outline unscaled` が `0.502`（`2,533,319` サイクル、`0.43%` 削減が必要）であり、`NotoSerifMyanmar-Regular` の `outline 48px` は `0.514`（`1,414,594` サイクル、`2.71%` 削減が必要）である。

これらの残余差は、`sofel-read::cff::plain` の短縮解釈器と `sofel-outline` の呼出し前後の二重走査および不要なメモリコピーに集中している。
本 ADR は、既存の出力値、エラー判定、`unsafe` 禁止（`#![forbid(unsafe_code)]`）、および `sofel-read` の `#![no_std]` と `alloc` 不使用を維持したまま、残る命令ループの二重分岐、サブルーチン参照の呼出し費、832 バイトの `Cff` 複製、`memcmp` 呼出し、および 3 重の点列走査を取り除き、全 CFF `outline` 項目を HarfBuzz 比 `0.50` 以下へ押し下げる方針を決める。

## 調査した事項

`f833c168` 上で対象 3 フォントの `outline 48px`（および `SourceHanSans-Regular_subset` の `outline unscaled`）に対して macOS の `sample` プロファイル、逆アセンブリ、および CFF 文字文字列の静的分布計測を実施し、次の事実を確認した。

- `Program::run_mode`（`crates/sofel-read/src/cff/plain.rs`）が全実行時間の大半を占めている。
  `sample` 標本数は `SourceHanSans-Regular_subset`（全 `3,643` 標本）で `2,796` 標本（`76.8%`）、`SourceSansPro-Regular`（全 `4,043` 標本）で `3,089` 標本（`76.4%`）、`NotoSerifMyanmar-Regular`（全 `4,006` 標本）で `2,883` 標本（`72.0%`）に達する。
- 文字文字列の被演算子バイト分布では、1 バイト整数（`32..=246`）と 2 バイト整数（`247..=254`）の合計がほぼすべてを占める。
  実測値は `SourceHanSans-Regular_subset` で 1 バイト `77.9%` と 2 バイト `21.0%`（合計 `98.9%`）、`SourceSansPro-Regular` で 1 バイト `70.6%` と 2 バイト `29.3%`（合計 `99.9%`）、`NotoSerifMyanmar-Regular` で 1 バイト `85.0%` と 2 バイト `14.8%`（合計 `99.8%`）である。
- しかし、`i32`（`V::RUNS = false`）の逆アセンブリでは、`next >= 32 || next == 28` で継続した後もループ先頭で `op >= 32` と `op == 28` を再判定し、さらに `len >= max_stack` が毎回 `max(len, max_stack)` を計算し、終端用の番兵 `op = 0` 判定が演算子のたびに実行されている。
  1 バイト整数（`op <= 246`）は分岐予測が当たりやすい最頻経路である一方、内側ループの外側にあるこれらの重複判定が毎被演算子と毎演算子の命令数と分岐を増やしている。
- 演算子側では `hlineto`（`6`）と `vlineto`（`7`）の `sink.line_to`（`plain.rs:601`）が `SourceHanSans` で `205` 標本、`SourceSansPro` で `113` 標本を占めている。
  これら単軸直線命令は片方の軸しか更新しないにもかかわらず、`horizontal` フラグ反転の条件選択を毎反復で行い、さらに `PlainPath::line_to` で変更されない側の軸まで `device` 変換を再計算している。
- `Objects::get`（`crates/sofel-read/src/cff/plain.rs`）は `run_mode` へインライン展開されず `bl` 呼出しを残しており、`SourceSansPro` で `120` 標本（`3.0%`）、`NotoSerifMyanmar` で `92` 標本（`2.3%`）、`SourceHanSans` で `51` 標本（`1.4%`）を占める。
  内部でも開始オフセットと終了オフセットごとに独立した境界検査と `32 - 8 * off_size` のシフト計算を 2 回実行している。
- `sofel-outline` 側では `Outlines::draw_streaming`（`crates/sofel-outline/src/lib.rs`）が毎グリフで `self.cff_accel(*c)` へ `Cff` 構造体（`832` バイト）を値コピーして `_platform_memmove`（`SourceSansPro` で `83` 標本すなわち `2.0%`、`NotoSerifMyanmar` で `62` 標本すなわち `1.5%`）を発生させ、さらに `draw_plain` が参照しない `self.prepared_location()` を `draw_plain` より先に毎回評価している。
- `plain_outline` と `draw_plain`（`crates/sofel-outline/src/cff.rs`）は、`plain_outline` 自己時間と `geometry_items` 自己時間の合算で `20%` 前後を占める。
  逆アセンブリでは `CffMatrix::is_identity`（`crates/sofel-font/src/cff.rs`）の配列比較が `memcmp` 呼出しへ変換されているほか、`48px` では `plain_outline` 内の `transform` が点配列を書き戻し、直後の `draw_plain` が `control_box` と `replay` で同じ点配列をさらに 2 回走査している。

## 実装すること

### 1. `Program::run_mode` の復号ループ統合、配列境界整理、および単軸直線処理

`Program::run_mode`（`crates/sofel-read/src/cff/plain.rs`）の命令取得と被演算子復号を単一の外側ループ `'dispatch` へ統合し、二重検査と番兵判定を除く。
まず、終端とサブルーチン復帰処理の後ろに `if op >= 32` の連続被演算子ループを置き、後続バイトが `next >= 32` のときだけループ先頭（`op >= 32` 確定位置）へ直接戻す。
`data.split_first()` が空に達したときは番兵 `op = 0` を立てずに外側ループ `'dispatch` の終端分岐へ直接戻し、`op == 0` の判定をなくす。
`op == 28` の 3 バイト整数復号は外側ループの `if op == 28` ではなく `match op` 内の腕 `28 =>` へ入れ、通常の演算子に対する追加の比較分岐をなくす。

被演算子ループ内では最頻の 1 バイト整数（`op <= 246`）を分岐したうえで `V::RUNS` の 8 バイト一括展開または 1 バイト減算（`i32::from(op) - 139`）だけにとどめ、`247..=254` の 2 バイト整数と `255` の固定小数点は `else if` 側で復号する。
主ディスパッチ経路のスタック書込みと参照には `stack.get_mut(len)` と `stack.get(..len)` を使い、二重の境界検査とパニック分岐を除く（`V::RUNS` の一括展開やサブルーチン引数の `args[len]` など一部箇所の添字とスライスはそのまま残す）。

`Sink<V>` トレイト（`crates/sofel-read/src/cff/plain.rs`）にはデフォルト実装が `self.line_to(x, y)` を呼ぶ `h_line_to(&mut self, x: V, y: V)` と `v_line_to(&mut self, x: V, y: V)` を追加する。
`Program::run_mode` の `hlineto`（`6`）と `vlineto`（`7`）は `args.as_chunks::<2>()` で 2 要素ずつ対で処理し、末尾の剰余 1 要素をその後に処理することで `horizontal` の毎反復反転と条件選択を除く。
同様に、`rrcurveto`（`8`）と `rcurveline`（`24`）は `[V; 6]` を直接受け取る `relative_curve_6` を使って内側の `Option` 判定を除き、`vhcurveto`（`30`）と `hvcurveto`（`31`）は 4 要素ごとの最後の曲線だけ `last` オフセットを扱う形に整理する。

### 2. `Objects` の単一ウィンドウ境界検査、事前計算マスク、およびインライン化

`Objects`（`crates/sofel-read/src/cff/plain.rs`）の `off_size: usize` を `off_size: u8` と事前計算済みの `mask: u32`（`u32::MAX >> (32 - 8 * off_size)`）の組に置き換え、構造体サイズ `48` バイトを増やさずに毎回のシフト量計算を除く。
`Objects::get` は `i < self.count` を確認したうえで `self.offsets.get(at..at + usize::from(self.off_size) + 4)` の単一スライス検査だけを行い、`first_chunk::<4>()` と `last_chunk::<4>()` から開始と終了のオフセットを読み出す。
さらに `Objects::get` と `Objects::subroutine` を `#[inline(always)]` とし、`run_mode` 内のサブルーチン呼出し箇所（`10 | 29`）も `global_subrs` と `local_subrs` の選択を 1 箇所の `subroutine` 呼出しへまとめることで、実行ループ内からの `bl` 呼出しとそれに伴うレジスタ退避を除く。

### 3. `PlainPath` の直接所有と `draw_plain` における再生、変換、および境界箱の単一走査統合

`PlainPath`（`crates/sofel-outline/src/cff.rs`）には参照ではなく `Tape<Point>` と `Tape<Step>` を値として持たせ、`plain_raw_outline` の実行前後に `PlainWork` から `core::mem::take` で移して戻すことで、全 `line_to`、`curve_to`、および `close` における二重の間接参照を除く。
`PlainPath` には `Sink<i32>` の `h_line_to` と `v_line_to` を実装し、変化した軸だけに `device` を適用して他方の軸は保持中の `self.device` をそのまま使う。
`PlainPath::close` は `self.first >= self.points.len` の判定と `self.steps.len == self.first_step + 1` の長さ比較へ簡素化する。

`plain_outline` は未変換の輪郭を返す `plain_raw_outline` へ分離する。
`load_plain` はこれまでどおり `transform` を適用してから `fill` と `control_box` を実行する。
これに対して `draw_plain` は、`m.is_identity()` かつ `offset == (0, 0)` のとき点配列を書き戻さずに単一走査の `replay_unscaled`（`!apply_scale` 時）または `replay_scaled`（`apply_scale` かつ `x_scale` と `y_scale` が `i32` に収まる場合）を実行する。
この単一走査は、各輪郭の始点を 1 回だけ変換して `CloseWithLine` でも再利用し、`COMPUTE_CBOX` が真のときは点の変換と同じループ内で `CBox` の最小と最大を更新し、すべての `Pen` コールバックと `CBox` を変更前と全ビット一致させる。
非単位行列、非零オフセット、または `i32` を超える拡大率では従来の `transform` と `replay_unscaled` を呼ぶ。

### 4. `Outlines` での `Cff` 値コピー除去、`prepared_location` 遅延、および `CffMatrix::is_identity`

`Outlines::cff_accel`（`crates/sofel-outline/src/lib.rs`）の引数を `Cff<'data>` から `&Cff<'data>` へ改め、初回初期化クロージャ内でのみ `*cff` を複製することで、`Outlines::draw`、`Outlines::load`、`Outlines::load_hinted`、および `varc_draw` における毎グリフ 832 バイトの `memcpy` をなくす。
`draw_cff_at_accel` と `load_cff_at_accel`（`crates/sofel-outline/src/cff.rs`）には参照ではなく遅延クロージャ `|| self.prepared_location()`（`varc_draw.rs` 側は `|| child.location`）を渡し、`draw_plain` または `load_plain` が `None` を返したフォールバック経路でのみ評価する（`Outlines::load_hinted` が呼ぶ `load_cff_hinted_accel` は対象外とし、従前の `self.prepared_location()` 引数を保つ）。
`CffMatrix::is_identity`（`crates/sofel-font/src/cff.rs`）は配列比較 `self.m == [...]` を各要素の直接比較 `self.m[0] == 0x1_0000 && self.m[1] == 0 && self.m[2] == 0 && self.m[3] == 0x1_0000` と `#[inline]` に改め、`memcmp` 呼出しを除去する。

## 実装しないこと

- `crates/sofel-read/src/glyf/`、`gvar/`、および `sofel-font/src/var/`（[ADR 0440](0440-streamline-gvar-scanning-deltas-and-location.md) 対象範囲）の変更。
- `crates/sofel-outline/src/tt_prepared.rs` および自動ヒンティング領域（[ADR 0442](0442-compact-autohint-slot-ring-within-budget.md) 対象範囲）の変更。
- `crates/sofel-shape/` および `crates/sofel-read/src/layout/`（[ADR 0443](0443-streamline-warm-shaping-dispatch-buffer-pairs-and-vertical-cache.md) 対象範囲）の変更。
- `sofel-read` の `#![no_std]` と `alloc` 不使用、およびワークスペース全体の `#![forbid(unsafe_code)]` の緩和。
- `Outlines::draw` の戻り値 `OutlineInfo`（`CBox` を含む）、`Pen` 呼出し列、`Outlines::load` の点配列、および `HbExtents` の出力値の変更。

## 型とデータ構造

公開型と既存クレート間の内部シグネチャへの変更は次のとおりである。

```rust
// crates/sofel-read/src/cff/plain.rs

#[derive(Clone, Copy, Debug)]
pub struct Objects<'a> {
    offsets: &'a [u8],
    objects: &'a [u8],
    off_size: u8,
    mask: u32,
    count: u32,
    bias: i32,
}

pub trait Sink<V> {
    fn move_to(&mut self, x: V, y: V);
    fn line_to(&mut self, x: V, y: V);
    fn curve_to(&mut self, points: [V; 6]);
    #[inline]
    fn h_line_to(&mut self, x: V, y: V) {
        self.line_to(x, y);
    }
    #[inline]
    fn v_line_to(&mut self, x: V, y: V) {
        self.line_to(x, y);
    }
}
```

`crates/sofel-outline/src/lib.rs` の `Outlines::cff_accel` は `&Cff<'data>` を受け取り、`crates/sofel-outline/src/cff.rs` の `draw_cff_at_accel` と `load_cff_at_accel` は `prepared_location: impl FnOnce() -> &'l Location<'l>` を受け取る `pub(crate)` 関数へ改める。

## 不変条件

- I1: `Program::run`（統合した `'dispatch` ループ、`match op` 内の `op == 28`、`Objects::get` の単一ウィンドウ参照、`h_line_to` と `v_line_to` による軸別直線呼出し、および `vhcurveto` と `hvcurveto` と `rrcurveto` を含む）は、1、2、3、および 5 バイトの被演算子、文字文字列末尾の 1 バイトおよび 2 バイト被演算子、`off_size` 1 から 4 のローカルとグローバルのサブルーチン参照、空と単一と複数ペアの直線および曲線列、ならびに上限超過と不足入力において、変更前と同じ `Sink` 呼出し列と `Finished` または `None` を返す。
- I2: `PlainPath`（`h_line_to`、`v_line_to`、および値所有の `Tape`）、`draw_plain`（`replay_unscaled` と `replay_scaled` による単一走査の変換、境界箱計算、および再生）、`load_plain`、`Outlines::cff_accel(&Cff)`、`prepared_location` の遅延評価、および `CffMatrix::is_identity` を経由する `Outlines::draw` と `Outlines::load` は、空輪郭、1 本線で始点に戻る零距離輪郭、閉じ線分ありとなしの輪郭、単位行列と非単位行列、非零オフセット、拡大縮小ありとなし、および点上限付近の入力において `draw_bare_cff` と `load_bare_cff` と全ビット一致する `OutlineInfo`、`Pen` 列、および点列を返す。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 1 バイト（`32..=246`）、2 バイト（`247..=254`）、3 バイト（`28`）、5 バイト（`255`）被演算子の混在列、文字文字列末尾の単一 1 バイト被演算子（`implicit_end` 真と偽）と不完全 2 バイト被演算子（`247..=254`）、および `off_size` 1〜4 のサブルーチン | 有効入力で変更前と同じ `Sink` 列と `Finished` を返し、末尾の不完全 2 バイトや上限超過で `None` を返す | I1 |
| `hlineto`、`vlineto`、`vhcurveto`、`hvcurveto`、`rrcurveto`、`rcurveline` の 1 個から複数個の引数境界 | 既存の `line_to` 経路と同一の座標列と終了状態を返す | I1 |
| 空輪郭、1 本線零距離輪郭、閉じた輪郭の `Close`、単位行列と非単位行列および非零オフセット、`Scale::Unscaled` と `Scale::Scaled`（`48px` と `Fixed(i32::MAX)`）、および `CBox` 計算 | `Outlines::draw` と `Outlines::load` の結果、`CBox`、`Pen` 列、および点列が `draw_bare_cff` と `load_bare_cff` に全ビット一致する | I1, I2 |

## 受けいれ条件

- A1: 「テスト設計」の試験、対象クレート（`sofel-read`、`sofel-font`、`sofel-outline`）の全試験、`cargo +1.99 fmt --check`、`cargo +1.99 clippy -p sofel-read -p sofel-font -p sofel-outline --all-targets -- -D warnings`、`cargo +1.99 clippy --manifest-path bench/Cargo.toml --target-dir target --all-targets -- -D warnings`、`sh scripts/check-deps.sh`、`sh scripts/check-test-names.sh`、`sh scripts/ci/count-test-skips.sh`（0 件）、`RUSTUP_TOOLCHAIN=1.99 sh scripts/check-capi.sh`、および `adr-guard` 4 検査（`check-status`、`check-numbers`、`links`、`check-range`）がすべて通る。
- A2: `fat` LTO（`codegen-units=1`、`panic=abort`）で組んだ `sofel-bench --once --testdata target/testdata --filter "outline|cid|box"` が終了コード 0 で通る。
  さらに、`f833c168` を基準とする `SOFEL_PAIRED_MS=250` のペア計測で、すべての CFF `outline`、`cid`、`load`、および `box` 項目に退行がなく、目標 5 項目（`SourceHanSans-Regular_subset` の `outline 48px` と `outline unscaled`、`SourceSansPro-Regular` の `outline 48px` と `outline unscaled`、および `NotoSerifMyanmar-Regular` の `outline 48px`）が `0.50` HB 以下へ近づきまたは下回る明確な改善を示す。

## テスト設計

- I1: [`crates/sofel-read/tests/cff.rs`](../../crates/sofel-read/tests/cff.rs) に `adr0444_i1_unified_decode_axis_lines_and_objects_window` を追加し、1 バイトと 2 バイトと 3 バイトと 5 バイト被演算子の混在列、末尾 1 バイト被演算子（`implicit_end` 真と偽）と末尾不完全 2 バイト被演算子、`off_size` 1 から 4 の `Objects::get` と `subroutine`、`hlineto`（1 個と 5 個）と `vlineto`（2 個）の引数、および `vhcurveto` と `hvcurveto` と `rrcurveto` と `rcurveline` の `i32`、`i64`、および `f64` における出力一致を確かめる。
- I1, I2: [`crates/sofel-outline/tests/cff.rs`](../../crates/sofel-outline/tests/cff.rs) に `adr0444_i1_i2_fused_replay_axis_lines_and_matrix_parity` を追加し、`hlineto` と `vlineto` の零距離抑制と軸別 `device` 一致、`Scale::Unscaled` と `Scale::Scaled`（`48px` および `Fixed(i32::MAX)`、なお `num_font_dicts() == 0` 時は `replay_scaled` 側を通る）、単位行列と非単位行列と非零オフセット、および閉じた輪郭の `Close` において、`Outlines::draw` と `Outlines::load` の `OutlineInfo`（`CBox` を含む）、`Pen` コマンド列、および点列が `draw_bare_cff` と `load_bare_cff` と全ビット一致することを確かめる。

## トレードオフ

- `Program::run_mode` の被演算子ループは `op <= 246` の条件分岐を残し、バイト帯域 `32..=254` を対象とした無分岐 1〜2 バイト投機復号は採用しない。
  実フォントの被演算子の `70%`〜`85%` を占める 1 バイト整数で `32..=254` の無分岐復号を行うと、`data.first()` の投機読出しと 2 バイト算術命令が毎反復で増えて命令数が `+7%`〜`+54%` 増加しサイクル数も悪化するため、`op <= 246` の短い経路を保つ方が高速になる。
- `Objects::get` と `Objects::subroutine` を `#[inline(always)]` とすると、`run_mode` の機械語サイズはわずかに増大する。
  一方で、ループ内の `bl` 呼出しとそれに伴うレジスタ退避を除去でき、サブルーチン呼出しを多用する `SourceSansPro-Regular` と `NotoSerifMyanmar-Regular` の命令数とサイクル数を削減できる。
  なお、`HbExtents` を測る `glyph extents` でも命令数は `-10.2%`〜`-15.0%`（静的 CFF 3 フォントで `-10.2%`〜`-12.5%`）減少し、`AdobeVFPrototype` はサイクル数も `-8.5%` 改善する一方、静的 CFF 3 フォントのサイクル数は命令配置差により `+1.2%`〜`+2.7%` 変動する（HarfBuzz 比は `0.350`〜`0.420` を維持する）。
- `draw_plain` で変換、境界箱計算、および再生を `replay_scaled` へ統合すると、`load_plain` 側の `transform` とは別に再生ループが増える。
  しかし、点配列への書き戻しと 2 回の再走査を同時に省けるため、特に `48px` 描画の余分なメモリアクセスを解消できる。

## 参考文献

- [ADR 0025: CFFのcharsetの索引（`Cff::cid` などの速さ）](0025-cff-charset-index.md)
- [ADR 0406: 整った CFF の命令列を短い解釈器で先に読み、外れたら今の解釈器に任せる](0406-short-interpreter-for-plain-cff-charstrings.md)
- [ADR 0436: CFF 短縮解釈器の復号整理、PlainPath の簡素化、および charset カーソルの導入](0436-streamline-cff-plain-program-plainpath-and-charset-cursor.md)
