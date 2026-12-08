# セキュリティの監査（2026-12-08、2 回目）

- 日付: 2026-12-08
- 読んだコミット: `d012e55606c2c70740c77e70c142658618f8b8b4`（main）
- 範囲: リポジトリ全体。同じ日の[前回の監査](2026-12-08-security-audit.md)（`c071daf3`）の指摘 9 件の状態も確かめた。
- 使ったモデル: `auditor`（claude-fable-5-2）。記録はメインのモデル（claude-opus-5-5）が書いた。
- 指定した推論の強さ: 指定なし
- `auditor` が報告した推論の強さ: 指定なし（モデルの既定）
- 観点: `security-audit` スキルの四つ（秘密の情報、外から来る入力、権限、依存の取り込みと固定）に加え、[フォントに由来する攻撃手法の調査](../research/2026-12-08-font-attack-techniques.md)が Rust の実装にも当てはまるとする攻撃（`unsafe` と C の ABI、panic、資源の枯渇、整数のあふれ、bytecode VM の予算、fuzzing の網羅）。
- 作業ツリー: `auditor` は作業ツリーを変えなかった。監査は `d012e556` の detached の worktree で行い、監査の前後で、作業ツリーの状態、HEAD、stash の一覧、差分のハッシュ、追跡していないファイルのハッシュが一致した。

以下は、`auditor` が返した指摘を変えずに貼ったものである。

---

推論の強さ: 指定なし (モデルの既定。設定値は自分からは読めない)。モデル: claude-fable-5-2。

読んだコミット: d012e55606c2c70740c77e70c142658618f8b8b4 (detached HEAD)。範囲: リポジトリ全体。
以下 `$R` = `/Users/tett23/repositories/src/github.com/tett23/sofel/.claude/worktrees/audit-20261208b`。
監査の後の `git -C $R status --porcelain=v1 --untracked-files=all | wc -l` は 0、`git rev-parse HEAD` は d012e556… のまま。
動的な確かめは `/private/tmp/claude-501/s/083450224018/scratchpad/sofel-b` (以下 `$W`) で行った。
- `$W/h`: path 依存のハーネス (opt-level 2、`overflow-checks` と `debug-assertions` 有効、3 GiB 超の確保を断るアロケータ)。`CARGO_TARGET_DIR=$W/target`。
- `$W/cli-target/release/sofel`: `cargo build --release --locked --offline -p sofel-cli` (`CARGO_TARGET_DIR=$W/cli-target`) で作った本来の release の CLI。
- 入力は `$W/gen/*.py` (作業用の Python) で作り `$W/in/` に置いた。時間の打ち切りは `perl -e 'alarm …'`。

## 前回 (c071daf3) の 9 件の状態

`git diff --stat c071daf3 HEAD` は 7 ファイル (テスト名とコメント 2、[ADR 0172](../adr/0172-autohint-cache-for-property-loads.md)〜0174 のステータス行 3、監査の記録、調査) で、指摘に関わるコードと CI は変わっていない。`ls docs/adr` の最後は 0174 で、9 件のどれかを直す ADR は無い。

| # | 前回の指摘 | 状態 | 根拠 (d012e55) |
| --- | --- | --- | --- |
| 1 | [高] autohint が cmap の全対応を上限なしで集める | 残っている | `$R/crates/sofel-outline/src/autofit/mod.rs:713` は `cmap.mappings().collect()` のまま、`:841` も同じ。再実行はしていない (コード同一) |
| 2 | [高] Type 1 charstring に命令数の予算が無い | 残っている | `$R/crates/sofel-outline/src/type1.rs:237` は深さ 32 だけ、`:363` で再帰。`rg -n 'ops\|budget\|steps\|ExecutionLimit\|fuel' type1.rs type1_cid.rs pfr.rs` は `pending_pops` の行だけ |
| 3 | [中] fuzz ターゲットの欠け | 残っている | `ls $R/fuzz/fuzz_targets \| wc -l` → 25、`$R/.github/workflows/ci.yml:527` の行列も同じ 25 個 |
| 4 | [低] C ABI に `catch_unwind` が無い | 残っている | `rg -n catch_unwind $R/crates/sofel-capi` は該当なし。`lib.rs:9-10` の記述も同じ |
| 5 | [低] CLI の展開の上限 2 GiB | 残っている | `$R/crates/sofel-cli/src/font_input.rs:6,21` (`MAX_FONT_BYTES = 0x7fff_ffff`) |
| 6 | [低] CI の nightly、cargo-fuzz、wasmtime、adr-guard の固定 | 残っている | `ci.yml:534-535` (版の指定なし)、`ci.yml:83-84` (同じリリースの `SHA256SUMS`)、wasmtime の step に `version` 無し (`ci.yml:432,512,583,646`、`release.yml:82`) |
| 7 | [低] fuzz は 60 秒、コーパスを引き継がない | 残っている | `ci.yml:538`、`git ls-files fuzz/corpus \| wc -l` → 13、`rg -n 'schedule\|cron' .github/workflows` は該当なし |
| 8 | [低] `.claude/` が無視されていない | 一部 (未確認を含む) | `$R/.gitignore` に `.claude` の行は無いまま (6 行、すべて `target/`)。元の checkout の `git status` は、ほかの checkout を読まない指示のため見ていない |
| 9 | [低] `unsafe` を許すクレートが 3 つ | 残っている (設計どおり) | `$R/scripts/deps.txt:111-115` (`sofel-capi`、`sofel-outline`、`sofel-simd`) |

## 新しい指摘

1. [高] 外から来る入力 (資源の枯渇、glyf) — 複合グリフに深さの上限しか無く、成分の合計の上限が無いので、2 KB のフォントで指数的な時間と GiB 単位の確保になる
   - 根拠: `$R/crates/sofel-outline/src/lib.rs:269` (`MAX_RECURSION = 100`)、`:1300` (深さの検査だけ)、`:1607` (`load_composite` が成分ごとに `load_glyph` を再帰)。訪れたグリフの記録も成分の合計の予算も無い。HarfBuzz 流の経路は予算を持つ (`$R/crates/sofel-font/src/hb_glyf.rs:89,240` の `*budget < 16`)。調査 3 節の表は HarfBuzz の「一グリフに 64 操作、200000 点」を挙げる。
   - 入力: グリフ i が グリフ i+1 を 2 回参照する鎖 (`$W/gen/mk1.py`)。`comp-D{16,20,22,24,60}-K2.ttf` は 932〜2340 B。
   - コマンド: `STEPS=draw,v40,render $W/target/release/h glyph $W/in/comp-D<D>-K2.ttf 1 16`
     - D=20: `draw unscaled: 118 ms … segs=5242880`、`render: 290 ms, peak 172032 KB`
     - D=22: `draw 429 ms`、`load_with_hint V40: 3292 ms`、`render: 1256 ms, peak 688128 KB`
     - D=24 (1188 B): `draw 2769 ms, peak 950273 KB`、`V40: 18078 ms`、`render: 4260 ms, peak 2752512 KB`。2 段ごとに約 4 倍。
     - D=60 (2340 B)、`STEPS=draw`: `memory allocation of 4294967296 bytes failed` で abort (user 12.01 秒)。葉を空のグリフにした `compE-D60-K2.ttf` (2308 B) は 30 秒の alarm で打ち切り (確保なしで CPU だけ使う)。
   - release の CLI: `sofel render --ppem 16 --glyph 1 in/comp-D60-K2.ttf` は 40 秒の alarm で打ち切り (user 26.48 秒)。`sofel render --ppem 16 --text A in/comp-D24-K2.ttf` は real 3.54 秒。
   - `sofel validate in/comp-D60-K2.ttf` は何も報告せず rc=0。`sofel shape` と `sofel subset --unicodes=41` は 0.01 秒で終わる (こちらは上限あり)。
   - 届く経路: `Outlines::draw` (`lib.rs:706`)、`load_with_hint` (`:785`)、`sofel_glyph_render::render`、C ABI の `sofel_outline_load*` (`$R/crates/sofel-capi/src/lib.rs:2838-3047`)。fuzz の `outline` ターゲット (`$R/fuzz/src/lib.rs:570-598`) はこの経路を通るが、見つけていない。
   - ADR: `rg -l -i 'MAX_RECURSION|composite.*depth|nested deeper' docs/adr` は 0116 だけで、成分の合計の上限を決める ADR は見つからなかった。
   - 何が問題か: 信頼できないフォントのグリフを 1 つ描くだけで、割り当て失敗による abort (C ABI でも abort) か、終わらない CPU 消費になる。深さ 100 まで許すので 2^100 まで伸びる。前回の指摘 1、2 と同じ重さで、ヒントなしの既定の描画経路にある。

2. [中] 外から来る入力 (bytecode VM の予算) — TrueType の命令は 1,000,000 個の予算だけで、負のジャンプと LOOPCALL の上限が無く、点数に比例する命令を小さいループで回せる
   - 根拠: `$R/crates/sofel-outline/src/tt_hint.rs:1026` (`&mut 1_000_000`)、`:1044` (1 命令ごとに 1 減らすだけ)、`:1839-1860` (JMPR、JROT、JROF)、`:1689-1716` (LOOPCALL)。`rg -n 'neg_jump|loopcall_counter|negative jump' $R/crates/sofel-outline/src` は該当なし。調査 2 節は、FreeType が「`LOOPCALL` の累計と負のジャンプの回数にも…上限を置き、上限は `100 * グリフの数` で頭打ち」と書く (FreeType `src/truetype/ttinterp.c:7564-7582`)。
   - 入力: 点が N 個の単純グリフ (繰り返しフラグで 896 B に収まる) に、命令 `MDAP[0]; IUP[x]; PUSHW -4; JMPR` の 8 バイト (`$W/gen/mk1.py` の `iup-N<N>.ttf`)。
   - コマンド: `STEPS=v40 $W/target/release/h glyph $W/in/iup-N<N>.ttf 1 16`
     - N=1000 (436 B): 840 ms、N=10000 (508 B): 9074 ms、N=60000 (896 B): `load_with_hint V40: 56869 ms … Err("InvalidOutline")` (user 56.16 秒)。点数に比例。
     - release の CLI: `sofel render --ppem 16 --glyph 1 --hint native in/iup-N60000.ttf` → `sofel-render: glyph 1: invalid outline`、user 63.67 秒。
   - ADR: root [ADR 0064](../adr/0064-freetype-hinting-and-render-modes.md) (FreeType のヒント)。負のジャンプの上限の定めは `rg -n -i 'neg_jump|negative jump|loopcall' docs/adr` で見つからなかった。
   - 何が問題か: 1 KB 弱のフォントのグリフ 1 つのネイティブヒントで約 1 分の CPU を使い、グリフごと、サイズごとに繰り返せる。FreeType では同じ負荷に 1 MB 級の直線のプログラムが要る (グリフ 2 個のフォントなら負のジャンプは 200 回まで)。前回の未確認 4 の答えでもある。

3. [中] 外から来る入力 (伸長の上限) — ライブラリが OT-SVG の gzip 文書を固定の 2 GiB まで展開する。呼び出し側は上限を渡せない
   - 根拠: `$R/crates/sofel-color/src/paint.rs:197` (`sofel_svg::document(doc, i32::MAX as usize)`)。調査 3 節の表は HarfBuzz の SVG の上限を「文書 16 MiB」とする。root [ADR 0066](../adr/0066-color-glyph-pixels.md) の 24 行は gzip を展開すると決めるが、`rg -n -i '上限|limit|MAX' docs/adr/0066-color-glyph-pixels.md` は該当なし。
   - 入力: 1500 MiB のゼロの gzip (1528778 B) を `SVG ` 表の文書にした `svg-gzbomb.ttf` (1529240 B、`$W/gen/mk2.py`)。
   - コマンド: `STEPS=color,paint $W/target/release/h glyph $W/in/svg-gzbomb.ttf 1 16`
     - `render_color_with: 25737 ms, peak 3145728 KB, maxreq 2097152 KB` → `Ok(())`
     - `color::paint_recording: 17691 ms, peak 3145728 KB, maxreq 2097152 KB` → `Svg`
   - 何が問題か: 前回の指摘 5 は CLI の値で、ライブラリと C ABI は呼び出し側が決めるとしていた。この経路はライブラリの中の固定値で、カラーグリフを 1 つ描くだけで 1.5 MB の入力が 3 GiB のピークになる。PNG の側は `budget.min(4096 * 4096)` (`$R/crates/sofel-glyph-render/src/colr_raster.rs:387-391`) で抑えている。

4. [低] 外から来る入力 (整数のあふれ) — PCF の大きさの計算に検査なしの加算があり、`overflow-checks` の有効なビルドで panic する
   - 根拠: `$R/crates/sofel-bitmapfont/src/noalloc/pcf.rs:353` (`.map(|v| (v + 36) / 72)`)。`:360` の `(v + res_y / 2)` と `:347` の `(v + 36135)` も同じ形。モジュール全体で `clippy::arithmetic_side_effects` を許している (`noalloc/pcf.rs:3`)。
   - 入力: `$R/crates/sofel-bitmapfont/tests/data/mono.pcf` の `POINT_SIZE` を 40、`RESOLUTION_Y` を 16843009 に書き換えた `pcf-ovf.pcf` (255 × 16843009 = 4294967295)。
   - コマンド: `$W/target/release/h validate $W/in/pcf-ovf.pcf` (`sofel_validate::validate`) と `h face …` (`FaceData::new`) → どちらも `panicked at …/noalloc/pcf.rs:353:26: attempt to add with overflow`。
   - release の CLI は wrap して `in/pcf-ovf.pcf: PCF +0x0: error: invalid font container: invalid PCF font`、rc=1。
   - 何が問題か: release では wrap の結果が 0 になり拒まれるので害は見えなかった。debug か `overflow-checks` 付きで作った C ABI では、指摘 4 (前回) のとおり abort になる。前回の変異 63021 回は、この入力に届いていなかった。

5. [低] 外から来る入力 (出力への埋め込み) — `sofel shape` はフォントのグリフ名の制御文字をそのまま書く
   - 根拠: `$R/crates/sofel-shape/src/serialize.rs:139-145` (名前を 127 バイトと最初の 0 で切るだけ)、`:324-331` (JSON は `"` と `\` だけをエスケープ)。`sofel info` は `escape_debug` を使う (`$R/crates/sofel-cli/src/info.rs:176`)。
   - 入力: post 2.0 のグリフ名を `ESC ] 0 ; PWNED BEL ESC [ 31m red LF line2` にした `post-esc.ttf` (`$W/gen/mk4.py`)。
   - コマンド: `sofel shape in/post-esc.ttf A | od -c` → `[ 033 ] 0 ; P W N E D \a 033 [ 3 1 m r e d \n l i n e 2 = 0 + 5 0 0 ]`。
   - `sofel shape --output-format=json in/post-esc.ttf A` を `json.loads` に渡すと `invalid json: Invalid control character at: line 1 column 8`。`"` と `\` を含む名前は正しくエスケープされた (`{"g":"a\",\"cl\":99,…`)。
   - 何が問題か: 端末に出すと、フォントが端末のエスケープ列 (タイトルの変更、色、行の偽装) を差し込める。JSON は制御文字で不正になる。HarfBuzz の `hb-shape` と同じ振る舞いである (HarfBuzz の側は動かしていない)。

6. [低] 外から来る入力 (資源の枯渇、CFF) — CFF の 20,000,000 命令の予算の中で、3 KB のフォントが数百 MB を確保する
   - 根拠: `$R/crates/sofel-read/src/cff/charstring.rs:1219` (予算)、`:280` (サブルーチン 16 段)。
   - 入力: 大域サブルーチンが次の段を 8 回呼び、葉が 48 引数の `rlineto` を 50 個持つ `cff-D4-K8.otf` (2920 B、`$W/gen/mk3.py`)。
   - コマンド: `STEPS=draw,ext,render $W/target/release/h glyph $W/in/cff-D4-K8.otf 1 16` → `draw unscaled: 410 ms, peak 102400 KB … segs=4915202`、`render: 548 ms, peak 344064 KB … Err("Raster(TooLarge)")`。9 段の `cff-D9-K8.otf` は予算で止まる (`draw 1261 ms, peak 204800 KB, ok=false`)。
   - 何が問題か: 上限はあり、止まる。ただし 1 グリフで数百 MB と約 0.5〜2 秒を使える (この入力は予算の約半分)。HarfBuzz の上限は 200000 (`$R/crates/sofel-outline/src/hb_cff.rs:41`)。

## 問題が見つからなかった項目

- SVG の `<use>` の扇形の参照 (10、18、22 段): `h svg in/svg-use-L<L>.svg 1` はどれも 1 ms、peak 180 KB 以下で `ParseError`。予算は `$R/crates/sofel-svg/src/tree.rs:155,289,383`。
- SVG の外部参照とスクリプト: `use` は `#` で始まる参照だけを引く (`tree.rs:311-316`)。`DOCTYPE` と `ENTITY` の処理は無い (`rg` で該当なし)。
- Type 1 の `callothersubr` と Multiple Master (CVE-2020-27930、2020-0938 の型): 引数の数は `usize::try_from` と `checked_*` で検査している (`$R/crates/sofel-outline/src/type1.rs:396-510`)。`seac` は入れ子を拒む (`type1.rs:536`、`$R/crates/sofel-read/src/cff/charstring.rs:1390`)。読んだだけ。
- Type 1 の `/Subrs N array`: `count > size / 4` を拒んでから確保する (`$R/crates/sofel-type1/src/noalloc/charstrings.rs:203-206`)。
- PFR の複合: 成分の合計を 64 までに限る (`$R/crates/sofel-outline/src/pfr.rs:89-92`)。ビットマップは入力の長さで画素数を抑え `try_reserve_exact` を使う (`$R/crates/sofel-bitmap/src/pfr.rs:126-144`)。読んだだけ (前回の未確認 3)。
- VARC: 辺 16384 と予算 2^24 (`$R/crates/sofel-outline/src/varc_draw.rs:462,563,889`)。読んだだけ。
- ラスタライザ: 幅と行が 0x10000 以上か、ppem の 16 倍を超えると `TooLarge` (`$R/crates/sofel-raster/src/lib.rs:276-288`)。
- PNG: カラーの描画は 4096×4096 まで、ビットマップは 0x7fff まで (`colr_raster.rs:387-391`、`$R/crates/sofel-bitmap/src/lib.rs:607-608`)。CVE-2020-15999 の型の 16 ビットへの切り詰めは見つからなかった。
- TrueType の命令: 算術は `wrapping_*` (`tt_hint.rs:1945-1947` ほか)。未定義の命令は IDEF が無ければ `InvalidOpcode` (`:1864-1875`)。再帰する FDEF は `Err("InvalidOutline")` で止まる。
- スタックの深さ: 100 段の複合の鎖 (`chain-D99.ttf`) と再帰する FDEF は、512 KB と 256 KB のスレッドで通る。128 KB では複合の鎖が `stack overflow` で abort する。
- BDF: ビットマップは読んだバイトだけを積む (`$R/crates/sofel-bitmapfont/src/lib.rs:82-89`)。
- 依存: `Cargo.lock` 10 個のうち外部の source を持つのは `fuzz/Cargo.lock` だけ (10 個、checksum 10 個、git 0)。`gallery-fonts.lock` は URL、SHA-256、バイト数を持つ。
- CLI: `Command::new` は無い。ファイルへの書き込みは `subset` の `-o` だけ (`$R/crates/sofel-cli/src/subset.rs:1517`)。

## 未確認

1. `$R/crates/sofel-capi/src/face.rs:43-46,54,62-66`: `Box<FaceData>` と `Box<[u8]>` から `&'static` の参照を作った後に、その Box を構造体へ移している。Box を移すと派生した参照が無効になる規則 (Stacked Borrows) では UB と報告される形である。`SofelFont` は生ポインタ (`lib.rs:104-110,462`) で避けている。`cargo +nightly miri --version` は `'cargo-miri' is not installed` で、動かして確かめていない。
2. 指摘 1〜3 を C ABI の関数から直接呼んだ再現。Rust の同じ関数と CLI で確かめただけ。
3. 指摘 1 のヒント付きの経路 (`V40` は 18 秒かかるが peak 1 KB) が、どこで時間を使っているか。
4. CID の Type 1 の指数的な実行 (前回の未確認 2 のまま)。
5. shape、subset、repack、instancing の資源の上限の動的な確かめ。GSUB、GPOS、gvar、avar2 の細工した入力は作っていない。
6. COLR v1 の最悪の時間 (辺 16384 × 点の多いグリフ)。
7. C ABI の `unsafe` の全数の読み (12162 行)。読んだのは `lib.rs:84-110,250-314`、`face.rs:14-80`。ポインタ演算 (`.add`、`.offset`、`copy_nonoverlapping`、`set_len`、`transmute`) は `rg` で該当なし。asan、tsan のテストは動かしていない。
8. 既存の 25 個の fuzz ターゲットの実行と、変異による実行 (今回は細工した入力だけ)。
9. HarfBuzz と FreeType の実物での、指摘 1、2、5 の同じ入力の振る舞い。調査の記述と上流の定数だけで比べた。
10. 元の checkout の `.claude/` の状態と、GitHub の側の設定。
