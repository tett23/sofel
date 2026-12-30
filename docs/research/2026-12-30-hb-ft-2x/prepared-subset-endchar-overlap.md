# CFF ENDCHAR 一括出力と prepared subset の重複

[root ADR 0341](../../adr/0341-experiment-prepared-subset-endchar-runs.md) を proposed として作成した後、測定済みの [root ADR 0337](../../adr/0337-experiment-subset-prepared-cff-and-cmap-replay.md) から隔離コピーを作った。[root ADR 0335](../../adr/0335-experiment-cff-retained-gid-endchar-fill.md) の[差分](cff-endchar-fill-trial.patch)を `patch -p1 --dry-run` すると、CFF の1ファイルの4 hunk中2件が失敗した。該当2件は CFF の空き glyph 区間の本体で、0337の固定ソースでは既に `ProgramIndex::push_endchars` が `sizes` と `data` を一括 `resize` し、保持 glyph 間と末尾から呼ばれていた（`.worktrees/hb-ft-2x-subset-prepared-replay/crates/sofel-subset/src/tables/cff/mod.rs:614,1715,1735`）。0335の `push_empty_charstrings` と対象・操作が重複する。

そのため、予定した0335の一要因を0337へ重ねる実行差分は存在しない。0337の3プロセスのHB cycles比0.496491、0.501988、0.500680と幾何平均0.501192を、0341で改善できるという仮定は成立しなかった。実装と release build、72出力照合、75項目計時、CPU sample は実施していない。隔離コピー `.worktrees/hb-ft-2x-subset-endchar-replay` のソースは0337と同一のままで、対照の固定 binary も変更していない。
