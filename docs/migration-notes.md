# RP2040 版からの移行メモ

- 旧版の保存先: タグ `rp2040-prototype`、ブランチ `legacy/rp2040`（どちらも c662b28）
- 旧版の復元: `git checkout rp2040-prototype`（thumbv6m-none-eabi、Rust 1.100.1 でビルドできる）
- 関連文書: [roadmap.md](roadmap.md)、[design.md](design.md)

v2 では旧コードを互換性維持の対象にしない。下の表で「削除」とした部品は v2 のツリーから取り除いた。参照するときは上のタグを使う。「残す」とした部品も RP2040 前提のコードで、表の Phase で移植または再実装する。

## 1. 部品ごとの扱い

| 旧パス | v2 での扱い | 理由 | 再実装の Phase |
|---|---|---|---|
| `util/src/sync.rs`（`RawUnsafeLock`） | 削除 | 排他制御をしていない（§2.1） | 3 |
| `util/src/allocator.rs` | 削除 | アラインメントとサイズの扱いに誤りがある（§2.2） | 必要になったら（4, 6） |
| `rt/src/allocator.rs`、`#[global_allocator]`、`link.ld` の `_heap_start` | 削除 | 上記のアロケータを使っており、MVP ではヒープを使わない | 同上 |
| `util/src/linked_list.rs` | 削除 | 空のリストで panic し、借用期間も正しくない（§2.3） | 固定長配列とリングバッファで置き換える（3–4） |
| `rt/src/task.rs`、`example/async-test` | 削除 | dummy waker による busy poll で、ヒープを前提にしている（§2.4） | 4 |
| `rt/src/spin_lock.rs`、`hal/src/sio.rs` の `SioSpinLock*` | 削除 | RP2350 でのハードウェアスピンロックの扱いが未確認（§2.5） | 3 |
| `rt/src/process.rs`、`rt/src/asm.s` | 削除 | 未使用。Cortex-M0+ 専用で、境界を確認していない（§2.6） | 5 |
| `rt/build.rs` の `cc` によるアセンブル | 削除 | `asm.s` を削除したため不要になった | — |
| `rt/src/lib.rs` の `SVCall` | 残す | ベクタテーブルから参照している。問題は §2.7 | 5 |
| `rt/src/lib.rs` の `boot_core1` | 残す | 問題は §2.8 | 2 |
| `rt/src/lib.rs` の `Reset`、ベクタテーブル、`entry!`、`systick_entry!` | 残す | RP2350 の起動処理に置き換える | 1–2 |
| `rt/link.ld`、`rp2040-boot2` | 残す | RP2040 のメモリマップと boot2 | 1 |
| `hal/src/*`（clock、resets、gpio、uart、sio、systick） | 残す | レジスタアドレスと初期化手順が RP2040 のまま | 1–2 |
| `example/hello-world`、`dual-core`、`interrupt` | 残す | thumbv8m でのコンパイル確認に使う。RP2350 実機では動かない | 1–2 |

Phase 0 で行った変更は次の3つ。

- ビルドターゲットを `thumbv6m-none-eabi` から `thumbv8m.main-none-eabi` に変えた。
- `-D warnings` で clippy を通すため、`unsafe fn` に `# Safety` を書き、`static mut` への直接参照をやめた。
- `hal` では `clippy::new_without_default` を許可した。

## 2. 既知の問題

### 2.1 `RawUnsafeLock`

`lock()` と `unlock()` は何もせず、`try_lock()` は常に `true` を返す。それでも `lock_api::Mutex` に包むと `Sync` になるため、safe なコードから両コアで同時に `&mut T` を取得できてしまう。旧版では `util::allocator::LockedAllocator` が使っていた。

### 2.2 `util::allocator::Allocator`

- `alloc()` はアラインメント調整後のアドレス `tar_addr` を計算し、`[next_addr, tar_addr)` を空きリストに戻す。ところが返している値は調整前の `next_ptr` で、空きリストに戻した領域と返した領域が重なる。
- ブロックが条件を満たすかの判定式 `next_ptr % align + size <= block_size` は、アラインメントに必要なパディングを正しく計算していない。
- `alloc()` は2のべき乗のブロック（`MIN_BASE_SIZE << min_idx`）を切り出すのに、`dealloc()` は `MIN_BASE_SIZE` 単位に丸めたサイズしか返さない。この差分がリークする。
- `rt` 側は `_heap_start` から 0x2000 バイトを固定で渡しており、RAM の終端やスタックと重ならないかを確認していない。

### 2.3 `util::linked_list::LinkedList`

- 空のリストで `pop()` を呼ぶと `None` を返さずに panic する。
- `iter(&self)` と `iter_mut(&mut self)` は、`self` の借用ではなくリスト全体のライフタイム `'a` を持つ参照を返す。そのため、イテレータで取得した参照を持ったままリストを変更でき、`&mut` が重複しうる。
- `&'a mut ListItem<'a, T>` という形のため `'a` が不変（invariant）になり、要素の寿命がリスト全体に固定される。

### 2.4 `rt::task::SimpleExecutor`

- waker は何もしない dummy で、`Pending` を返したタスクをすぐキューに戻すため、busy poll になる。
- `Box::pin` でグローバルアロケータを前提にしている。
- 上記の `LinkedList` に依存している。

### 2.5 SIO ハードウェアスピンロック

RP2350 の Errata（RP2350-E2）では、SIO のハードウェアスピンロックが意図せず解放されうる問題が報告されている。Phase 3 ではデータシートで条件を確認し、アトミック命令によるロックに置き換えるかを決める。旧実装では、同じ番号 `N` を使う別々の `PiSpinLock<N>` が同じハードウェアロックを共有していたが、型ではそれを防げなかった。

### 2.6 `process.rs`、`asm.s`

- `asm.s` は `.cpu cortex-m0plus` 向けで、`r8`〜`r11` を `mov` 経由で退避している。v8-M Mainline では `push {r4-r11}` で直接退避でき、PSPLIM と FPU の状態も扱う必要がある。
- `call_process` はスタックサイズを 1024 バイトと仮定して例外フレームを書き込み、範囲を確認していない。どこからも呼ばれていなかった。

### 2.7 `SVCall`

- LR が `0xFFFFFFF9`（MSP の Thread mode から呼ばれた）かどうかだけを見て、`CONTROL` を非特権+PSP と特権+MSP の間で切り替えている。SVC 番号も引数も検証しない。
- EXC_RETURN と完全一致で比較しているため、FPU を使ってスタックフレームの形式が変わったり、セキュリティ状態が変わったりすると判定を誤る。Phase 5 では TrustZone の状態を確認し、EXC_RETURN のビットごとに判定するように作り直す。

### 2.8 `boot_core1`

- FIFO ハンドシェイクにタイムアウトがない。Core 1 が応答しないと Core 0 が永久に待つ。
- Boot ROM に渡すベクタテーブルのアドレスとして `_reset_vector`（ベクタテーブルの先頭 + 4）を渡している。RP2040 では VTOR の下位ビットが無視されるため偶然動いていたが、本来は `_vector_table` を渡すべきである。
- 起動シーケンス（0, 0, 1, VTOR, SP, entry）は RP2040 の Boot ROM 仕様に基づいている。RP2350 の仕様は Phase 2 で確認する。

### 2.9 その他

- `rt/link.ld` は RP2040 のメモリマップ（Flash 2 MiB、RAM 256 KiB）で、スタック、ヒープ、コア別の領域を区別していない。
- ベクタテーブルは例外14個分しかなく、外部割り込み（NVIC）のエントリがない。
- パニックハンドラは無限ループするだけで、診断情報を出力しない（Phase 1 で最小限の診断出力を追加する）。
