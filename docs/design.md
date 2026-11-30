# my-pico-rt v2 設計メモ

- 対象: Raspberry Pi Pico 2 W / RP2350 / Arm Cortex-M33
- 開発計画: [roadmap.md](roadmap.md)
- 旧コードの扱い: [migration-notes.md](migration-notes.md)

この文書は Workspace の構成とクレートの責務を定める。クレートは必要になった Phase で追加する。

## 1. クレートの責務

| クレート | 状態 | 責務 | 主な依存先 |
|---|---|---|---|
| `arch/cortex-m33` | 未作成（Phase 5） | 例外フレーム、EXC_RETURN、CONTROL、MSP/PSP/PSPLIM、MPU、コンテキスト切り替えなど、CPU に依存する処理 | `core` |
| `hal`（`pico-hal`） | あり（RP2040 のまま。Phase 1 で移植） | RP2350 のレジスタ操作とドライバ（クロック、リセット、GPIO、UART、SIO、タイマー）。アプリ管理については知らない | `core`、PAC 等 |
| `rt`（`pico-rt`） | あり（RP2040 のまま。Phase 1〜4 で移植） | 起動処理、ベクタテーブル、コア管理、同期、async executor。単独でもベアメタルランタイムとして使える構造にする | `hal`、`arch` |
| `util` | あり（中身は空） | リングバッファなど、ハードウェアに依存しない汎用データ構造。ホストでテストできる状態を保つ | `core` |
| `kernel` | 未作成（Phase 5〜8） | Core 1 のアプリ実行、ライフサイクル、IPC の受け口 | `arch`、`rt`、`app-abi`、`app-format` |
| `services` | 未作成（Phase 4〜） | Core 0 の管理サービス、デバイスサービス、通信サービス | `rt`、`hal`、`app-abi` |
| `app-abi` | 未作成（Phase 6） | システムコール番号、エラーコード、ABI バージョンなど、固定幅整数で表した安定 ABI | `core` のみ |
| `app-format` | 未作成（Phase 6） | `.papp` パッケージ形式の定義と検証。ホストでテストする | `core` のみ |
| `app-sdk` | 未作成（Phase 6） | アプリ用スタートアップ、リンカースクリプト、最小 Rust API | `app-abi` |
| `firmware/pico2w` | 未作成 | 各レイヤーを統合したボード構成。具体的なインスタンスとサービスを組み合わせる | 上記すべて |
| `tools` | 未作成（Phase 6〜7） | ELF パッケージャー、`cargo-pico-app`、管理 CLI。`std` を使う | `app-abi`、`app-format` |
| `example/*` | あり | 低レイヤーの回帰試験。現在の `hello-world`、`dual-core`、`interrupt` は RP2040 向けの実装で、thumbv8m でのコンパイル確認だけに使っている | `rt`、`hal` |

## 2. 依存方向のルール

- `app-abi` と `app-format` は `hal`、`rt`、`kernel` に依存しない。ホストツールとファームウェアの両方から使う。
- `hal` は `kernel`、`services` などアプリ管理の層に依存しない。
- `util` はハードウェアに依存しない。Arm 固有の `asm!` を含めない。
- ボード固有の設定と、どのインスタンスを使うかは `firmware` 層で決める。
- アプリと kernel の境界に Rust ABI を露出させない（`app-abi` の `repr(C)` と固定幅整数だけを使う）。

## 3. ビルドとテスト

ファームウェアのターゲットは `thumbv8m.main-none-eabi`。ルートの `.cargo/config.toml` には既定ターゲットを置かず、ホスト向けの操作とファームウェア向けの操作を cargo alias で分けている。

| コマンド | 内容 |
|---|---|
| `cargo fw-build` | Workspace 全体を thumbv8m 向けにビルドする |
| `cargo fw-clippy -- -D warnings` | thumbv8m 向けに clippy を実行する |
| `cargo host-test` | ホストで単体テストを実行する（現在は `util` が対象） |
| `cargo host-clippy -- -D warnings` | ホスト向けクレートに clippy を実行する |
| `cargo fmt --all --check` | フォーマットを確認する |

- ホストで動かすクレートを追加したら、`.cargo/config.toml` の `host-test` と `host-clippy` に `-p` で追加する。
- `hal` と `rt` は Arm 命令の `asm!` とパニックハンドラを含むため、ホストではビルドしない。
- `example/*/.cargo/config.toml` で既定ターゲットを thumbv8m にしているので、example のディレクトリ内では `cargo build` だけでファームウェアをビルドできる。
- リンカースクリプトは `rt/build.rs` が `OUT_DIR` にコピーし、ルートの設定にある `-Tlink.ld` で読み込む。
- CI（`.github/workflows/ci.yml`）は、上の表のコマンドと release ビルドを push と pull request ごとに実行する。

## 4. 現時点の制約

- `rt/link.ld` のメモリマップ、`rp2040-boot2` によるブートローダー、`hal` のレジスタアドレスは RP2040 のまま残っている。そのため、ビルドしたファームウェアは RP2350 では起動しない。Phase 1 で IMAGE_DEF とメモリマップを RP2350 向けに置き換える。
- example の Makefile の書き込み手順（OpenOCD の `target/rp2040.cfg`、`elf2uf2-rs`）も RP2040 向けで、Phase 1 で更新する。
- ヒープアロケータは使わない。`alloc` を必要とするコードは、ロードマップの該当 Phase で再設計するまで追加しない。
