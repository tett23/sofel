# ADR 0341: 公開 Object 互換 subset に CFF 空き glyph の一括出力を加える試行

Status: proposed

## 文脈

[root ADR 0337](0337-experiment-subset-prepared-cff-and-cmap-replay.md) の固定72実出力は HB とバイト一致し、3プロセスの HB cycles 比は0.496491、0.501988、0.500680、幾何平均0.501192だった。[root ADR 0335](0335-experiment-cff-retained-gid-endchar-fill.md) は CFF の保持 glyph ID 間と末尾の空き区間へ ENDCHAR をまとめて出力する。0337との結合で2倍達成が反復ごとに再現するかは未測定である。

## 実装すること

測定済みの [root ADR 0337](0337-experiment-subset-prepared-cff-and-cmap-replay.md) の隔離版を対照とし、[root ADR 0335](0335-experiment-cff-retained-gid-endchar-fill.md) の `crates/sofel-subset/src/tables/cff/mod.rs` の差分だけを加える。通常の subroutine remap 経路で、次の保持 glyph の直前と最後の保持 glyph 後の空き区間に同じ長さと ENDCHAR を一括追加する。cmap、SID、公開 Object API、bench の計時範囲を変えない。対照の固定 release binary と C 参照を再利用する。

## 不変条件

空き区間の直前に保留した実プログラムを先に出力し、CFF INDEX の各長さ・offset・bytes と glyph ID 契約を保つ。gap 0、1、複数、末尾、desubroutinize と非対象経路は元の出力と一致する。72実出力の sofel 対照・試行・HB の全バイト一致を必須とする。

## 検査と判定

関連既存テストと空き区間の短い前後比較を `-j2` で通す。同じ no-hash の固定入力、C 参照、QoS で75項目を対照・試行交互に3プロセス以上測り、実出力72項目と前処理3項目を別に集計する。72項目の HB cycles 比の幾何平均と各プロセスの値、個別の後退、命令数、確保・保持を記録する。Source Han Sans の10文字 retain-gids の sofel を両版で同じ範囲の CPU sample とし、成功・失敗を `docs/research/2026-12-30-hb-ft-2x/`、性能スナップショットを `docs/benchmarks/` に保存する。
