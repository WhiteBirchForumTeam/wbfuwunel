# 在 OpenBSD 8.0 上建置與執行

> 完整的做法（工具鏈、login class、建置、rc.d）在上游的 [/docs/deploying/openbsd.md](../../deploying/openbsd.md)，
> 那份是在 **OpenBSD 7.9** 上驗證 1.8.3 的。這份只記 **8.0 跟它不一樣的地方**，以及在 8.0 上實際編、實際跑 1.9.0 的結果。
> 上游那份不改：它是上游的檔案，fork 改了會在同步時衝突。
>
> 實測日期 2026-11-30，版本 `1.9.0`（`fc56e0ac2`），OpenBSD 8.0 `GENERIC.MP` amd64
> （PVE 上的 VM：6 vCPU、6 GB RAM、8 GB swap 檔）。

## 跟 7.9 不一樣的地方

| 項目 | 7.9（上游文件） | 8.0（這次實測） |
|---|---|---|
| Rust | release 的套件是 1.94.1，比 `rust-version = "1.95.0"` 舊，要從 `-current` 拿 | **release 的套件 `rust-1.98.1` 就夠**，不用碰 `-current`。但這是系統的 rustc，不是 `/rust-toolchain.toml` 釘的 `1.95.0`：OpenBSD 是 Rust 的 tier 3 平台，官方不發行編好的工具鏈，只能用套件（上游 7.9 那份也是）。證明的是版本下限滿足，不是用了專案釘的編譯器；lint 結果和 debug 行為不保證跟 1.95.0 一樣 |
| LLVM（`rust-librocksdb-sys` 的 bindgen 要 libclang） | `llvm-21.1.8p4`，`LIBCLANG_PATH=/usr/local/llvm21/lib` | `llvm-22.1.8p10`（套件庫也有 `llvm-21.1.8p7`），`LIBCLANG_PATH=/usr/local/llvm22/lib`。`pkg_add` 一樣要寫完整版本，不然會說名稱不明確 |
| CMake、GNU make | 列在「驗證過、不是最少」的組合裡 | **沒用到**。這次裝了 `cmake-4.3.5v1`、`gmake-4.4.1p0`，但整個 `build/` 目錄沒有 `CMakeCache.txt`，任何 build script 的輸出都沒有呼叫 cmake 或 make；`aws-lc-sys` 的輸出是 `Building with: CC`（在 Windows 上它用 CMake，見 [/docs/design/build/windows-build.md](windows-build.md)）。所以**這次的建置**沒有用到它們。最少的依賴組合**沒有實測**（沒有拔掉 cmake、gmake 再重編一次），很可能只要 LLVM |
| 執行時連的函式庫 | `libc.so.103.0`、`libc++.so.12.0`、`libc++abi.so.9.0`、`libpthread.so.28.1`、`libm.so.10.1` | `libc.so.104.0`、`libc++.so.13.0`、`libc++abi.so.10.0`、`libpthread.so.28.1`、`libm.so.10.1`（這次的 `ldd` 還列了 `/usr/libexec/ld.so`，上游的輸出沒有這一行） |

兩版都連這五個；`libc`、`libc++`、`libc++abi` 的主版本換了，`libpthread`、`libm` 沒換。
主版本會隨 OpenBSD 版本換：**升級 OpenBSD 之後要重編**，舊版編的執行檔找不到它連結的 `libc.so` 主版本。
`/usr/local/lib` 的東西一個都沒用到：LLVM 只在建置時需要，跑的那台可以不裝。

## 建置

login class 照上游文件 §「Raising the login class limits」，一字不改，8.0 上也一樣必要：預設的 class
資料段只有 1.5 GB、檔案 512 個、程序 128 個，建置和伺服器都不夠。建置用的帳號改成那個 class 之後，
重新登入的 `ulimit -a` 是資料段 128 GB（`infinity` 在 amd64 的上限）、檔案 8192、程序 1024、堆疊 16 MB。

```sh
export PATH=/usr/local/bin:/usr/local/sbin:$PATH
export LIBCLANG_PATH=/usr/local/llvm22/lib
export CARGO_TARGET_DIR=$HOME/wbfuwunel-target
export RUSTFLAGS="-Ctarget-cpu=westmere"
cargo build --release --locked -j4 -p tuwunel --no-default-features \
    --features brotli_compression,element_hacks,gzip_compression,media_thumbnail,release_max_log_level,url_preview,zstd_compression
```

- feature 跟上游文件那組一樣：不含 `io_uring`、`systemd`（只有 Linux）和 `jemalloc`。`-Ctarget-cpu=westmere` 的理由見上游 §「RocksDB on amd64」。
- 原始碼用 `git archive` 傳上去，建置機不用裝 git。
- **冷建置 61 分 37 秒**（`-j4`），沒有遇到上游記錄的 cargo 卡住。產出的 `tuwunel` 103.7 MB，動態連結，只連上表那幾個基本系統的函式庫（`ldd` 確認過）。

## 實跑驗證

以建置用的帳號在前景跑，只聽 `127.0.0.1:8008`，`allow_federation = false`，用 `registration_token` 開放註冊：

| 項目 | 結果 |
|---|---|
| 啟動、`/_matrix/client/versions` 有回應 | ✅ |
| 用註冊 token 註冊帳號（UIAA 兩步） | ✅ 拿到 access token |
| 建房間、送一則訊息、`/messages` 讀回來 | ✅ |
| `SIGTERM` 結束 | ✅ 結束碼 0 |
| 重啟、讀回同一則訊息 | ✅ 資料庫重開之後還在 |
| 兩次啟動的 log 裡的 `error` | 0 筆 |
| 記憶體 | 常駐約 56 MB；資料庫 1.9 MB |

**這次沒驗到的**：聯邦（關著）、rc.d 啟動（上游文件有，這次只在前景跑）、chroot 和 pledge／unveil、
`jemalloc`、放在沒有 `wxallowed` 的檔案系統上跑（這台 VM 只切了一塊 `/`，整台都是 `wxallowed`）。

## 執行時不需要 shell

為了之後放進 chroot 查過原始碼。**掃的是這個 repo 的 `src/`**（找 `process::Command`），依賴的 crate 沒有掃。
在 `src/` 裡，執行時會開外部程式的只有兩處，都不經過 shell：

- 管理指令的重啟（`src/main/restart.rs`）：用 `exec` 換成同一支執行檔。放進 chroot 時，執行檔在 chroot 裡也要在同一個路徑，不然重啟會失敗；也可以改由 rc.d 從外面重啟。
- 影片縮圖（`src/service/media/video.rs`）：由 `media_video_thumbnail_command` 指定的外部程式（範例是 ffmpeg）。**預設是空的，空的就不執行任何程式。**

`Command` 其他的出現處（`src/macros/`、各個 `tests`）只在編譯或測試時用。
所以就這個 repo 的程式來看，chroot 裡可以不放 shell 和任何指令（依賴的 crate 會不會在執行時開程式，要另外查，或在 chroot 裡實跑確認），只放 `ld.so`、上表的函式庫、執行檔、設定、資料目錄；
要聯邦的話還要 `/etc/resolv.conf`，和對外 TLS 用得到的憑證。

## 在 OpenBSD 上寫測試腳本的坑

- ksh 有內建的別名 `stop`（`kill -STOP`）：函式取名 `stop` 會讓整個檔案解析失敗（`syntax error: '(' unexpected`），改名就好。
- 基本系統的 `head` 沒有 `-c`。
- 從 Windows 經 ssh 把含反斜線的內容（例如 `login.conf` 的續行）塞進指令列，反斜線會被吃掉；先寫成檔案再 `ssh … < 檔` 傳過去。
