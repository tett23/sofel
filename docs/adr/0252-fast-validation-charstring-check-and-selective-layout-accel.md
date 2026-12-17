# ADR 0252: 検証専用の CFF CharString 解釈と ShapePlan に応じた Layout ルックアップ構築

Status: accepted-pending {"depends":["docs/adr/0242-include-nested-lookups-in-prepared-chain-rules.md"]}

## 文脈

全体の高速化調査における残余の大型負荷（[allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md) 優先度10）として、巨大 CFF フォント検証時の不要な幾何演算と、シェーピング計画における全ルックアップ事前展開の二点が残っている。

第一の負荷は、`ktav/validate/sourcehansans`（`10,452` グリフ超の CFF）が `369.04 ms` を要し、CPU サンプルの `88%` 超が `sofel_read::cff::check::char_strings`（[check.rs](../../crates/sofel-read/src/cff/check.rs#L441-L516)）から呼ばれる `charstring::interpret`（[charstring.rs](../../crates/sofel-read/src/cff/charstring.rs#L427-L1838)）で費やされている点である。
プロファイル詳細（`raw/cpu-samples/ktav__validate__sourcehansans.txt`）を見ると、この呼び出しは `hinting = None`（`S = 0`）かつ `NullSink` を渡して輪郭を一切受け取らない検証専用パスであるにもかかわらず、`GlyphPath` の固定小数点座標計算、`push_prev`（`11.56%`）、`curve_to`（`5.34%`）、`line_to`（`3.99%`）、`NullSink::failed` チェック（`1.66%`）、`darkening_offset`（`1.38%`）といった幾何パス組み立てを全グリフと全曲線でそのまま実行し、`CharStringTokens::next_token`（`36.47%`）と `interpret`（`32.91%`）を圧迫している。

第二の負荷は、未計画のワンショットまたは部分機能シェーピング時における `sofel_shape::layout::Table::new`（[layout/mod.rs](../../crates/sofel-shape/src/layout/mod.rs#L350-L414)）である。
現在は選択されたスクリプト、言語、および機能集合（`Map`）で実際に使われるルックアップが一部であっても、GSUB/GPOS テーブル内の全ルックアップに対して `LookupAccel` と `Digest` を最初から一括構築している（`shape/gulzar/full_unplanned` や `shape/sourceserif/full_unplanned` の冷起動コスト増大）。

本 ADR は、`NullSink` 等を用いた検証専用の `CharString` 解釈モードで不要な幾何パス計算を安全にバイパスする方針と、`ShapePlan` の計画集合に応じた選択的 `LookupAccel` 構築方針を定める。

## 調査した事項

各箇所のセマンティクスと安全性条件は次のとおりである。

- `crates/sofel-read/src/cff/check.rs`:
  - `char_strings`（`L441-L516`）は `&NullSink` を渡して `charstring::decode` を実行し、`CharStringError` の有無、`work.hint_stem_count()`、`work.unknown_operator()`、`work.ended_without_endchar()`、`work.ran_random()`（[ADR 0082](0082-cff-random-interval-check.md)）のみを検査する。
  - `work.winding_momentum()` は `sofel-outline`（`cff.rs:357` と `type1_darkening.rs:373`）の太らせ方向判定だけが参照しており、`cff::check` 側では一切参照しない。
  - `NullSink::failed()` は常に `false` を返すため、`CharStringErrorKind::OutlineLimit`（`L195`）は `NullSink` では決して発生しない。
- `crates/sofel-read/src/cff/charstring.rs`:
  - パス構築命令（`rmoveto`、`rlineto`、`rrcurveto`、`flex` 等）を実行すると `Run::push_prev` や `darkening_offset`、`add_winding_momentum` が座標、制御点、および太らせ量（`16.16` 乗除算）を累積し、`PathSink` を呼ぶ。
  - ただし、`pop_fixed` / `pop_int` によるスタック個数検査と型検査（`StackUnderflow`、`TypeMismatch`）、`hstem`/`vstem`/`hintmask`/`cntrmask` によるステム本数制限（`TooManyHints`）、`callsubr`/`callgsubr`/`return` のサブルーチン境界と深さ（`16`）検査、`seac` 検査、`vsindex`/`blend` 検査、`random`（`Work::ran_random` とスタック値の生成）、未定義命令（`unknown_operator`）、命令数上限（`20,000,000`）、終了命令（`ended_without_endchar`）の各エラー判定は幾何座標値には依存せず、オペランドスタックとサブルーチンスタック、ヒント本数のみに依存する（`cff` 検証の意味論 [ADR 0021](0021-cff-outlines.md)、[ADR 0082](0082-cff-random-interval-check.md)、[ADR 0179](0179-bound-composite-glyphs-and-outline-points.md) を完全に保存できる）。
  - 注意点として、`flex1` や `hflex1` 等でも座標値計算ではなくスタック個数と整数/固定小数点型の消費数は同一に検証する必要があり、`random` や算術命令（`add`、`mul`、`sqrt`、`dup`、`exch`、`index`、`roll` 等）は後続命令のスタック個数や `vsindex`、および `callsubr` 引数に影響するため、演算とスタック操作自体は省略しないことが必須である。
- `crates/sofel-shape/src/layout/mod.rs` および `crates/sofel-shape/src/plan.rs`:
  - [ADR 0209](0209-select-layout-scripts-without-lookup-accelerators.md) によりスクリプトや機能選択（`Map` 構築）自体は `LookupAccel` なしで走らせられるようになったが、その後 `ShapePlan::new` が `Layout::new` を呼ぶ段階では GSUB/GPOS 全ルックアップの `LookupAccel` と `Digest` を一律で作っている。
  - `ShapePlan` が保持する有効ルックアップ一覧（`map.lookups` および入れ子 `SequenceLookupRecord` 到達集合 [ADR 0242](0242-include-nested-lookups-in-prepared-chain-rules.md)）から到達可能なルックアップに絞れば、不変値設計（[ADR 0003](0003-crate-layers.md)）と `#![forbid(unsafe_code)]` のまま構築対象を限定できる。

## 実装すること

### 1. `sofel_read::cff::charstring` の検証専用幾何スキップ（`COLLECT_GEOMETRY = false`）

`crates/sofel-read/src/cff/charstring.rs` において、`PathSink` トレイトに関連定数 `const COLLECT_GEOMETRY: bool = true;` を設ける（または内部ジェネリクス定数引数 `const COLLECT_GEOMETRY: bool` で `interpret` と `Run` を特殊化し、`NullSink` では `false` とする）。

`COLLECT_GEOMETRY == false`（`NullSink` 等、出力と太らせ巻数方向を要求しない検証呼び出し）のとき、コンパイル時定数分岐により次のとおり振る舞いを切り替える。

- **維持する検証（変更なし）**: トークン読取りや切り詰め判定、スタックのオペランド数と型（`pop_int`/`pop_fixed`/`StackOverflow`/`StackUnderflow`/`TypeMismatch`）、幅引数消費、`hstem`/`vstem`/`hintmask`/`cntrmask` マスク長と `TooManyHints` 検査、`callsubr`/`callgsubr`/`return` 境界と深さ、算術／スタック／ランダム命令（`random` は `ran_random` フラグとスタック値を通常通り更新）、`seac` 成分とネスト検査、`blend`/`vsindex` 検査、命令数上限、未定義命令位置、`endchar` 欠落判定。
- **省略する幾何計算**: パス描画系命令（`rmoveto`、および `rlineto`、および `rrcurveto`、および `flex` 系および `hhcurveto` 等）で、必要なスタック個数、幅処理、型検査（`pop_*` または最小消費数および `clear`）を完全に実行した後の `GlyphPath` 相対座標累積、`push_prev`、`darkening_offset`、`add_winding_momentum`、`PathSink::move_to`/`line_to`/`cubic_to`/`failed` 呼び出し。

あわせて、`CharStringTokens::next_token` と `interpret` の内側ループにおける数値や1 バイト命令のディスパッチを見直し、高速化する。
この構造により、単一の CharString インタプリタ実装を共有したまま、`NullSink` を渡す `cff::check::char_strings` から幾何コストと `push_prev` / `darkening_offset` 等をゼロコストで除去できる。

### 2. `ShapePlan` に応じた選択的 `LookupAccel` と `Digest` 構築

`crates/sofel-shape/src/layout/mod.rs` と `crates/sofel-shape/src/plan.rs` において、`ShapePlan` 構築時に `Map`（および [ADR 0242](0242-include-nested-lookups-in-prepared-chain-rules.md) と共通の `SequenceLookupRecord` 到達解析）が参照するルックアップ番号集合に対してのみ、`Table::new_for_lookups`（指定されたルックアップ番号の `LookupAccel` と `Digest` のみを構築し、到達不能ルックアップは `None` / 未構築に留める）を使用する。

直接全ルックアップを使う `Layout::new`（公開とテスト用のフル構築経路を含む）および単一ルックアップ指定での構築互換性は維持しつつ、`ShapePlan` 内で使われない何百もの他スクリプトや他機能用のルックアップ（例: 大規模多言語フォントや CJK フォントの未使用ルックアップ）の `LookupAccel` と `Digest` 構築をスキップする。
計画後の `apply_string` が呼び出し得るすべてのルートおよび入れ子ルックアップ（循環含む）が事前到達集合に含まれるため、シェーピング中に未構築ルックアップへ到達して欠落することは起きない。

## 実装しないこと

- `cff::check::char_strings` の診断コード、診断対象、エラー発火条件、および偽データに対する安全性制限（`20,000,000` 命令、`MAX_STACK`、ネスト深さ `16`）の緩和。
- `sofel-outline` 等、実際のアウトライン点列や `winding_momentum` を必要とする呼び出し側で幾何パス構築を省略すること。
- `sofel-read` の `#![no_std]`、`!no_alloc`（`alloc` 非依存）、`#![forbid(unsafe_code)]`、および `sofel-shape` の `#![no_std]` と `#![forbid(unsafe_code)]` の制約変更。

## 不変条件

- I1: `sofel_read::cff::check`（および上位の `sofel_validate::validate` / `ktav/validate`）について、有効フォント、壊れた任意バイト列、およびファズ入力のすべてで、診断項目、オフセット、深さ、およびエラー種別および `hint_stem_count`、および `unknown_operator`、および `ended_without_endchar`、および `ran_random` が、通常の幾何収集版（`COLLECT_GEOMETRY = true` + `NullSink` 比較テスト）と完全に一致する。
- I2: 経路依存の分岐先やスタック操作（`pop_int` による整数チェック、最初の演算子での幅引数有無判定、`random` 後の数値演算から `callsubr` / `callgsubr` へのインデックス供給、`seac` 成分展開、`blend`/`vsindex`）は `COLLECT_GEOMETRY = false` でも 1 ステップもスキップされず、すべてのスタック型やアンダーフローや範囲外エラーを正確に捕捉する。
- I3: `sofel-outline` 等で `COLLECT_GEOMETRY = true` の `PathSink` を渡す経路の出力輪郭座標および `winding_momentum`、および `OutlineLimit` は変更前とビット一致する。
- I4: `Table::new_for_lookups` で選択的構築した `ShapePlan` は、全ルックアップを構築した `ShapePlan` と全テキストや全フォントや全機能設定でシェーピング出力（グリフ IDや位置やクラスタやフラグ）が一致する。
- I5: 未到達ルックアップが自己参照や入れ子の深い連鎖を含んでいても、`ShapePlan` の到達解析は無限ループせず、かつ到達した全ルックアップは完全に加速および `Digest` 構築済みであり実行時の分岐欠落が起きない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 最初の描画命令に奇数の幅引数があり、制御点に 16.16 固定小数点や `random` を含む CFF | スタック残量と型判定および `ran_random` が通常版と完全一致しつつ `GlyphPath` 座標演算を行わない | I1, I2 |
| `seac` 成分欠落、`TooManyHints`、`StackUnderflow`、`TypeMismatch`（`callsubr` 等へ固定小数点渡し）を含む不正 CFF | エラー種別および `position`、および `depth` が通常版と完全一致する | I1, I2 |
| `SourceHanSans`（`10,452` グリフ超）の全グリフを `cff::check` / `sofel_validate` で検査 | 既存の検証診断と完全一致し、`369 ms` の検証時間から幾何やシンク呼び出しコストが消滅する | I1, I2 |
| 多数スクリプト（例: 漢字やラテンやアラビア混在表）のうち 1 スクリプトのみ有効な `ShapePlan` | 選ばれたスクリプトおよび入れ子ルックアップのみ構築し、全構築版と同一の出力を返す | I4, I5 |
| `SequenceLookupRecord` で他ルックアップを多段かつ循環参照する計画 | 到達集合に全対象ルックアップが含まれ、停止性と出力一致を保つ | I4, I5 |

## 受けいれ条件

- A1: `cargo test -p sofel-read -p sofel-validate -p sofel-outline -p sofel-shape -p sofel-conformance` が全件通過すること（特に `cff`、`cff_random`、`layout_sanitize`、`validate`、ファズ回帰テスト）。
- A2: コーパス全フォント（SourceHanSansやAdobeVFやNotoSerifMyanmar 等）を用いた比較テストで、`NullSink` + `COLLECT_GEOMETRY = false` と `COLLECT_GEOMETRY = true` の `decode` 結果および `Work` 検査値（`winding_momentum` 除く）が全グリフで一致することを検証すること。
- A3: `scripts/bench-compare.sh` の対象ベンチ（および `ktav/validate/sourcehansans` 相当の検証負荷や冷 `ShapePlan` 作成負荷）で大幅な時間短縮を確認し、既存項目の退行がないこと。
- A4: `scripts/check-deps.sh` が通ること（`sofel-read` が `!no_alloc` を維持することを含む）。

## テスト設計

- `adr0252_i1_i2_validation_mode_matches_geometry_decode_on_corpus_and_errors`: 正常フォント（SourceHanSansやNotoSerifMyanmar 等）全グリフおよび境界エラー入力（`StackUnderflow`、`TypeMismatch`、`TooManyHints`、`NestedSeac`、`VsindexOutOfRange`、`random`、幅付き各種移動や曲線および `flex1`）で、`NullSink` + `COLLECT_GEOMETRY = false` が `COLLECT_GEOMETRY = true` と戻り値やエラー位置や深さおよび `hint_stem_count`、および `unknown_operator`、および `ended_without_endchar`、および `ran_random` で全一致することを検証する（`crates/sofel-read/tests/cff.rs`）。
- `adr0252_i4_i5_selective_layout_matches_full_table`: 多スクリプトかつ入れ子や循環ルックアップを含むテーブルで、`Table::new_for_lookups` を用いた `ShapePlan` が `Table::new` 全構築版と同一の出力を返し、選択外の未使用ルックアップの `LookupAccel` が `None` であることを検証する（`crates/sofel-shape/tests/plan.rs`）。

## トレードオフ

`charstring::interpret` を `COLLECT_GEOMETRY` で特殊化するとコンパイル時のコード展開（モノモーフィゼーション）が 1 系統増えるが、呼び出し側は `NullSink` だけであるためバイナリ増加は限定的である。
もし別の設計としてパス操作と幾何計算を含まない完全独立の検証専用パーサを書き起こす案もあるが、スタック規則や CFF2 `blend`/`vsindex`、`seac` 等の細かい仕様（[ADR 0021](0021-cff-outlines.md)、[ADR 0082](0082-cff-random-interval-check.md)）が二重管理になって乖離リスクを生むため、同一 `interpret` 実装内の定数分岐 `COLLECT_GEOMETRY` のほうが長期保守性と正確性の両面で優れている。
また `Table::new_for_lookups` で構築を絞る方式は、`ShapePlan` を跨いで別の言語やスクリプト用に使い回すのではなく「1 つの `ShapePlan`（特定の script/lang/feature 組）内で必要なルックアップだけを持つ」現在の `ShapePlan` 構造と自然に合致する。

## 参考文献

- [docs/research/2026-12-17-allocations-and-hot-functions.md](../research/2026-12-17-allocations-and-hot-functions.md)
- [crates/sofel-read/src/cff/check.rs](../../crates/sofel-read/src/cff/check.rs)
- [crates/sofel-read/src/cff/charstring.rs](../../crates/sofel-read/src/cff/charstring.rs)
- [crates/sofel-shape/src/layout/mod.rs](../../crates/sofel-shape/src/layout/mod.rs)
- [ADR 0021: CFF アウトラインの検証と展開](0021-cff-outlines.md)
- [ADR 0082: CFF random の区間検証](0082-cff-random-interval-check.md)
- [ADR 0209: ルックアップ加速器を作らずに Layout スクリプトを選択する](0209-select-layout-scripts-without-lookup-accelerators.md)
