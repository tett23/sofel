# ADR 0279: glyf subset の trim 検証を保持 glyph に遅らせる試行

Status: discarded

## 文脈

root [ADR 0273](0273-experiment-subset-glyf-bulk-copy.md) の互換版試行では 75 項目の HB 比の幾何平均が 0.905 から 0.879 に改善した一方、Roboto の preprocess はサイクル数比 1.322 へ退行した。`Prepared::new` が全 glyph の `valid_trimmed_len` を先に計算する費用を、subset で保持する glyph に限定する試行を行う。

## 調査した事項

`docs/research/2026-12-30-hb-ft-2x/subset-glyf-trial.patch` は `Prepared` に全 glyph 分の `glyf_trimmed` を追加し、`copy_glyphs` がその値を使う。値が無い場合には `Glyph::valid_trimmed_len` を呼び、異常なら通常経路へ戻す。`copy_glyphs` はまず出力長を積算し、次に serializer に書き、既存の `output_glyphs_validate` を通す。事前の `glyf_byte_lens` と複合 glyph の辺は closure に必要なので残す。

## 実装すること

基準 `675e3109` に root [ADR 0273](0273-experiment-subset-glyf-bulk-copy.md) の `subset-glyf-trial.patch` を当てた隔離コピーで、`Prepared::new` の全 glyph `valid_trimmed_len` 走査と `glyf_trimmed` の配列を外す。`copy_glyphs` は保持対象の単純 glyph にだけ、同じ `Glyph::valid_trimmed_len` を必要時に呼ぶ。異常 glyph、複合 glyph、穴、可変 instancing、no hinting、overlap flag、拡張 GLYF の分岐と旧経路への fallback は root [ADR 0273](0273-experiment-subset-glyf-bulk-copy.md) のまま保つ。

前処理と subset 本体の時間、サイクル、命令、出力バイト一致、allocation 上限を同条件の反復で比べる。成功も退行も `docs/research/` に記録する。

## 実装しないこと

serializer の公開 API、room の計算、glyf 以外の subset、closure の `glyf_byte_lens` と `glyf_edges` は変更しない。保持 glyph のリストを増やす追加の確保は導入しない。

## 不変条件

- I1: root [ADR 0273](0273-experiment-subset-glyf-bulk-copy.md) と同じ入力に対し `glyf`、`loca` と font 全体の出力バイトが一致する。
- I2: 異常時の通常経路への fallback、失敗診断、room と allocation の上限が一致する。
- I3: `Prepared::new` は trim 長配列を作らず、保持対象の単純 glyph だけが `valid_trimmed_len` を呼ぶ。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 保持 glyph 0 個 | trim 呼出 0、同じ出力 | I1, I3 |
| 単純 glyph と穴 | 保持 glyph のみ検証し、同じ bytes | I1, I3 |
| 複合、壊れた glyph | 同じ書き換えと fallback | I1, I2 |
| 可変・no hinting・拡張 GLYF・room 上限 | 既存分岐と診断 | I1, I2 |

## 受けいれ条件

- A1: 既存の subset、glyf、allocation テストが `-j2` で通る。
- A2: root [ADR 0273](0273-experiment-subset-glyf-bulk-copy.md) との固定入力の全バイト、異常時の fallback/診断、確保上限が一致する。
- A3: Roboto preprocess の退行が回復するかと、大きい subset の利得を失うかを同条件の benchmark と profiler で記録する。

## テスト設計

`A1` は現行の単純・複合・穴・不正 glyph、room/allocation テストを使う。`A2` は root [ADR 0273](0273-experiment-subset-glyf-bulk-copy.md) の隔離版と同じフォント、glyph 指定と flags を使い、出力の全バイトと診断を比較する。`A3` は前処理、subset、全体の反復を交互に実行し、出力一致を満たす組だけ性能値に使う。

## トレードオフ

`copy_glyphs` は長さの見積りと書き出しで保持 glyph を二度訪れるため、遅延 trim の検証も繰り返す。前処理費は減る一方、大きい subset の本体は退行し得る。追加配列をなくし、allocation の既存上限を優先する。

## 参考文献

- [root ADR 0273](0273-experiment-subset-glyf-bulk-copy.md)
- `docs/research/2026-12-30-hb-ft-2x/subset-glyf-trial.patch`
- `docs/research/2026-12-30-hb-ft-2x/raw/subset-glyf-paired-summary.tsv`
