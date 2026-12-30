# 共通の手引き（sofel を HarfBuzz / FreeType の 2 倍にする試行）

目標: 自分の担当の項目で、sofel のサイクル数 ÷ 相手のサイクル数 を、項目ごとに 0.50 以下にする。
今の値: /private/tmp/claude/sofel-2x/out/base.tsv（既定のビルド）、out/lto.tsv（LTO fat + codegen-units=1）。
列は font, item, 組数, sofel(ns, cycles, instr), FreeType(同), HarfBuzz(同)。
過去の調査: docs/research/2026-12-18-*.md、2026-12-17-allocations-and-hot-functions.md、関連する docs/adr/02xx。効かなかった案を繰り返さない。

## 決まり
- 作業ツリーは自分の /private/tmp/claude/sofel-2x/<担当> だけ。ほかの作業ツリーと本体のチェックアウトは触らない。push しない。docs/ は触らない。
- 出力（グリフ、位置、画素、点、バイト列、診断）を 1 ビットも変えない。悪意のあるフォントに対する上限や検査を落とさない。
- 公開 API は足してよいが、既存の意味を変えない。計測の側（bench）を速く見せるために変えない。呼び出し側が前もって一度作る索引やキャッシュを使うのはよいが、相手も同じ条件（HarfBuzz の face/font のキャッシュ、FreeType の FT_Face）になるようにする。そうした bench の変更をしたら記録に必ず書く。
- `#![no_std]`、`#![forbid(unsafe_code)]` を守る。SIMD の unsafe は crates/sofel-simd の安全な関数の中だけ（[ADR 0169](../../../adr/0169-limited-unsafe-for-explicit-simd.md)。スカラー版と全数比較のテストを付ける）。wasm32 と x86_64 でも動く形にする。
- 一つの案ごとに: プロファイル→実装→検査→計測→採否。効いたらブランチにコミット（英語。最後の行に `Co-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>`）。効かなければ `git checkout` で戻す前に差分を `../notes/<担当>-<案>.patch` に保存する。
- 案ごとに `../notes/<担当>.md` に追記する: 案、狙い、変えた所(file:line)、前後のサイクル数と命令数（どの項目か）、採否、だめだった理由（計測の根拠つき。推測は推測と書く）。だめだった案も必ず書く。
## 道具
- 計測: `CARGO_INCREMENTAL=0 cargo build --release --manifest-path bench/Cargo.toml` の後、
  `WT=$PWD sh ../run.sh <名前> bench/target/release/sofel-bench '<filter>' 200`（filter は `|` 区切りで部分一致。結果は ../out/<名前>.tsv）、
  `sh ../cmp.sh base <名前> 0.03`（前後のサイクル比、相手との比）、`sh ../sum.sh ../out/<名前>.tsv`（集計）。
  節目では `CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 ... --target-dir bench/target-lto` でも測る。この設定が最終の計測の設定である。
- 正しさ: `bench/target/release/sofel-bench --once --filter '<filter>'`（終了コード 0）、変えたクレートの `cargo test --release -p <crate>`、`cargo clippy`、`sh scripts/check-deps.sh`。
- プロファイル: 計測プログラムを裏で動かして `sample <pid> 3 -file ...`（サンドボックスで拒まれたら、無理に外さず、自分の計測用バイナリや命令数で切り分ける）。
- 遅い命令は分けて並べて動かす。計測は 1 分ほどで終わる大きさにする。ビルドは `CARGO_BUILD_JOBS=4`。Mac はほかの作業で混んでいる。
- 自分が始めたプロセスだけを止める。
## 終わる条件
担当の全項目が 0.50 以下になるか、残りの項目について「なぜ届かないか」を計測で示せるまで続ける。一つの案が外れても次の案に移る。
## 返す形（60 行以内）
項目群ごとの 前→後 の比（LTO のビルド）、採用した案（コミット、効果）、不採用の案（理由）、残った項目と理由、検査の結果（コマンドと合否）。

## 追記（12-30、再起動の後）
- /private/tmp は再起動で消えた。作業ツリーを同じ場所に作り直し、記録した編集を順に当て直して、各ブランチに「WIP: state of the trial before the restart」としてコミットした。ビルド結果、../out、プロファイル用の道具の生成物は無い。
- 以後は、案が一つまとまるたび、および 30 分ごとに必ずコミットする（途中でよい）。`git add -A` は使わない。
- bench/src/paired.rs の回数決めは 3 回の最短で行う（../color/bench/src/paired.rs の形に合わせる）。1 回で決めると、割り込まれたときに計測費が小さい項目に乗る。
- 終わりに `../notes/<担当>.md` を書き切る。
