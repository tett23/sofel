# ADR 0418: 使い回すシェーピングのバッファで、フォントを番地でなく通し番号で見分ける

Status: accepted-pending

## 文脈

シェーピングのバッファを使い回すと、前のフォントの字形が返ることがある。フォントのバイト列を解放した後や書き換えた後に、同じ番地に同じ長さの別のフォントが載った場合である。

`UnicodeBuffer` は、文字の照会や lookup の索引などの控えを、次の行のために持ち続ける（[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md)）。この控えは寿命の引数を持たない。そのため、フォントが無くなった後も控えは残り、Rust の借用の検査もこの使い方を止めない。

控えが今のフォントのものかは、表の先頭の番地と長さで判断している。しかし、番地は解放の後に再び使われるので、この二つが同じでも中身が同じとは限らない。[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md) は、この鍵なら「アドレス再利用やハッシュ衝突による誤キャッシュを起こさない」と書いている。下の試験の結果は、この記述に反する。

`UnicodeBuffer` の説明にも C のヘッダーの `sofel_buffer_clear` の説明にも、この使い方を避けるようには書いていない。エラーも出ないので、呼び出し側は誤りに気づけない。

## 調査した事項

コードと試験の結果は、sofel の `main`（`f3cda04e`）のものである。

### 再現

小さな合成フォントを二つ作り、一つ目で 4 回シェーピングした後、同じ領域に二つ目を上書きして、同じバッファで同じ文字列をシェーピングした。結果を、新しいバッファで二つ目をシェーピングした結果と比べた。文字列は `ab` を 1、5、20、100、2000 回繰り返したものである。

| 二つのフォントで違うところ | 結果が誤った繰り返しの回数 |
| --- | --- |
| `cmap` の対応 | 1、5、20、100、2000 |
| `GSUB` の Coverage | 1、5、20、100、2000 |
| `GPOS` の Coverage | 5、20、100、2000 |
| `GDEF` のグリフの分類 | 1、5、20、100、2000 |
| `GSUB` の置き換え先 | なし |
| `GPOS` の調整量 | なし |
| `hmtx` の送り幅（可変でないフォント） | なし |

可変フォントの送り幅と `GDEF` の変動の値は試していない。どちらも番地と長さを鍵に含むので、同じ誤りが起きうると推測する。

### 番地を鍵にする箇所

| 箇所 | 控え | 鍵 |
| --- | --- | --- |
| `crates/sofel-shape/src/normalize.rs:178` `ascii_cmap_key` | ASCII の文字の照会結果 | `cmap` の番地と長さ、グリフの数 |
| `crates/sofel-shape/src/buffer.rs` `sync_gsub_only`、`sync_tables` | lookup の索引、文脈の索引、ClassDef の展開 | `GSUB`、`GPOS` の番地と長さ |
| 同 `sync_gdef_key`、`sync_gdef_var` | グリフの分類、マークの集合、変動の値 | `GDEF` の番地と長さ（変動の値は座標も） |
| 同 `RecycledAdvanceCache::bind` | 可変フォントの送り幅 | `hmtx` と `HVAR`（無ければ `gvar`）の番地と長さ、em の単位数、グリフの数、座標 |

`class_defs` と `ClassCache` も番地を鍵に含む。この二つは `reset_tables` で空になるので、上の表の鍵を直せば、前のフォントの値は残らない。

カラーグリフの `sofel_color::Scratch` も、`COLR` の番地と長さを鍵にする。ただし、こちらは [ADR 0165](0165-reuse-color-rendering-work-area.md) が呼び出し側の責任と決めており、`Scratch::clear` の説明と仕様書にも書いてある。

### いつからあるか

この鍵は、[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md) を実装したコミット `f18f3714`（2026-12-18）で入った。タグでは `v1.0.0-rc6` が含む。

### Golem suite で起きるか

各リポジトリの 2026-12-30 の `origin/main` を読んだ範囲では、どの呼び出し方でも起きない。確かめ方はコードを読むことだけで、動かしてはいない。

| 呼び出し側 | 起きるか | 理由 |
| --- | --- | --- |
| golem（`8e61c01b8`） | 起きない | バッファをフォントごとに持ち、フォントを閉じるときに破棄する（`modules/golem-font/cbits/golem/golem_font.c` の `shape_buffer_take_locked`、`golem_font_close`）。フォントのバイト列は自分の複製で、書き換えるのは開くときだけである（`wrap_bare_cff`、`keep_cmap_error_behavior`）。 |
| ktav（`eb8343c3`） | 起きない | 呼び出しごとに新しいバッファを作る（`src/probe.rs:1118`）。 |
| shem（`6a61e19`） | 起きない | sofel を使っていない。 |
| Aleph（`d686e56c`） | 起きない | sofel をリンクせず、`sofel` コマンドを子プロセスとして動かす（`src-tauri/src/sofel_specimen.rs:158`）。`sofel` コマンドと `sofel-glyph-render` は、バッファを次の行に使い回さない。 |

golem が使う sofel（`v1.0.0-rc6` + `aa174521`）と、ktav が使う sofel（`0eea5aab`）には、この誤りが含まれる。golem がバッファを複数のフォントで共有するように変われば、起きうる。

### 並行している作業

`.worktrees/hb-ft-2x-*` の 110 個の作業ツリーを、2026-12-30 に読んで確かめた。

- 鍵を作る `ascii_cmap_key` と `raw_key` は、110 個すべてで `main` と同じである。
- 鍵を比べる `sync_cmap`、`sync_gdef_key`、`sync_tables` は、108 個で `main` と同じである。残りの `gpos-digest` は計測の呼び出しを足しただけである。`shape-0349-trial` は控えの種類を増やしているが、鍵の形は同じである。
- 未コミットの草案を「番地」「アドレスの再利用」などの語で探した範囲では、未コミットの草案 `0288`（`0288-experiment-bounded-face-layout-cache.md`） だけが、番地と長さで別のフォントを同じと扱わないことを求めている。これは研究用の入口に限った決定で、`main` の鍵は変えない。

`shape-0349-trial` と 未コミットの草案 `0408`（`0408-shaping-lookup-tables-and-persistent-nominal-glyph-cache.md`） の草案は、行をまたいで残す控えを増やす。先にこの ADR を実装すれば、増えた控えも正しい鍵を使える。

## 実装すること

### フォントの通し番号

`Font` に、開くたびに変わる通し番号を持たせる。`Font::new` と `Font::for_shaping` は、プロセスで一つの `AtomicU64` から番号を取る。番号は 1 から始め、0 は「フォントなし」に使う。

`Font` を複製しても、番号は変えない。`Font` は不変で、値がある間は元のバイト列を借りている。そのため、番号が同じなら中身も同じである。

番号は公開しない。`sofel-font` に `#[doc(hidden)]` の取得関数を置き、`sofel-shape` だけが使う。

### 控えの鍵

上の表の四つの鍵から番地と長さを除き、通し番号に置き換える。

- 文字の照会結果と可変フォントの送り幅は、シェーピングに渡した `Font` の番号を使う。送り幅の鍵には座標を残す。
- lookup の索引と `GDEF` の控えは、`ShapePlan` を作った `Font` の番号を使う。`Layout` がこの番号を持つ。`GDEF` の変動の値の鍵には座標を残す。

### 文書

[ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md) の「型とデータ構造」節（`LazyLayoutCache` と `RecycledAdvanceCache` の鍵）、「実装すること > 1.」の世代管理、および「不変条件 I6」の記述を、この ADR で置き換える。採択のときに、同じ ADR のステータスの行に置き換える部分を書く。`docs/specifications/shaping.md` には、使い回したバッファを別のフォントに使ってよいことと、控えが通し番号で切り替わることを書く。

## 実装しないこと

- 公開 API と C ABI は変えない。
- 同じバイト列から開き直した二つの `Font` を、同じフォントとは扱わない。
- `sofel_color::Scratch` の決まり（[ADR 0165](0165-reuse-color-rendering-work-area.md)）は変えない。
- 複数のフォントの控えを同時に持つことはしない。

## 型とデータ構造

```rust
// sofel-font
pub struct Font<'a> {
    // 今あるフィールドは変えない
    serial: u64, // 開くたびに変わる。複製では変わらない
}

impl Font<'_> {
    #[doc(hidden)]
    pub fn serial(&self) -> u64;
}

// sofel-shape
pub(crate) struct Layout<'a> {
    // 今あるフィールドは変えない
    font_serial: u64,
}

pub(crate) struct LazyLayoutCache {
    layout_serial: u64, // gsub_key、gpos_key、gdef_key を置き換える
    cmap_serial: u64,   // cmap_key を置き換える
    // ほかのフィールドは変えない
}

struct RecycledAdvanceCache {
    font_serial: u64, // hmtx_key、hvar_key、units_per_em、num_glyphs を置き換える
    coords: Vec<i32>,
    // ほかのフィールドは変えない
}
```

## 不変条件

- I1: 使い回したバッファのシェーピングの結果は、直前までに使ったフォントとその番地に依らず、新しいバッファの結果と一致する。
- I2: `Font::new` か `Font::for_shaping` が返した二つの `Font` の番号は異なり、0 にならない。複製した `Font` の番号は元と同じである。
- I3: 同じ `Font` と `ShapePlan` を使い続ける間は、行が変わっても控えを捨てない。

| 入力 | 期待 | 不変条件 |
| --- | --- | --- |
| 同じ領域を、`cmap`、`GSUB`、`GPOS`、`GDEF` のどれかだけが違うフォントで上書きする | 新しいバッファと一致する | I1 |
| 同じ領域を、`hmtx` か `HVAR` だけが違う可変フォントで上書きする | 新しいバッファと一致する | I1 |
| 二つのフォントを交互に使う | 新しいバッファと一致する | I1 |
| 二つの `Font` のうち、一方で作った `ShapePlan` を他方のシェーピングに使う | 新しいバッファと一致する | I1 |
| 空の行、1 文字の行の後にフォントを替える | 新しいバッファと一致する | I1 |
| 同じバイト列を 2 回開く | 番号が異なり、結果は一致する | I1、I2 |
| `with_shaping_tables` で複製する | 番号が同じである | I2 |
| 同じフォントで行を続ける | 温めた後の確保が 0 回のままである | I3 |

## 受けいれ条件

- A1: I1 から I3 の試験が通る。I1 の試験は、直す前のコードで、上の「再現」の表のとおり失敗する。
- A2: `sofel-conformance` の `harfbuzz_shape` が通る。
- A3: 同じフォントで行を続けるシェーピングのサイクル数が、直す前の 1.02 倍以下である。
- A4: `wasm32-unknown-unknown` 向けのビルドと、`scripts/check-deps.sh` が通る。

## テスト設計

- I1: `crates/sofel-shape/tests/adr0418_font_serial.rs` に `adr0418_i1_...` を置く。「再現」の試験を使い、可変フォントと、上の表の残りの行を足す。長さは 1 文字から 4000 文字までとする。
- I2: `sofel-font` に `adr0418_i2_...` を置く。複数のスレッドで同時に開いた番号に、重なりが無いことも確かめる。
- I3: 今ある `adr0247_i2_i5_reused_glyph_buffer_loop_zero_allocs` に加え、控えを捨てた回数を数える `adr0418_i3_...` を置く。
- A3: `sofel-bench` のシェーピングの項目を、直す前と後で交互に計る。

## トレードオフ

同じバイト列を行ごとに開き直す呼び出し側では、行ごとに控えを捨てるので遅くなる。今は番地が同じなら控えが残る。遅くなる量は計っていない。`Font` を一度だけ開いて使い続ければ、この遅さは避けられる。上で調べた golem は、すでにそうしている。

TrueType Collection の二つのフェイスが `GSUB` などを共有していても、フェイスを替えるたびに控えを捨てる。

`sofel-font` に、プロセスで一つの可変の値が増える。番号は控えの鍵だけに使い、出力には現れない。`Font` は 8 バイト大きくなる。

次の案は採らない。

- **呼び出し側の責任にする**: [ADR 0165](0165-reuse-color-rendering-work-area.md) と同じ扱いにして、文書に書くだけにする。変更は小さいが、守らなかったときに、エラーも無く誤った字形が返る。
- **`into_unicode` で控えを捨てる**: 誤りは無くなるが、行をまたぐ再利用で速くするという [ADR 0256](0256-aot-shaping-accel-soa-buffer-and-context-dfa.md) の目的を失う。
- **表の中身のハッシュを鍵にする**: 行ごとに表の全体を読む手間がかかり、衝突の可能性も残る。
- **`UnicodeBuffer` に寿命の引数を付ける**: 借用の検査で防げるが、公開 API が変わり、C ABI からの呼び出しは守れない。

## 参考文献

なし
