# セキュリティの監査（2026-12-08）

- 日付: 2026-12-08
- 読んだコミット: `c071daf3c2c73e1bb64a9034933142db68b323d7`（main）
- 範囲: リポジトリ全体
- 使ったモデル: `auditor`（claude-fable-5-2）。記録はメインのモデル（claude-opus-5-5）が書いた。
- 指定した推論の強さ: 指定なし
- `auditor` が報告した推論の強さ: 指定なし（モデルの既定）
- 観点: `security-audit` スキルの四つ（秘密の情報、外から来る入力、権限、依存の取り込みと固定）に加え、フォントに特有の信頼できない入力（`unsafe` と C の ABI、panic、資源の枯渇、整数のあふれ、fuzzing の網羅）。観点の背景は [フォントに由来する攻撃手法の調査](../research/2026-12-08-font-attack-techniques.md) にまとめた。
- 作業ツリー: `auditor` は作業ツリーを変えなかった。監査の前後の違いは、監査の間にメインのモデルが行った二つの操作（[ADR 0174](../adr/0174-correct-adr0172-i2-and-adr0173-i4.md) の worktree の削除と、ブランチ `codex/research-font-attacks` への調査のコミット `e86c1939`）だけだった。

以下は、`auditor` が返した指摘を変えずに貼ったものである。

---

推論の強さ: 指定なし (モデルの既定)。設定値そのものは自分からは読めない。モデルは claude-fable-5-2。

読んだコミット: c071daf3c2c73e1bb64a9034933142db68b323d7。監査の途中 (10:24〜10:28) に、別の作業が作業ツリーを `codex/research-font-attacks` に切り替えて e86c1939 を積んだ (`git reflog`)。`git diff --stat c071daf3 HEAD` は `docs/research/2026-12-08-font-attack-techniques.md` の 1 ファイルだけで、コードは同じ。自分は git の状態を変える操作をしていない。
動的な確かめは、リポジトリの外の使い捨てハーネス (`/private/tmp/claude-501/sofel-audit/h`、path 依存、`overflow-checks` と `debug-assertions` を有効、割り当てを数えるアロケータ付き) で行った。マシンの load average が 180 前後だったので、時間は user CPU で書く。

## 指摘

1. [高] リソース枯渇 (autohint) — 自動ヒンタのキャッシュ作成が cmap の全対応を上限なしで `Vec` に集め、小さいフォントで GiB 単位の割り当てと長時間の CPU を使う
   - 根拠: `/Users/tett23/repositories/src/github.com/tett23/sofel/crates/sofel-outline/src/autofit/mod.rs:711-713` (`cmap.mappings().collect()`)、`:841` (`compute_style_coverage`)。`/Users/tett23/repositories/src/github.com/tett23/sofel/crates/sofel-read/src/cmap/mod.rs:268-285` の `Mappings` は範囲の符号位置を 1 つずつ返し、個数にも U+10FFFF にも上限が無い。
   - コマンド: `./target/release/h font 0 64 out target/testdata/harfbuzz/test/fuzzing/fonts/<file>` (各ファイル、20 秒の alarm 付き)
     - `1746cad6bc3fb2b355db50a5af37c9b58d9ad376` (23293 B) と `375d6ae32a3cbe52fbf81a4e5777e3377675d5a3` (1024 B): `memory allocation of 4294967296 bytes failed`、rc=134。バックトレースは `Vec<(u32, GlyphId)>::reserve` ← `Face::unicode_mappings` (mod.rs:713) ← `compute_style_coverage` (mod.rs:841) ← `AutoHintCache::with_fallback`。ハーネスのアロケータは 3 GiB 超を断るので、実機では 4 GiB の確保に進む。
     - `b9e2aaa0d75fcef6971ec3a96d806ba4a6b31fe2` (1804 B): キャッシュ作成だけ (`ONLYCACHE=1`) で user 3.23 秒。`clusterfuzz-testcase-minimized-hb-raster-fuzzer-6344015149858816` (26560 B): user 21.85 秒で終わらず (150 秒の alarm で打ち切り)。ほかに 7 ファイルが 20 秒で打ち切り。
     - 同じフォント群を自動ヒンタ抜き (`NOAUTO=1`) で通すと `done 532 runs, 0 distinct panics`、user 0.28 秒。
   - 届く経路: C ABI `/Users/tett23/repositories/src/github.com/tett23/sofel/crates/sofel-capi/src/lib.rs:3113`、`:3244`、`/Users/tett23/repositories/src/github.com/tett23/sofel/crates/sofel-capi/src/face.rs:597`、CLI `crates/sofel-cli/src/render.rs:607`、`hint.rs:208,435,528`、`Outlines::load_with_hint(.., HintMode::Auto, ..)` (`crates/sofel-outline/src/lib.rs:879`)。
   - ADR: root [ADR 0064](../adr/0064-freetype-hinting-and-render-modes.md)、[0085](../adr/0085-autofit-harfbuzz-configuration.md)、[0167](../adr/0167-reuse-autohint-face-data-and-work-area.md) (cmap だけでスタイルを割り当てる)。上限の定めは見つからなかった。
   - 何が問題か: 信頼できないフォントを自動ヒントで読むだけで、割り当ての失敗によるプロセスの abort (C ABI の境界でも abort) か、分単位のハングになる。format 12/13 のグループ 1 つで最大 2^32 対応 (8 バイト × 2^32) まで伸びる。

2. [高] リソース枯渇 (Type 1) — Type 1 charstring の実行に命令数の予算が無く、サブルーチンの入れ子で実行時間が指数的に伸びる
   - 根拠: `/Users/tett23/repositories/src/github.com/tett23/sofel/crates/sofel-outline/src/type1.rs:229-239` (深さ 32 の制限だけ)、`:356-364` (`callsubr` で再帰)。`rg 'ops|budget|steps|count_down|ExecutionLimit' type1.rs type1_cid.rs pfr.rs` は該当なし。CFF は `crates/sofel-read/src/cff/charstring.rs:1219` に 20,000,000 の上限がある。
   - コマンド: `crates/sofel-shape/tests/support/type1_triangle.pfa` を元に、Subrs i が `(i+1) callsubr` を 2 回呼ぶ PFA を作り (`/private/tmp/claude-501/sofel-audit/t1/t1-L<N>-k2.pfa`)、`/usr/bin/time -p ./target/release/h face 0 2 outC t1/t1-L$L-k2.pfa`
     - 出力 (user 秒): L=16 (2312 B) 0.02、L=18 0.10、L=20 0.42、L=22 (2568 B) 1.87。2 段ごとに約 4 倍。深さの上限いっぱいの L=30 (2909 B) は外挿で約 480 秒、呼び出しを 3 回にすると 3^30。L=30 は動かしていない。
   - 届く経路: `sofel_font::FaceData::new` → `sofel_glyph_render::render_face` / `draw_face_outline` (`crates/sofel-glyph-render/src/face.rs:64,181`)、`render_type1` (`crates/sofel-glyph-render/src/lib.rs:40`)。
   - 何が問題か: 3 KB 弱の Type 1 フォントのグリフ 1 つで、実質終わらない CPU 消費になる。`crates/sofel-outline/src/type1_cid.rs:238-241,367` も同じ形 (深さ 32 だけ) だが、CID は動かしていない。

3. [中] fuzz の網羅 — ヒンティング、カラー、ビットマップ、PNG、SVG、Type 1 の実行、PFR、C ABI に fuzz ターゲットが無い
   - 根拠: `/Users/tett23/repositories/src/github.com/tett23/sofel/fuzz/fuzz_targets/` は 25 個 (base、bitmap_validators、cff、cmap、container、deserialize、feature_variations、font、gdef、gpos、gsub、gvar、location、math、metrics、name、os2、outline、post、repack、shape、subset、type1_validators、variation_store、vorg)。CI の行列 (`.github/workflows/ci.yml:526`) は同じ 25 個。
   - `rg -n 'sofel_color|Hint|utohint|troke|woff|png|svg|sbix|bitmap::|pfr' fuzz/src/lib.rs` は検証器の行だけで、`check_outline` (`fuzz/src/lib.rs:562-598`) は `Scale::Unscaled` と 16 px の無ヒントの描画とラスタライズだけ。`fuzz/Cargo.toml:15` は `sofel-color` に依存するが、`fuzz/src/lib.rs` に使用箇所が無い。
   - 無いもの: TrueType バイトコード (`tt_hint.rs`)、自動ヒンタ、CFF/Type 1 のヒント付きロード、COLR v0/v1 の描画、sbix/CBDT/EBDT のデコード、`sofel-png`、`sofel-svg`、Type 1/CID/Type 42 のフェイスと charstring、PFR、BDF/PCF/FNT の本体のパーサ (検証器だけある)、`sofel-glyph-render`、`sofel-vector`、`sofel-gpu`、ストローク、`sofel-capi`。
   - 何が問題か: 指摘 1 と 2 は、どちらも fuzz の届かない経路にあった。`unsafe` を持つ C ABI は、CI の asan/tsan のテスト (`ci.yml:96-100`) だけが守っている。

4. [低] C ABI の panic と割り当て失敗 — `catch_unwind` が無く、ライブラリの panic や割り当ての失敗はホストのプロセスを abort させる
   - 根拠: `rg -n 'catch_unwind' crates/sofel-capi` は該当なし。`/Users/tett23/repositories/src/github.com/tett23/sofel/crates/sofel-capi/src/lib.rs:9-10` が「panic は境界で abort する」と書く。テストの外の clippy の許可は 183 箇所 (`rg 'allow\(.*clippy::(indexing_slicing|arithmetic_side_effects|unwrap_used|expect_used|panic|cast_)'`、多い順に sofel-outline 27、sofel-shape 20、sofel-subset 18)。モジュール全体の許可は `crates/sofel-bitmapfont/src/pcf.rs:4`、`crates/sofel-bitmapfont/src/noalloc/pcf.rs:3`、`crates/sofel-outline/src/stroke_border.rs:2`。`tt_hint.rs:1032` は `execute_frame` 全体で `arithmetic_side_effects` を許す。
   - 動かした結果: 変異を入れた入力で panic は 0 件。フォント (ヒント、カラー、ビットマップ込み、自動ヒンタ抜き) 12008 + 35014 回、自動ヒンタ込み 7505 回、PNG 60003 回、コンテナ 200010 回、Type 1/BDF/PCF/FNT/dfont/圧縮 63021 回、SVG 60004 回。どれも `done N runs, 0 distinct panics`。
   - ADR: root [ADR 0015](../adr/0015-c-abi.md)。
   - 何が問題か: UB にはならないが、panic か割り当て失敗が 1 つあればホストが落ちる。指摘 1 は実際に割り当て失敗で abort する。

5. [低] 解凍の上限 — CLI はコンテナの展開の上限に 2 GiB を渡し、小さい gzip で GiB 単位のメモリを使う
   - 根拠: `/Users/tett23/repositories/src/github.com/tett23/sofel/crates/sofel-cli/src/font_input.rs:6,20-22` (`MAX_FONT_BYTES = 0x7fff_ffff`)。root [ADR 0107](../adr/0107-container-unwrapping-outside-sofel-font.md) の 34 行が、この値を渡すと決めている。
   - コマンド: 1500 MiB のゼロを gzip した 1528778 B のファイルで `LIMIT=2147483647 ./target/release/h container 0 0 outB bomb/zeros.gz` → `maxreq 2048 MB`、3193 ms。ピークの 3548 MB は、ハーネスが続けて呼ぶ検証の分を含む。
   - WOFF/WOFF2 の `totalSfntSize` を 0x7ffffff0 に書き換えた入力は `peak 0 MB`。宣言した大きさだけでは確保しない。
   - 何が問題か: 設計どおりだが、CLI を信頼できない入力の前段に置くと、1.5 MB の入力で 2 GiB を確保する。ライブラリと C ABI (`sofel_container_unwrap` の `limit`) は呼び出し側が決める。

6. [低] 依存の固定 (CI) — fuzz ジョブのツールチェーンと cargo-fuzz、wasmtime、adr-guard のハッシュが固定されていない
   - 根拠: `/Users/tett23/repositories/src/github.com/tett23/sofel/.github/workflows/ci.yml:534-535` (`rustup toolchain install nightly`、`cargo +nightly install cargo-fuzz --locked` は版の指定なし)。`bytecodealliance/actions/wasmtime/setup` はアクションを SHA で固定するが `version` の入力が無い (`ci.yml:432,512,583,646`、`release.yml:82` ほか)。`ci.yml:76-86` は adr-guard の `SHA256SUMS` を同じリリースから取り、期待値がリポジトリに無い。
   - 何が問題か: これらのジョブは `contents: read` で秘密の情報も渡らないので影響は小さい。ただし release.yml のビルドのジョブも、版を固定しない wasmtime を使う。

7. [低] fuzz の運用 — CI の fuzz は変更ごとに各ターゲット 60 秒で、コーパスを引き継がない
   - 根拠: `ci.yml:538` (`-max_total_time=60 -max_len=20000`)。fuzz ジョブに cache の step が無い。`fuzz/.gitignore` は `corpus/` を無視し、追跡しているコーパスは 13 ファイル (`git ls-files fuzz/corpus | wc -l`)。定期実行のワークフローは無い。
   - 何が問題か: 深い経路に届きにくい。20000 バイトの上限で、大きい表の経路は通らない。

8. [低] 権限と混入 — `.claude/` が追跡されず、無視もされていない
   - 根拠: `git status --porcelain=v1` → `?? .claude/`。`/Users/tett23/repositories/src/github.com/tett23/sofel/.gitignore` に `.claude` の行が無い。中身は `.claude/worktrees/agent-*` (リポジトリの写し 3 つ) と空の `.cc-writes`。
   - 何が問題か: `git add -A` で worktree の写しがコミットに入り得る。`.claude/settings*.json` は無いので、エージェントに許すツールの設定はリポジトリに無い。

9. [低] `unsafe` の範囲 — `unsafe` を許すクレートは sofel-capi だけでなく 3 つある
   - 根拠: `/Users/tett23/repositories/src/github.com/tett23/sofel/scripts/deps.txt:111-115` (`!unsafe sofel-capi`、`sofel-outline`、`sofel-simd`)。`crates/sofel-outline/src/lib.rs:64,88` と `crates/sofel-outline/src/tt_prepared.rs:84,104,111,139` (AtomicPtr で一度だけ公開する Box)、`crates/sofel-simd/src/aarch64.rs:16,36`、`x86_64.rs:24`。root [ADR 0144](../adr/0144-cache-native-truetype-size-preparation.md) と 0169 が決めている。
   - 何が問題か: 読んだ範囲で誤りは見つからなかった。依頼の前提 (capi だけ) と違うので記す。

## 問題が見つからなかった項目

- 秘密の情報: `git log --all -p -G'(AKIA…|ghp_…|github_pat_…|sk-…|PRIVATE KEY|xox…)'` (2734 コミット) は該当なし。履歴に `.env`、`.pem`、`.key`、`credentials` などの名前のファイルは無い。ワークフローの秘密の参照は `release.yml:129` の `github.token` だけ。
- CI の権限: 4 つのワークフローはどれも最上位が `contents: read`。`contents: write` は `release.yml:126-127` の publish ジョブだけで、タグのときだけ動く。`pull_request_target` は無い。checkout 16 箇所すべてに `persist-credentials: false`。`run:` に `github.event` の値を直接埋める箇所は無い (`bench.yml:93-94` は env 経由)。
- アクションの固定: `uses:` はすべて 40 桁の SHA。
- 依存: ワークスペースの `Cargo.lock` は外部のクレートが 0 (`grep -c '^source' Cargo.lock` → 0)。`fuzz/Cargo.lock` は外部 10 個で、すべて checksum 付き。`testdata.lock` はコミットで固定。`fonts.lock`、`ucd.lock`、`bench/wasi-sdk.lock`、`tools/ghc-wasm-link/ghc-wasm.lock` は SHA-256 を検査する (`scripts/fetch-fonts.sh:36-39`、`fetch-ucd.sh:20-23`、`bench/fetch-wasi-sdk.sh:36-39`、`tools/ghc-wasm-link/fetch.sh:47-48`)。
- フック: `.githooks/pre-commit` は `exec adr-guard pre-commit --allow-status --allow-links` だけ。
- コマンドやパスへの埋め込み: テストの外で `Command::new` を使うのは sofel-conformance だけ。scripts に `eval` や `sh -c` は無い。
- C ABI のポインタ: `lib.rs:254-314` と `shape.rs:70-98` の補助は NULL を見てからスライスを作る。所有権は `Box::into_raw` と `Box::from_raw` の対。`SofelFont` の自己参照 (`lib.rs:455-470`、`Drop` は `:104-110`)、`color.rs:311-398` の `internal` の所有を読み、誤りは見つからなかった。17k 行のうち読んだのはこの範囲。
- 上限の有無 (コードで確認): TrueType の命令 1,000,000 と呼び出しの深さ 32 (`tt_hint.rs:1026,1701,1869`)、スタックは maxp から (`:753-754`)。CFF は 20,000,000 命令とサブルーチン 16 (`cff/charstring.rs:280,1219`)、HarfBuzz 流の CFF は 200,000 と 10 (`hb_cff.rs:41,45`)。glyf の複合は 100 と 64 (`sofel-outline/src/lib.rs:269`、`sofel-font/src/glyf_data.rs:15`)。COLR は入れ子 64、辺 16384、予算 2^24 (`sofel-color/src/v1.rs:22-26`)。shape は `MAX_NESTING_LEVEL` 64 と ops の予算 (`sofel-shape/src/layout/apply.rs:29`、`buffer.rs:123-133`)。subset は `sofel-subset/src/layout/mod.rs:26-38`。repacker は 500 回 (`sofel-write/src/repack/mod.rs:40`)。PNG は呼び出し側の画素数 (`sofel-bitmap/src/lib.rs:632`、`colr_raster.rs:380-391`)。ラスタライザは `TooLarge` (`sofel-raster/src/lib.rs:726-731`)。SVG は深さ 64 と `charge` (`sofel-svg/src/tree.rs:285,289`)。
- 深い入れ子: `<g>` を 1,000,000 段重ねた SVG と、`{` と `[` を 100,000 段重ねた PFA は、どちらも rc=0 で user 0.00 秒。
- 文字列側: `sofel_buffer_add_utf8` はバイト列をそのまま `push_utf8` に渡す (`shape.rs:775-791`)。バッファの長さの上限は `buffer.rs:739-742`。

## 未確認

1. 指摘 1 と 2 を C ABI の関数 (`sofel_autohint_cache_create` など) から直接呼んだ再現。Rust の同じ関数で確かめただけ。
2. CID の Type 1 (`type1_cid.rs`) の指数的な実行。コードの形だけ見た。
3. PFR の読み込みと複合グリフ (`sofel-pfr`、`sofel-outline/src/pfr.rs`)。手元に種の PFR ファイルが無く、動かしていない。
4. TrueType バイトコードの最悪の実行時間 (命令 1,000,000 × 点数に比例する命令、IUP など)。作った入力では測っていない。変異の実行で 3 秒を超えた入力は無かった。
5. C ABI の残りの `unsafe` の全数の読み (lib.rs 451 箇所、shape.rs 149、subset.rs 134、variation.rs 106、color.rs 77 ほか)。asan/tsan のテストは動かしていない。
6. 既存の 25 個の fuzz ターゲットの実行 (cargo-fuzz と nightly が要る。入れていない)。
7. shape、subset、repack の資源の上限の動的な確かめ。定数があることだけ見た。
8. 大きい ppem でのラスタライザのメモリ (呼び出し側が決める値。動かしていない)。
9. SVG の変異の実行が深い経路に届いたか (60004 回で user 1.05 秒と速く、多くが早い段で弾かれた見込み)。PNG と zlib は CRC と Adler があり、単純な変異は深く届きにくい。
10. GitHub の側の設定 (ブランチ保護、Actions の既定の権限、タグの保護)。リポジトリの中からは見えない。
