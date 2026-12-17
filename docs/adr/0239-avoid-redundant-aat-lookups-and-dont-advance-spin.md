# ADR 0239: AAT の状態機械で dont_advance の再調査と自己ループの反復を省く

Status: accepted-pending

## 文脈

定期の fuzz の `fuzz (shape)` は、実行 `49315524365` の入力 `timeout-ff4e33e614b0ba62a858c322b4c56be68296e789` で 10 秒の実行時間制限を超えた（#583）。
この入力をローカルのリリースビルドで測ると、`sofel_shape` は 10.02 秒かかり、同じ入力を処理する HarfBuzz 15.1.0 の `hb_shape` の 3.37 秒より約 3 倍遅かった。

原因は、`dont_advance` フラグが立って状態が自分自身に留まる非動作遷移のあいだ、毎回の反復でクラス検索と境界安全性の 3 つの表引きと不要な反復を繰り返すことにある。
この ADR は、AAT の状態機械の駆動（`crates/sofel-shape/src/aat.rs`）にクラスの再利用と非動作 `dont_advance` 自己ループの短絡を入れ、シェーピング結果と HarfBuzz 互換の `max_ops` 動作を保ったまま時間制限内に終えることを決める。

## 調査した事項

入力 `timeout-ff4e33e6` のフォントは 72 バイトの `morx`（並べ替え、Rearrangement の状態表）を持ち、バッファ長は 12,739 グリフ、入力文字列は 13,039 バイト、`num_glyphs` は 0 である。
その `morx` の遷移項目は `flags = 0xfdb0`（`MarkFirst = 0x8000`、`DontAdvance = 0x4000`、`MarkLast = 0x2000`、並べ替え動詞 `verb = 0`）で、`next = 0` のため初期状態 `0` から同じ状態 `0` に留まり続ける。
`buffer.max_ops` の初期値は `buf_len * 4096 = 52,178,944` であり、先頭の 1 グリフだけで 52,178,944 回のループが回った後、残りの 12,738 グリフは `max_ops < 0` により 1 回ずつ進んで終わる。

現在の `crates/sofel-shape/src/aat.rs:405-508` には、この反復を重くする 3 つの無駄がある。
1 つ目は、`:420` の `self.class(buffer.infos().get(idx))` を毎回の反復で呼び直していることであり、`dont_advance` で同じ `idx` に留まる間も毎回 AAT lookup 表を引き直している。
HarfBuzz 15.1.0（`src/hb-aat-layout-common.hh:1296-1298`）は、`ac->machine_class_cache` でグリフごとのクラスを引く。
2 つ目は、`:430` の `self.safe_boundary(state, class, entry)`（`:371-383`）を `back == 0` や `idx >= len` のときも無条件に呼び、毎回 `self.entry(state, 0)` と `self.entry(start_state, class)` を引いていることである。
3 つ目は、`Rearrangement` で `verb == 0` かつ `next == state` かつ `dont_advance` かつ `idx < len` の自己ループに入ったとき（`:486-507`）、反復 1 回目で `first`、`last`、必要なら `unsafe_to_break_from_outbuffer` の設定が完了し、2 回目から `max_ops < 0` までの約 5,200 万回は `first = idx` と `last = idx + 1` と同じ `state` を繰り返して `max_ops` を 1 ずつ減らすだけであることである。

## 実装すること

- `crates/sofel-shape/src/aat.rs:384-512` の `drive` で、`dont_advance` かつ `!separate`（文字列の要素位置が動かず、`Contextual` や `LegacyContext` で置換が起きた場合を除き `buffer.infos()[idx]` が書き換わらない遷移）で次の反復も `idx < len` の同じ位置に留まるときは、すでに引いた `class` をそのまま再利用し、`self.class` を再検索しない。
- 各グリフのクラス検索（`self.class`）に HarfBuzz の `machine_class_cache` 相当の小さな直接写像キャッシュ（計画または 1 回の `drive` 呼び出しの作業領域に持つ）を使い、異なる位置で繰り返す同じグリフ番号の lookup 引きも省く。
- `:430-435` で、`back == 0 || idx >= len` のときは `unsafe_to_break_from_outbuffer` が呼ばれないため、`self.safe_boundary` の呼び出し自体を省略する。
- `Rearrangement`（`!separate` かつ `Contextual` や `LegacyContext` でないもの）で `dont_advance && idx < len && next == state && usize::from(flags & 15) == 0` が成り立つときは、すでにその反復の `first` と `last` と `unsafe_to_break` を反映した後、残りの `max_ops >= 0` の反復を省いて `buffer.max_ops = -1` とし、1 回で `buffer.next_glyph()` へ進む。
  その後のグリフと後続の表は、`max_ops < 0` のため従来とまったく同じ経路をたどる。
- `crates/sofel-shape/tests/fuzz-inputs/` に `timeout-ff4e33e6` の縮小または同等の `dont_advance` 自己ループ入力を置き、[docs/specifications/shaping.md](../specifications/shaping.md) の AAT の状態機械の記述にこの最適化をこの ADR へのリンクとともに書く。

## 実装しないこと

- `buffer.max_ops` の上限値（`buf_len * 4096`）を小さく変えること。
  上限自体は HarfBuzz と同じ値を保ち、正統な長い状態遷移や HarfBuzz との一致を崩さない。
- `dont_advance` で置換や挿入が起きる `Insert`、`Ligature`、`Contextual` において `max_ops` 消費を短絡すること。
  これらはグリフ列を実際に変化させるか副作用を持ちうるため、クラスの再利用と境界検査の省略だけにとどめる。

## 不変条件

- I1: キャッシュと短絡を入れた `drive` の出力（グリフ列、位置列、`Cluster`、および `UNSAFE_TO_BREAK` を含む `GlyphFlags`、さらに `buffer.max_ops < 0` の真偽と `buffer.successful`）は、すべての入力で変更前の `drive` の出力と一致する。
- I2: `Rearrangement` で `dont_advance`、現在状態と次状態が同じ、かつ `verb == 0` の自己ループに入る長いバッファ（12,739 グリフ以上）でも、シェーピングは 1 秒以内に完了し、`fuzz (shape)` の 10 秒制限を超えない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| `timeout-ff4e33e6`（`buf_len=12739`、`flags=0xfdb0`、`verb=0`、`next=0`） | 変更前と同じグリフ列とフラグになり、1 秒以内に終わる | I1, I2 |
| `Rearrangement` で `dont_advance`、他状態へ遷移する表と `verb != 0` の表 | 短絡せず、変更前と等しい出力を返す | I1 |
| `dont_advance` で `back > 0` かつ `safe_boundary` が偽のとき | 1 回目で `UNSAFE_TO_BREAK` が立ち、変更前と等しいフラグを返す | I1 |
| `Contextual` と `Insert` と `Ligature` の `dont_advance` 遷移（自己置換を含む） | 置換後は `class` を引き直し、変更前と等しい出力を返す | I1 |

## 受けいれ条件

- A1: I1 と I2 のテストが通る。
- A2: `crates/sofel-shape` の単体テストおよび `sofel-conformance` の AAT と `fuzz (shape)` が通る。
- A3: `timeout-ff4e33e6` を `fuzz::check_shape` に渡したリリースビルド（および ASan 付きの単発実行）が 1 秒未満で完了し、HarfBuzz の `hb_shape` との比較結果が変わらない。

## テスト設計

- `crates/sofel-shape/tests/adr0239.rs` に次のテストを足す。
  - `timeout-ff4e33e6`（縮小または再現フォント）および `verb != 0`、`Contextual` 自己置換、`back > 0` で `UNSAFE_TO_BREAK` が立つ表で出力が HarfBuzz と一致することを確かめる `adr0239_i1_aat_drive_matches_unoptimized_semantics`
  - 12,739 グリフと `flags = 0xfdb0` の自己ループ入力の実行時間を確かめる `adr0239_i2_rearrangement_dont_advance_loop_is_fast`
- `fuzz/tests/adr0239.rs` に `timeout-ff4e33e6` を `check_shape` に渡す `adr0239_a3_fuzz_shape_timeout_completes_quickly` を足す。
- 実装の前に I2 と A3 の実行時間の確かめが現在の実装（約 10 秒）で遅いことを確認し、実装後に短縮と I1 の等価性を確かめる。

## トレードオフ

非動作かつ状態が変わらない `Rearrangement` の自己ループで `buffer.max_ops` を直ちに `-1` へ落とすため、厳密な数値としては `-12739` の代わりに `-1` となるが、以後の処理が調べるのは `< 0`（または `<= 0`）の符号だけであるため外部の振る舞いと後続の表の結果は変わらない。
代わりに、12,739 グリフ規模の悪意ある `morx` 入力でも `52,178,944` 回の無駄な反復を `12,739` 回へ減らし、タイムアウトを根絶できる。

## 参考文献

- [ADR 0020: シェーピング基盤](0020-shaping-foundation.md)
- [ADR 0060: AAT シェーピング](0060-aat-shaping.md)
- `crates/sofel-shape/src/aat.rs:371-512`
- `crates/sofel-shape/src/buffer.rs:490, 529, 788, 1594`
- HarfBuzz 15.1.0 `src/hb-aat-layout-common.hh:1281-1442`
