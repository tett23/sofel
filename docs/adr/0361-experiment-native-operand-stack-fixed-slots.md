# ADR 0361: Native TrueType VM の operand stack に確保済み領域と局所 top を使う

Status: discarded

## 文脈

[root ADR 0320](0320-experiment-native-hint-empty-glyph-zone.md) の固定版を使った Comfortaa の CPU profile では、主スレッド 3,311 標本中 2,415 標本が `State::execute_frame` にあり、PUSH 系の `Vec::extend` は 188 標本だった。PUSH だけの変更では命令全体の費用を十分に調べられない。先行試作 `e2fb3230` は固定 slot の stack と命令予算・frame 処理を一緒に変えており、そのままでは stack 単独の寄与を分離できない。

## 決定

固定版の `crates/sofel-outline/src/tt_hint.rs` だけで、operand stack の確保済み slot と命令実行中の論理的な top を分ける。`execute_frame` とその補助関数は論理的な長さ以内の値だけを読み書きする。PUSH、POP、複数値の追加、並べ替え、`drain`、補間を含む各 opcode は、従来の stack 上限と underflow・overflow の判定順を維持する。CALL、LOOPCALL、IDEF は同じ top を共有し、再帰、opcode の復号、命令とループの予算、エラー時の順序を変えない。glyph 間では既存の確保済み領域を再利用し、`fpgm`・`prep` の独立した実行と公開入口も維持する。先行試作からは stack の構造と必要な操作だけを選び、frame・budget の変更は取り込まない。

## 受けいれ条件

- 短い unit test で既存の成功・失敗例に加え、stack 上限、underflow、overflow、CALL/LOOPCALL、slot の再利用、エラー後の論理長を確かめる。固定版との差分は `tt_hint.rs` に限る。
- 固定5フォントの FreeType v40 Normal/Light 全15,498件と、各フォント・target の fresh face cold 30組について、対照と試行の座標、生タグ、輪郭終点、advance、成否を計時外で完全照合する。release の fat LTO、1 codegen unit、debug level 1 と feature の Cargo fingerprint を対照と一致させる。
- warm、fresh face cold、first load を分けて3組ずつ交互に測り、命令数、cycles、時間、FT 比を記録する。Comfortaa ともう1フォントの対照・試行を同じ条件で CPU sample し、初回費用と warm の両方から採否を判断する。
