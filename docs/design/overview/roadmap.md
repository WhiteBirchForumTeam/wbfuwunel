# 開發路線圖

> **這份文件回答：接下來做什麼、可能做什麼、明確不做什麼。** 它是給維護者排優先序用的，
> 不是設計文件 —— 每一項的「為什麼」與「怎麼做」在它指向的那份文件裡，這裡只講順序、狀態、前提。
>
> 狀態標記：✅ 已合併 · 🔧 進行中 · 📄 有提案待同意 · 🔲 下一步 · 💭 候選（還沒決定要不要做）· 🚫 明確不做。
> 每一項改狀態時順手改這裡；這裡的狀態如果跟 [`CHANGELOG-fork.md`](../../../CHANGELOG-fork.md) 對不上，以 CHANGELOG 為準。
>
> 最後更新：2026-10-11（PR #113 合併後）。⚙️ 等維護者決定的：§2.9 末尾那件（連線死掉後名額 ~5 秒才回來）；§3 的候選；分支 `docs/room-version-prev` 上的提案（每次告知房間版本號時同時帶「變動前的那一個」，讓 client 只查變動的那一個人）。🔲 手上的工作在 §2.15。

## 0. 目標，一句話

一套**由維護者完全掌控**的即時通訊服務：資料存在哪、留多久、誰讀得到，由維護者決定；
容量有界、算得出來；大檔案與串流是一等公民。完整的理由與非目標在
[/docs/design/overview/why-not-matrix-and-core-design.md](why-not-matrix-and-core-design.md)（下稱「核心設計」）。

**分岔會很大，而且會持續變大。** 與 Matrix 規格相容不是目標；上游持續合併進來，方向由這裡決定。

## 1. 已經做完的

| 項目 | 狀態 | 去哪看 |
|---|---|---|
| fork 定位、分支模型、改動流程、Windows 建置 | ✅ | [/docs/design/overview/fork-overview.md](fork-overview.md)、[/docs/design/build/windows-build.md](../build/windows-build.md) |
| 媒體引用計數（精確計數、merge operator、哨兵）—— **已被 #24 的持有者集合取代** | ✅ PR #7 → 退場 | [/docs/design/media/media-gc.md](../media/media-gc.md) §2、§4（歷史） |
| 媒體的真正刪除：收集器、墓碑 410、`migrate-references`（migrate 已在 #24 拔掉） | ✅ PR #10 | [/docs/design/media/media-gc.md](../media/media-gc.md) §3、§6 |
| 每個 mxc 一鎖，關掉收集器與同時加持有者的窗口 | ✅ PR #12 | [/docs/design/media/media-gc.md](../media/media-gc.md) §3.3 |
| 分塊上傳／下載 B 支：WebSocket 通道、上傳中間層（進度列＋記憶體＋每上傳一鎖）、規格黃金向量 | ✅ PR #18 | [/docs/design/wire/wire-format.md](../wire/wire-format.md) §6.1、[/docs/design/media/chunked-upload.md](../media/chunked-upload.md) §3.1、[/docs/design/wire/wbf-vectors.json](../wire/wbf-vectors.json) |
| 分塊上傳／下載 A 支：wbf pack、`EncryptedFileInfo`、有序上傳與續傳、串流模式、按塊下載、sweeper、`POST /_wbf/v1/pack` | ✅ PR #16 | [/docs/design/media/chunked-upload.md](../media/chunked-upload.md)、[/docs/design/media/chunked-upload-spec.md](../media/chunked-upload-spec.md)、[/docs/design/wire/wire-format.md](../wire/wire-format.md) |
| 每房 `r_seq`、全域 `g_seq`、`Event/Recent` | ✅ PR #22 | [/docs/design/events/room-seq-and-recent.md](../events/room-seq-and-recent.md) |
| **媒體持有者集合**取代計數；附件隨送訊息宣告（header／`Event/Send`）；7 天掃描；舊 client 一次性警告；fork 自報引擎名 | ✅ PR #24 | [/docs/design/media/media-holders.md](../media/media-holders.md)、[/docs/design/media/media-attachments.md](../media/media-attachments.md) |

媒體這幾支合起來是/docs/design/overview/why-not-matrix-and-core-design.md §5.4「刪除語意」的 server 端，**沒有寬限期**（訊息消失媒體立刻消失）；
「不確定就持有」現在的形狀是：**沒有 `mxc_managed` 列的既存媒體永不自動刪**，沒有重算工具。

**現在成立的性質**：這個模型上線後上傳的媒體，壽命等於持有它的東西（事件、原文備份、頭像）的壽命；
上傳後 7 天內沒有任何持有者的會被掃掉。用量等於實際保留的內容加上既存媒體，沒有漏水。

## 2. 下一步（順序已定）

### 2.1 ✅ 媒體層：分塊上傳、續傳、按塊下載（A 支 #16、B 支 #18 都已合併）

/docs/design/overview/why-not-matrix-and-core-design.md §5.2 的主體，也是 fork 的第一個「使用者看得到」的功能。提案 [/docs/design/media/chunked-upload.md](../media/chunked-upload.md) 維護者 2026-09-03
同意（PR #15）；**A 支（pack、上傳、下載、sweeper、HTTP 一包一請求）已合併（PR #16，2026-09-03）；B 支（WebSocket 通道 `/_wbf/v1/ws`、上傳中間層、規格黃金向量 `/docs/design/wire/wbf-vectors.json`）已合併（PR #18，2026-09-04）**。server 端到這裡就算能用；下一步是 client（§4），server 側留的是主動推送（邊上傳邊下載）、發送拆 mpsc task、benchmark。
pack 格式與 kind 分配在 [/docs/design/wire/wire-format.md](../wire/wire-format.md)，**未來所有 HTTP 請求都會遷到這條通道**。

- **範圍**（最終模型，見 [/docs/design/media/chunked-upload-spec.md](../media/chunked-upload-spec.md)）：`Create` 一次宣告（16 byte `EncryptedFileInfo` ＋ client 加密的檔案描述）；塊嚴格有序、`seq` 即塊索引、server 不判斷密文長度只記位置；串流模式；單檔上限與截斷；下載按塊或明文位置一次整塊交回。完整性是 client 的 AEAD 標籤加 pack 的 CRC-32C，**沒有 Merkle**（早期草案的殘留，維護者 2026-09-03 改用 CRC）。
- **前提**：/docs/design/overview/why-not-matrix-and-core-design.md §7 待驗 3（塊大小）要先量；§7 待驗 1（要不要 DAG）**不擋這一步** —— 媒體層不依賴事件層的形狀。
- **接縫**（見 [/docs/design/overview/repo-structure.md](repo-structure.md)）：`src/api/client/media.rs` 新端點、`src/service/media/` 分塊與樹的邏輯、
  `src/database/maps.rs` 塊索引、`src/service/storage/` 既有的 object_store 抽象放 bytes。
- **與引用計數的關係**：一個分塊媒體仍是一個 mxc、一個計數；塊是 mxc 底下的東西，`media.delete()` 的前綴刪除順手連塊一起刪。
  這是為什麼刪除要先做：分塊上去之後，孤兒的體積會是現在的十倍百倍。
- **流程**：先寫提案 → 維護者同意 → 開分支。提案要回答塊大小、pending upload 的過期（既有 `mediaid_pending` 可參考）、
  未完成上傳的清理（跟 `media_gc_migrate_skip_recent_seconds` 是同一個問題）。

### 2.2 🔲 串流播放（分塊之後自然得到）

分塊做完，串流播放就是客戶端「用明文位置要對的塊」；server 端已經沒有要補的了，B 支的 WebSocket 只是把同一套 pack 換條線。
不另開項目，併在 2.1 的驗收裡：**一個大於 1 GB 的檔案，中途 seek 不必下載前面的部分。**
⚠️ 狀態留在 🔲 是因為**這個驗收沒跑過**（2026-09-14 對過）：用明文位置讀塊的功能在，e2e6 只對小檔驗過，沒有大於 1 GB 的檔案中途 seek。

### 2.3 ✅ 流式訊息（文字 token 串流）→ Draft Message（PR #45）

/docs/design/overview/why-not-matrix-and-core-design.md §5.3 的這一項已經以 **Draft Message** 的形狀實作並合併（[/docs/design/events/streaming-messages.md](../events/streaming-messages.md) 第四版，進度記在 §2.9 的工作 3）：
一則真的佔位事件當錨、草稿用它的 `g_seq` 命名、內容變化只廣播不進庫。
⚠️ 這一節原本寫的是「走短暫訊息旁路、對照 `rooms/typing/` 與 sync 喚醒、等維護者同意」—— 那是**已作廢的第二／三版**草案。它在 #45 合併後沒有被改，#52 的文件同步也漏了（那輪掃的是 #50／#51 改了哪些事實，沒有把狀態標記本身當成要掃的事實）。

### 2.4 ✅ 每房 `r_seq`、全域 `g_seq` 與 `Event/Recent`（issue #20，PR #22 已合併 2026-09-06）

client（wbf-matrix-client）的聊天模型要 server 配合的兩件事。設計 [/docs/design/events/room-seq-and-recent.md](../events/room-seq-and-recent.md)：
兩個位置寫進存起來的 PDU 的 `unsigned`（一個寫入點、所有讀路徑自動帶）、startup migration 回填既有 room；
`Event/Recent` 依 client 快取的 `cg_seq` 只回差異，k 路合併不加索引。順手加了 `[profile.e2e]`（/docs/design/build/windows-build.md）。


### 2.5 ✅ E2EE 下的媒體引用 → 持有者集合（提案 PR #23，實作 PR #24，2026-09-06 合併）

破口：計數的 +1 來自 server 讀 content，E2EE 房間讀不到。定案分兩層：**來源**換成送訊息時宣告 `attachments`
（[/docs/design/media/media-attachments.md](../media/media-attachments.md)），**形狀**換成外鍵集合（[/docs/design/media/media-holders.md](../media/media-holders.md)），
`migrate-references` 拔掉，既存媒體永不自動刪。**client 端必須同步**（/docs/design/media/chunked-upload-spec.md §12），否則 E2EE 房間的附件 7 天後被掃掉。

### 2.6 ✅ 合併後再審與外部審查的修補（[/docs/design/history/review-followups-2026-09-06.md](../history/review-followups-2026-09-06.md)），三支，維護者 2026-09-06 同意

PR #24 合併後對 main 重看一次，加上 `../external-review` 兩輪（2026-09-05）逐條對現在的程式碼驗證；外部審查 14 條裡 4 條已由 #24 修掉、8 條仍在、1 條降級、1 條文件講反話，另抓到 1 條新的 P1。

| 分支 | 內容 | 狀態 |
|---|---|---|
| `media/managed-origin` | 既存媒體被縮圖拉進 `mxc_managed` 後 7 天被掃（P1，只有 `create`／Seal 確立受管）；`(mxc, Interfix)` 前綴；頭像幽靈持有者；墓碑 TTL 文件 | ✅ PR #26 |
| `wbf/auth-and-ws-lifetime` | `/_wbf/*` 與 WebSocket 不查帳號鎖定（P1）；WebSocket 在登出／到期後仍有權限、關機時 `State` 懸空（P1） | ✅ PR #28 |
| `media/upload-lifecycle` | Seal 在本地儲存收整檔進記憶體、S3 的 1 MiB parts（P1）；`Status` 冷載入不持鎖、sweeper 鎖下不重讀進度（P2）；升級前舊上傳卡配額（P2） | ✅ PR #48（分支名是 `wbf/upload-lifecycle`）。🚫 最後一項（/docs/design/history/review-followups-2026-09-06.md §2.8）**不做**：這個 fork 從未上線，不可能有那種列。⚠️ S3 那半沒有對真的 S3／MinIO 跑過 |

### 2.7 ✅ WS 的 `Login`／`Refresh`／`Logout`（提案 #29，實作 PR #30，2026-09-07 合併）

維護者 2026-09-06 提出：登入該有 WS 專用的 pack 格式，升級帶 Bearer 可以留著。定案：kind `0x10 Session`（§3.3 早就留給登入這一章）下三個 subtype，meta 沿用 Matrix `/login` 的請求體、
登入本體抽成 service 函式讓 HTTP 與 WS 共用；允許不帶 Bearer 升級但只接受 `Hello`／`Ping`／`Login`／`Refresh`，**未登入 30 秒就斷**（從升級起算，不是 idle）；
Logout 後直接關線；同一條連線重複 Login 允許；**登入限速預設開**（每秒 1、突發 10），同一個 token bucket 管 HTTP `/login`／`/refresh` 與 WS。排在 `media/upload-lifecycle` 之前。

### 2.8 ✅ wbf pack 處理管線第一部分：連線即佇列、每 device 連線上限、發送 task、`Event/Batch` 串流（提案 #32，實作 PR #33，2026-09-08 合併）

📎 **這一節寫的「每 device 4 條」已經是歷史**：預設在 §2.14（PR #85）改成 **8**，並加了第二道「每來源位址」的閘門。下面的敘述保留當時的定案原文。

維護者 2026-09-07 的 checklist：protocol 講了封包與協議，沒講「設計」——一個 pack 從連線進到回應出的整條線，上傳、登入與未來每個 HTTP→WS 都走它。
定案：client 多連線分工（server 不知道）；每個 (user, device) 最多 4 條 WS，超過踢新的，匿名不算、HTTP 不算；一條連線依序處理、落地才 Ack；
`Recent` 是 client 拉的視窗（預設 320 條），在 WS 上拆成 `Event/Batch` 串流（meta `{tc, bc, fs, ls, r}`，`tc` 是一窗的條數、`r = 0` 一窗結束），下一窗帶 `before`，HTTP 回 `Unsupported`。
第一部分（§1–§6）已合併；三處跟提案不同（名額在發 token 前拿、一趟收齊一窗、一問一答 handler 保留簽名）在文件裡標 📎。
**第二部分**（§8：/docs/design/history/review-followups-2026-09-06.md §2.2／§2.5，上傳生命週期）✅ **PR #48（2026-09-13 合併）**：Seal 一律串流（本地不再整檔進記憶體、送 S3 的 part 不再違反 5 MiB 下限）、`upload_status` 補鎖、sweeper 在鎖下重讀進度。📎 §2.8（#16～#18 之間的舊格式上傳列）**不做** —— 維護者 2026-09-13 確認這個 fork 從未真實上線，不可能有那種列。client 端要跟的東西：wbf-matrix-client #15。

### 2.9 ✅ WS 訂閱與推送（工作 2 PR #36）――共用核心 PR #42、to-device PR #43（2026-09-12）、Draft Message（工作 3 PR #45）、`id` 型別 byte（提案 PR #46 → 實作 #47，2026-09-13）

維護者 2026-09-08 定方向：先做重點功能，`media/upload-lifecycle` 晚點。三件工作：(1) 一般訊息走 WS——已是 `Event/Send`；(2) 連線訂閱自己的帳號，
在的任何房間的新事件推過來——`Event/Subscribe`／`Unsubscribe`／`Push`，接在 `append_pdu` 提交後，`try_send` 掉了記 `gap` 用 `Recent` 補；
(3) Draft Message 坐在 channel 上——`Draft` 寫一則明文佔位事件當錨、草稿就用錨的 `g_seq` 命名（線上是 header `id` 的 `0x02 ‖ g_seq`）；`Keypoint`（≤ 8 KiB 明文，整個 buffer 換掉）／`Delta`／`Append` 只廣播不進庫，長文字 = Keypoint ＋ Append，沒有 Chunk；`Demand` 向作者要全文；`Abandon` = redact 佔位；收尾是 client 自己 `Abandon` 再送一則正常訊息，server 不做多餘的事；server 零記憶體狀態，每片從錨點讀驗作者。
第二、三版草案作廢。

**工作 2 已合併（PR #36）**：`service/channels`、`Event/Subscribe`／`Unsubscribe`／`Push`、`append_pdu` 與 `state_cache` 兩個 hook。
📎 那個模組 PR #42 之後叫 `service/streams`（共用核心 ＋ 房間政策），要找程式碼看那裡。
⚠️ 提案寫的 registry 是 `user → 連線`，實作定案是 **`connection_id` → 訂閱者**（訂閱者是連線，不是使用者也不是裝置）；channel 是 DB 成員資格的記憶體投影。
client 側的三條契約在 [/docs/design/events/event-push.md](../events/event-push.md) §2.1。
✅ **補窗依 `rooms` 過濾已完成（PR #51）**：本來 `Subscribe{rooms, cg_seq}` 的補窗是**全域**的（`collect_window` 不分房），靠 §2.1 要求 client 不拿非訂閱房的事件推進水位（審查者 rumia R4）—— 而那等於要求 client 不要相信 server 剛剛送給它的東西。
同一支順便給 `Event/Recent` 加了 `rooms`，**一個房間 ＋ `before` 就是那個房間的歷史**（維護者 2026-09-13 問「WS 能不能拿單房歷史」）。

**共用核心已合併（PR #42）**：推送的記帳從「每條連線一份」改成「**每段會話**一份」（`id` 是會話的名字、`seq` 是它裡面的計數，
[/docs/design/wire/wire-format.md](../wire/wire-format.md) §4.1），一條連線因此背得動好幾種訂閱 —— 這是**正常形狀**，不是一種訂閱開一條線。

**to-device 已合併（PR #43）**：`0x16 Device` 的訂閱、推送、`Fetch` 補洞與銷毀的閉環（[/docs/design/keys/to-device.md](../keys/to-device.md)）。
⚠️ 裝置綁定是「**後來的接手**」（維護者 2026-09-12 推翻提案原本的拒絕規則），被接手的那條收到 `Superseded`(1505)。
📎 **取法後來改過（PR #88，2026-09-28）**：`Fetch` **不帶 `cd_seq`**，從佇列最舊的還沒銷毀的一則開始；翻頁是「銷毀這一窗、再叫一次」。client 自己記水位那條路會**永久漏金鑰**，理由與三條路的成因在 [/docs/design/keys/to-device.md](../keys/to-device.md) §2／§3.1.2。

**工作 3 Draft Message ✅ PR #45（2026-09-13 合併）**：照 [/docs/design/events/streaming-messages.md](../events/streaming-messages.md) §3–§8（`Stream` kind、server 零狀態、每片從佔位事件點讀驗作者、`wbf_draft_max_room_members`）。審查期間維護者加了片的 `prev` 指標（每片指向它接在哪一片之後），外部審查另外抓到七條「開著的草稿是一張不會過期的許可證」型的漏洞，全部修掉。
✅ **發送佇列的記憶體界已修（PR #50）**（起於維護者 2026-09-13 問「4 個 client 的記憶體高峰」）：原本 `wbf_ws_send_queue_len` 數的是**包數**（32），而一個 pack 最大 16.07 MiB → **每條連線 514 MiB**、4 裝置 × 4 條 ≈ 9 GiB。現在多一個 **`wbf_ws_send_queue_bytes`（預設 16 MiB）**，額度跟著 pack 排隊、寫完才還；同時把 `wbf_data_max_bytes` 從 16 MiB 降到 **2 MiB**（維護者定），所以一個滿包（meta 64 KiB ＋ data ＋ 32 byte 外框 ＝ 2,166,816 bytes）在預算裡放得下 **7** 個。每條連線的最壞值 ≈ **20 MiB**，4 裝置 × 4 條 ≈ 0.3 GiB。
✅ **同家族的窗已修（PR #53）**：`Event/Recent` 的窗（最多 500 **筆**，每筆只要求小於一個 pack，理論上 ~1 GiB）與 `Device/Fetch`（一整窗先收齊、再一次造完所有 pack，等於整窗兩份）原本都**數筆數、不數 bytes**。現在多一個 **`wbf_window_max_bytes`（預設 8 MiB），先於則數生效**（維護者 2026-09-14 指定），pack 送一個造一個；被截斷的窗在 `Batch` 帶 `more: true`、被截斷的訂閱補窗第一個 `Push` 帶 `gap: true`（[/docs/design/wire/pack-pipeline.md](../wire/pack-pipeline.md) §6.3）。⚠️ client 要跟：判斷「還有沒有更舊的」改看 `more`，不看 `tc < limit`。
📍 另外維護者提過**大塊懶加載**（佇列裡只放指標，寫的時候才讀檔），那個要先寫提案：它會改 `Outgoing` 的語意、要給送出任務發 `Error` 的能力（檔案可能在排隊期間消失）。📎 實測的另一端：空資料庫、沒人連線時閒置 **42 MiB**（6 核）。
🔲 **兩件 PR #51 的 e2e 量到、還沒處理的**（等維護者決定要不要做）：
- **連線死掉之後名額要 ~5 秒才回來**：有推播還排著的連線結束時會先把佇列排空（`DRAIN_TIMEOUT` 5 秒）才還 `wbf_ws_max_connections_per_device` 的名額，實測兩次都是 **5.1 秒**。
  ⚠️ 影響是實際的：手機切網路時舊連線來不及正常關，若它們還有推播沒送出，**新連線可能在這幾秒內被 `TooManyConnections` 拒絕**。可能的方向是「對端已經不在時就不必排空」，要先確認送出任務能不能分辨這件事。
- **`Hello` 的 `features` 沒有列出後來加的 kind**：目前是 `["upload","download","recent","batch","seq","attachments","login","push"]`，**沒有草稿（`0x02 Stream`，#45）也沒有 to-device（`0x16 Device`，#43）**。靠 `features` 偵測能力的 client 會以為這台 server 不支援它們。加字串是相容的增補，但它是線上契約，要維護者點頭（也要跟 client repo 對一下名字）。**→ ✅ 已隨橋的批 3（PR #77）補上**：現在是 `["upload","download","recent","batch","seq","attachments","login","push","stream","device","bridge","org.wbftw.device_versions"]`，一個能力一個字串，一條單元測試逐字釘住。

### 2.10 ✅ 錯誤詞表：`code_id` ＋ `RejectCode` ＋ 連線健康計數器（文件 ✅ PR #37，實作 ✅ PR #38，2026-09-11 合併）

維護者 2026-09-10 指定，起因是 PR #36 審查指出 `parse_meta` 失敗回 `Conflict` 語意不準。三條規則：**code 一律事先定義**（先在表上加一列才能發）、
**每個 code 有序號**（`code_id`，1000 起、家族分段、`0` 永遠不合法、不重用）、**client 不認得的 code 就當「失敗且不知道能不能重試」**（不重試、往上報）。
連帶把「連兩次壞就關線」換成**連線健康計數器**（解不開的框 −1、解得開的 pack 歸零、到 `wbf_ws_corrupt_budget`（8）Close 1002）——📎 舊那條**從來沒被實作過**。
表與規則在 [/docs/design/wire/wire-format.md](../wire/wire-format.md) §2.1／§3.4。⚠️ 歸位（格式錯的請求 `Conflict`／`Corrupt` → `InvalidRequest`）與 `code_id` 是**線上看得見的改動**，client 要跟。

### 2.11 ✅ 常用 Matrix API 走通道（批 1、2、3、4 全部合併，常用的基礎已齊）（[/docs/design/wire/api-bridge.md](../wire/api-bridge.md)，設計 PR #55 已合併；實作分支 `wbf/api-bridge`，號碼總表 [/docs/bridge-specs/index.md](../../bridge-specs/index.md)）

維護者 2026-09-14：account 註冊／登入／登出、session、room、device 這些常用端點改成 WS pack，「看能做多少、多快，慢慢移植」。
提案的核心是**一座通用的橋**而不是一支一支手搬：pack 轉成一個**內部的 HTTP request（不走網路）**丟進 axum 的 `Router`（維護者 2026-09-14 定的形狀）—— 認證、關卡（鎖定、暫停、UIAA）、ruma 解析、route 函式全部是 HTTP 那條路本身，只有一份，WS 不會漏抄，上游檔案也不用動。
分批搬：批 1 一般的已登入端點（37 支，PR #56 已合併）、批 2 註冊與要 UIAA 的 8 支（PR #63 已合併：註冊帶 `inhibit_login` 再送原生 `Login`，停用帳號、改密碼、刪裝置的 UIAA 兩輪）。E2EE 的金鑰端點（21 支）也走這座橋，見 §2.12。
**批 3 ✅ PR #77（2026-09-21 合併，提案 #76）**：房間其餘 8 支（升級、敲門、joined_members、目錄可見性兩支、摘要、階層、mutual_rooms）、關聯與討論串 4 支、過濾器 2 支（`0x12 Sync`）、在線狀態 2 支（`0x15 Receipt`）、capabilities 1 支（`0x1C Misc`），加上**新 kind `0x1D Report`** 的三支檢舉（維護者決定三支放一起，而不是跟著被檢舉的東西分到三個 kind）—— 共 20 支，總表 86 列。⭐ **kind 照 [/docs/design/wire/wire-format.md](../wire/wire-format.md) §3.3 的分配表走**，不是挑一個看起來像的。順便補上 `Hello` 的 `features`（`"stream"`、`"device"`、`"bridge"` —— §2.9 記的那條缺口，**client 要跟**）。同一個端點的舊 URL（`im.nheko.summary`、`uk.half-shot.msc2666`）**不另給 subtype 號**，HTTP 上照舊 —— 維護者 2026-09-20 定的界線：「**bridge 不管內容是什麼，只管怎麼原樣 forward**」。
**批 4 ✅ PR #81（2026-09-21 合併，提案 #80）**：起於回答「常用的做完了沒」—— 拿 `src/api/router.rs` 註冊的 **177 個 client 端點**逐一對橋的 86 列（而不是照這份文件自己的說法），維護者定了「兩塊都做」：**推播與通知 12 支**（新 kind `0x18 Push`）、**目錄與搜尋 4 支**（`0x13` 續號➕新 kind `0x1A Search`），再加**既有領域裡漏掉的 5 支**（房間別名、時間戳跳轉、媒體設定與連結預覽、TURN）—— 共 21 支，總表 **107 列**。四個新 kind（`0x18`、`0x19 Media`、`0x1A Search`、`0x1B Voip`）的號碼本來就在 §3.3 的分配表上，**這一批沒有要挑的 kind**，`pack.rs` 也一行沒改。
🚫 **帳號資料的「刪」不搬**（維護者 2026-09-21 同意）：它只有 unstable 路徑（MSC3391 未進規格），`pick_path` 只收 v3 與較新的穩定版本 —— 所以「能讀能寫不能刪」不是漏搬，是 Matrix 還沒定案。

⭐ **到這裡，常用面沒有洞了**：登入註冊、房間與成員、訊息與歷史、媒體、E2EE、裝置與 to-device、已讀與輸入中、關聯與討論串、推播設定、目錄與搜尋、檢舉 —— 全部在通道上。剩下的是明確不搬的（`/sync`、SSO、舊媒體、`/messages`）與 client 日常用不到的（3pid、OpenID、QR 登入、admin），清單在 [/docs/design/wire/api-bridge.md](../wire/api-bridge.md) §3「不搬」。
🔲 **剩下的一件後續**（審查提的，cirno）：現在的釘名測試守得住「宣告的名字拼錯」，守不住「ruma 有而我沒宣告」（`MediaPreview` 漏了 `ts` 就是這一類）。要結構性消掉，得從 ruma 型別枚舉 query 欄位去反核宣告名單。

### 2.12 ✅ E2EE 全走通道（[/docs/design/keys/e2ee-over-channel.md](../keys/e2ee-over-channel.md)，設計 PR #66；(A) PR #67、(B) PR #68、(C) PR #70）

起因是 client（issue #65）用 `matrix-sdk-crypto` 的 `OlmMachine`、**不靠 `/sync`**：金鑰上傳／查詢／claim／變動／交叉簽章／簽章、發 to-device、金鑰備份 14 支，全部走橋（wire 上沒有新東西）。
唯一的新 pack 是 **`0x16 0x08 CryptoState`**：把**這個裝置自己的金鑰存量**（一次性金鑰還剩幾把、fallback key 用掉沒）推給持有它 to-device 佇列的那條連線。
⚠️ **(B) 做過一次又重做**（維護者 2026-09-17：「matrix server 已經存在正常金鑰分發行為，而且可以讓官方 client work，那我們沒必要動」）：第一版還推「別人的裝置清單變動」並改了 `/sync`、`/keys/changes`，整段拿掉，Matrix 原本的金鑰分發回到上游。別人的裝置變動改由 §2.13 那套負責。

### 2.13 ✅ 加密訊息送出時把關（[/docs/design/keys/room-device-version.md](../keys/room-device-version.md)，提案 PR #72；F1＋F2＋F4 PR #73、F3 PR #74、補件 PR #75）

題目與達標條件在問題書 [/docs/design/keys/e2ee-send-guard-problem.md](../keys/e2ee-send-guard-problem.md)（維護者 2026-09-16 要的）：原本「Bob 的新裝置解不解得開」靠一條推播鏈，掉一環就**靜默**送出別人解不開的訊息，而且沒有人知道。
答案是兩個號碼：每個帳號一個**裝置版本號**（`序號-雜湊`，金鑰一動就前進），每個房間一個**房間版本號**（房間目前狀態裡算得數的成員集合的**雜湊**），`/members` 兩個都帶；有約定的 client 送加密訊息時帶房間版本號，**在房間鎖內比對，對不上回 `1506 RoomDevicesChanged`、訊息不寫入也不扇出**；裝置一變就推 `0x14 0x07 DeviceChanged` 給有約定的連線（加速，不是正確性的來源）。
🚫 **沒有約定的 client 一切照舊**：HTTP 不檢查、沒宣告 `org.wbftw.device_versions` 的連線不檢查，Matrix 的 `/sync`、`/keys/*` 語意沒動。
達成狀態逐條（含維護者改過的決定與接受的缺口）在 /docs/design/keys/e2ee-send-guard-problem.md §9；client 端要做的在 `amaid/wbf-matrix-client#45`。

### 2.14 ✅ WebSocket 連線上限：每 device 4→8，每來源位址 40，以及位址怎麼解析（[/docs/design/wire/pack-pipeline.md](../wire/pack-pipeline.md) §2.1／§2.2，提案 PR #84，實作 PR #85，2026-09-25 合併）

起因是維護者 2026-09-24 要把每 device 的 4 調成 8，順手加一道「每個 IP 最多 40 條」。
⭐ **後者補的是一個看不到的角落**：`(user, device)` 那道閘門**看不到匿名連線**（兩者皆無），所以沒有 token 的人要開幾條就開幾條，只受 30 秒未登入超時擋著。按位址算是唯一擋得到它的那道，因此它在**認證之前**檢查。
四條決定（維護者同日）：新錯誤碼 **`1403 TooManyConnectionsFromAddress`**（不沿用 1402，因為 1402 的處置「關掉一條你自己的」對位址名額是錯的建議 —— 撞到的人可能一條都不是他開的）；IPv6 按 **`/64`** 聚合（家用本來就拿一整個 `/64`，按確切位址算等於沒有上限）；**沒有豁免**；沒設代理 header 時啟動留 warning、不擋啟動。

🚨 **真正的重頭在位址怎麼解析，而那是審查逼出來的，改了兩輪。** 舊的 `ClientIp` 對**每一個** peer 都掃轉發 header、而且優先取 leftmost `X-Forwarded-For` —— 位址因此**預設就是 client 可控的**，這道新閘門對「故意的人」等於不存在（三位審查都指出）。
第一輪改成「沒指名 header 就完全不碰 header」，結果 unix socket 部署塌成一個全站共用的桶（那裡沒有 peer 位址，合成 `127.0.0.1`）——而**登入限速、OIDC 限速、這道連線上限都以位址為 key**，限速又跑在憑證檢查之前，共用的桶誰都抽得乾。
維護者 2026-09-25 的定案是**兩個開關**（`ip_source` → `reverse_proxy_ip_header`，`ip_source_trusted_subnets` 復活成 `localhost_ip`、預設 loopback）：

> 有設 `reverse_proxy_ip_header` 就讀那個 header，**OR** peer 落在 `localhost_ip` 裡就讀 `X-Forwarded-For`（最右邊）；兩條都不成立就只信傳輸層 peer、完全不碰 header。

⚠️ **這段引文的後半在 2026-10-05 被改過**（PR #108）：閘沒動，但閘之內不再只讀 `X-Forwarded-For`，
而是依序試 `X-Forwarded-For`（最右）→ `X-Real-IP` → `X-Client-IP` → `Client-IP`，都沒有才用 peer；
指名了一個就只讀那一個、不走鏈。而「最右邊」原本的實作是「最右邊**解得開的**」，那是 fail open，
同一支修掉。⇒ [/docs/design/wire/client-ip-header-chain.md](../wire/client-ip-header-chain.md)

⚠️ **行為改變，部署要看**：兩項設定**改名**，舊名字留在設定裡**拒絕啟動**（忽略對這兩個設定是 fail open）；`localhost_ip` 的語意跟舊名**相反**（舊的是「這個 peer 跳過安全解析」，新的是「這個 peer 可以指名 client」）。同機代理與 unix socket 因此零設定就是 per-client；⚠️ 但**分開的容器不算 loopback**，那種部署要指名 header。
📎 這一支自己弄壞過一個測試：預設 4→8 之後 e2e13 `[2.7]` 靠預設值撞上限，期望被拒的 login 其實成功了，而那支從改預設之後沒重跑過 —— 現在數字寫死在該測試自己的 config 裡。

### 2.15 🔲 外部審查 2026-09-29 的修補（八條 🔴 全部合併，兩條 🟡 也是；剩最後一條 🟡 等維護者）

維護者 2026-09-29 拿來一份對 `main`（`d0f60ee`）的外部 code review：**八條 🔴 我逐條回原始碼驗，認七條、一條描述要修正**，⭐ 其中四條踩在我自己寫的程式上。維護者定的處理方式是**照嚴重度切成幾支**，不是一支全包。

| # | 是什麼 | 狀態 |
|---|---|---|
| 1 | `timeline/seq.rs` 的 `put_raw` 撞 `ser.rs` 的頂層 `debug_assert` —— **debug build 在全新資料庫一開機就 panic** | ✅ PR #92 |
| 2 | `Holder::Avatar` 只用 `localpart()`，查一次遠端 profile 就刪掉本地同名帳號的頭像 | ✅ PR #93 |
| 5 | 房間版本號取最大值，re-invite 會倒退 → 金鑰發給已離開的人 | ✅ PR #94 |
| 4 | to-device **單則沒有上限** → 一則 20 MiB 讓受害裝置的佇列永久卡死 | ✅ PR #99 —— 存進佇列前就擋、回 413（維護者 2026-09-29 定）|
| 6 | 橋的 `fill_path` 沒擋 `.` / `..`：`session_id: "."` 讓 `/room_keys/keys/{id}` 變成 `/room_keys/keys`（刪一個 session 變成刪整個備份）| ✅ PR #100 —— 三層防線：拒 `.`／`..`、拒 `\t\n\r`（它們被**丟掉**不是被編碼，會繞過前者）、執行期比對段數 |
| 7 | `service/connections.rs` 的 `JoinSet` 只在 `close_and_join()` 回收 → 每條歷來連線留一筆到程序結束 | ✅ PR #101 —— 回收放在 `spawn` 與**每個 task 的最後一步**，正常結束的界限 ≤ 1 筆（panic 的要等下一條連線）。⭐ 真正難查的後果不是記憶體，是關機那行 log 印的 `set.len()` 把死掉的也算進去。⚠️ 審查又抓到一條：第一版用 `Arc` 讓 task 伸回來，那是**參照環**，並且拿掉了 `JoinSet` 掉落即 abort 那道機械層防線（改成 `Weak`）|
| 8 | `wbf/ws.rs` 的 `Ping(_) \| Pong(_) => continue` 在 revalidate **之前** | ✅ 前半：PR #103（已合併）—— ⭐ 一個死掉的 session 不准送的不是「pack」，是**任何 frame**；閘門移到「這是什麼 frame」之前，只有 Close 與傳輸錯誤比它更前面（[/docs/design/wire/pack-pipeline.md](../wire/pack-pipeline.md) §3.1）。⚠️ 原本控制框照樣把 `wbf_ws_idle_timeout` 歸零，所以失效的 session 只要持續 ping 就無限期開著。<br>⚠️ **行為改變**：同一支把 `wbf_ws_idle_timeout` 預設 **300 → 60 秒**（維護者 2026-10-01 定）—— Ping 是 client 驅動的，所以一個什麼都不送的 client 的洩漏窗口就是這個值，而那是「遠端登出一個被偷的裝置」最壞要等多久。🚨 **client 必須比這個間隔更頻繁地送東西**。<br>✅ **後半：PR #105**（設計在 [/docs/design/wire/session-teardown.md](../wire/session-teardown.md)，PR #104 已合併）—— `remove_device` 一處掛鉤、`end_device_sessions` 只「叫」連線走跟關機同一個出口、停推送與關 socket 是兩道。🚨 **變異驗證把洞印出來**：拿掉掛鉤後 e2e11 `[5.3]` 的 `leaked=` 就是推給一條 token 已不存在的連線的事件。維護者 2026-10-02 定了五件：全部掛進 `remove_device`（它是 20 幾個呼叫點的唯一漏斗）、拆訂閱＋**關連線**、接收迴圈要有**外部取消訊號**（惡意 client 不理 Close，而 socket 只有接收迴圈放得掉）、`users` → `connections` 這條方向可以、🚫 **鎖帳號不另走一條**（`locked_check` 在 `revalidate` 裡，下一個 frame 就關 —— 嚴格講不是破口，代價是最壞一個 idle timeout）|
| 3 | `timeline/purge.rs` 的 `release_range` 無條件放掉整段，而迴圈接著**保留** state 與本地事件 → **釋放的集合 ≠ 刪除的集合** | ✅ **PR #107**（設計在 [/docs/design/media/purge-release-set.md](../media/purge-release-set.md)，PR #106 已合併）—— **A 語意**：只有真的被刪的事件才在**同一個 txn 裡**釋放它的持有者 ⇒ 兩個集合由構造相等。🚨 原本最具體的後果是**清一次歷史就把房間頭像的圖刪掉**（`m.room.avatar` 是 state 事件、永遠保留）。📎 順便修掉：backfilled 持有者的 `g_seq` 是負數、低於任何正的 `until` ⇒ 原本每次清歷史都放掉整個 backfill 歷史的持有者。<br>➕ 同一支修 §9：**每房成員頭像**（`m.room.member` 的 `avatar_url`）從來不是持有者 ⇒ **上傳滿 7 天就被掃掉，不需要任何人動手**；新增 `Holder::RoomAvatar { room, user }`（鍵是狀態不是事件，所以一次 swap、沒有順序可搞錯）|

🚨 **#1 順帶暴露一件比它本身更重要的事**：我的「全套測試」指令 `--workspace --exclude tuwunel` 把 `src/main/tests` 整組排除，而那個 bug 又只在 debug build 發作 —— **唯一看得到它的那組測試，正好是唯一沒跑的那組**。兩個盲點互相遮蔽，所以「全套綠」被我當成事實報出去很多次。兩套測試怎麼跑寫在 [/docs/design/build/windows-build.md](../build/windows-build.md)。

📎 值得做的 🟡：

| 是什麼 | 狀態 |
|---|---|
| `client_ip.rs` 的 `rightmost_x_forwarded_for` 取的是「最右邊**解得開的**」（壞的方向是 fail open）| ✅ **PR #108** —— 同一支加了本機 peer 的寫死 header 鏈（[/docs/design/wire/client-ip-header-chain.md](../wire/client-ip-header-chain.md)）|
| bridge router 缺 `CatchPanicLayer` | ✅ **PR #109**（機制在 [/docs/design/wire/api-bridge.md](../wire/api-bridge.md) §2.1）|
| `m.room.member` 的 `avatar_url` 不算持有者 | ✅ **PR #107**（§2.15 第 3 列的 ➕ 那半）|
| 🚫 **WS handler 自己的** panic —— 不經過任何 HTTP router，所以 `CatchPanicLayer` 救不到（服務用 router 的外層 layer 同理）| 🔲 **未做**。維護者 2026-10-06：「那個另外處理，先小的完成再說吧」。要包的是 **task** 不是一層 middleware，而且要先決定 panic 之後連線是關掉還是回一則 `Error` 繼續 |


### 2.16 ✅ 邀請走自己的訂閱線（[/docs/design/events/invites-on-the-wire.md](../events/invites-on-the-wire.md)，issue #111，實作 PR #113，2026-10-10 合併）

wbf 帳號**收不到也查不到邀請**：`Event/Push` 只推已加入的房、橋的 `JoinedRooms` 只列已加入的、
自己去問房名是 403。⭐ 新 kind **`0x05 Invite`**，形狀**同構於 `0x16 Device`** 而不是 `Event` ——
分界是**水位語意**：訊息補一段就停（`more` 可以一直是 true），而邀請**必須補到齊**（`r == 0`）。

🚨 **這一支在審查之後整個重做過，而那是它最值得留的部分**：第一版的前提「邀請沒有水位」是錯的 ——
邀請的成員事件有 `PduCount`，跟 `g_seq` 同一個號碼空間，上游 `/sync` 的 `collect_invited_rooms`
就是拿它過濾的。前提錯了之後長出來的一串補丁全部作廢。📕 教訓記在 CHANGELOG 那一列。

⚠️ **行為與限制**：聯邦邀請的縮減狀態現在會**修剪**（只留建議的 type、丟單則 > 65536、上限 16 格）；
🚫 **房名／頭像仍是對方的說法，而且修不掉** —— 縮減狀態不是 PDU，而且就算是也驗不動（驗授權要
房間狀態，而邀請的定義就是還沒加入，那是循環）。⇒ client 的義務見那份文件 §8 ⑥。

⏳ **接著的兩支，設計都已經定案**：

| | 文件 | 規模 |
|---|---|---|
| 🔲 邀請的金鑰範圍 | [/docs/design/keys/invite-key-scope.md](../keys/invite-key-scope.md) | ~550 行。被邀請者算不算進房間版本號／裝置清單，看 `history_visibility`。🚨 §3 的 ③（`announce_device_change` 走 `rooms_joined`，不含只被邀請的房）**漏了就靜默失效** |
| ✅ 傳統 `/upload` 的記憶體預算（issue #110）| [/docs/design/media/legacy-upload-concurrency.md](../media/legacy-upload-concurrency.md) | 已完成，見 §2.17（PR #119 ＋ #120） |

📎 合併後另開的兩張 issue：**#116**（管理員清房時邀請靜靜消失 —— 五種「邀請結束」裡唯一沒有事件、
沒有 count 的那種）、**#117**（聯邦邀請傳給 `update_membership` 的是空的 member 內容）。
📎 client 端的同步 issue：`amaid/wbf-matrix-client` **#77**（六條義務、`state` 可不可信，
以及一直沒通知到的「房間版本號不再單調」）。

### 2.17 ✅ 傳統 `/upload` 的記憶體預算，以及「預約要在認證之後」（[/docs/design/media/legacy-upload-concurrency.md](../media/legacy-upload-concurrency.md)，issue #110，實作 PR #119（2026-10-15）＋ 修補 PR #120（2026-11-03））

傳統 Matrix 的上傳**一個請求送完整個檔**，server 把整個 body 收進記憶體，而**同時幾個請求在收原本沒有上限**
（最壞 ≈ 同時上傳人數 × `max_request_size`）。⭐ 封法是一個全站的 **byte 預算**
（`matrix_upload_memory_budget`，預設 1 GiB）：permit ＝ byte，不用固定並行數、也不量 process RAM ——
封的是「我們自己答應要握住多少位元組」。歸還**只有一條路**，`Reservation` 的 `Drop` ⇒ 斷線、逾時、
解析失敗、handler 提早返回都會還。

🚨 **而 #119 自己造了一個洞，由外部審查抓到（2026-11-02）：預約發生在認證之前。**
匿名宣告 24 MiB（或什麼都不宣告 —— 那會直接預約上限）、每 70 秒送 1 byte，**43 條連線就讓全站傳不了檔**。
⚠️ 文件原本寫著「最多佔住 75 秒」與「沒有變糟」，**兩句都是錯的**：`client_receive_timeout` 是
tower-http 的 `TimeoutBody`，**收到一個框就重新計時**，它是框間的閒置逾時；總時限是
`client_request_timeout`（240 秒）而且斷線重連就重新開始。
⇒ #120 把 whole-file upload 那兩個端點改成 **讀 head → 認證 → 預約 → 讀 body**，其餘端點照舊
（UIAA 的憑據在 body 裡）。🚨 **那個前提由型別成立**：`Head` 沒有 body 欄位，而認證路徑收的就是它 ⇒
以後想在認證裡讀 body **編不過**。

⚠️ **行為與限制**：
- 上傳在預算滿時**會被拒絕**（429 ＋ `retry_after_ms`）；單一請求大於整個預算回 413（重試也沒用）。
- **宣告就超過 `max_request_size` 的，不預約、不讀，當場 413。**
- 非上傳的 client 端點套 `max_json_body_size`（2 MiB）⇒ **舊 client 的大批 `/keys/upload`、
  `/room_keys/keys`、`/sendToDevice` 可能開始撞 413**，要觀察日誌。
- 🔴 **剩下的洞**：**一個帳號仍然可以佔滿全站預算**（43 條慢連線現在要一個 token，但一個就夠）、
  240 秒可以重連、沒有最低傳輸速率判準。

⏳ **下一支建議 per-user 上限，不用 per-address**：user 來自 token，**不需要相信任何 header**；
per-address 的強度等於 `client_ip` 的可信度（見 [/docs/design/wire/pack-pipeline.md](../wire/pack-pipeline.md) §2.2）。

### 2.18 ✅ 媒體被刪得太早：釋放只釋放，刪除只在掃描裡（[/docs/design/media/premature-deletion.md](../media/premature-deletion.md) §2，外部審查的媒體第三條，實作 PR #122，2026-11-08 合併）

洞的形狀：刪不刪的判準 `is_removable` 有三個條件（本站、`mxc_managed` 有列、沒有持有者），
**保護期不在裡面** —— 它只寫在掃描的候選過濾裡。而收集器在**任何**持有者被拿掉時當場問它
⇒ 任何人兩個 `PUT /profile/{uid}/avatar_url`（設成受害者的 mxc、再改掉），就把別人剛上傳的
檔案從「保護期內」搬進「剛被釋放」那一類，**幾秒內刪掉**。

⭐ **修法（維護者 2026-11-07）：釋放持有者只釋放，刪除只在掃描裡，保護期進 `is_removable`。**
收集器整個退場，門檻由 `get_grace_cutoff_millis()` 一處算。
⇒ 不可逆的動作從**六七條最容易寫錯的釋放路**上拔下來了；那些路反覆寫錯的歷史記在
[/docs/design/media/media-holders.md](../media/media-holders.md) §1。

⚠️ **行為與限制**：
- **刪除慢最多一個掃描間隔**（`media_gc_sweep_interval`，預設 3600 秒）；保護期內被釋放的要等保護期過完。
- 🚨 **掃描是唯一的刪除者** ⇒ 它沒跑就完全不刪。所以它每次都留一行 log，而且第一次 tick 是
  **啟動後一分鐘**而不是一個完整間隔（否則重啟比間隔頻繁的站**永遠不刪**，審查抓到）。
- 🔴 **`save_unredacted_events = false` 的站**：redact 之後 bytes 要等保護期（從上傳算、至少 7 天）
  才消失 ⇒ 那段時間內拿得到 mxc 的人還下載得到。**急件用 `!admin media delete <mxc>`**（不受保護期管）。

⏳ **洞 B 不在這一支**：引用讀取器只看四個固定位置（巢狀、陣列看不見）。維護者 2026-11-08 定
**解法在「宣告才算」的約定**那一端，不是 server 去猜 content 的形狀 ⇒ 轉成 **issue #124** 追蹤，
不是必修。

### 2.19 ✅ access token 與 refresh token 是兩種憑證（[/docs/design/accounts/session-tokens.md](../accounts/session-tokens.md)，外部審查 S1＋S4，實作 PR #126，2026-11-18 合併）

🚨 **`[BREAKING]`**，兩件事：

1. **refresh token 不再能當 access token 用**（S1）。根因是「這個字串是不是一把 access token」由
   **它在哪張表**回答，而 refresh token 寫在 access 那張 ⇒ 它可以直接當 Bearer 用（實跑：`whoami`
   200、`PUT account_data` 200）。⭐ 而洞**不是**「它太長命」—— 永不過期對 refresh token 是對的
   （單一用途 ＋ 每次輪替 ＋ 重放看得見）；洞在於當 Bearer 用時那三個前提一個都不成立，於是整套
   重放偵測**永遠不會亮**。⇒ 新 map `refresh_userdeviceid`，認證只讀 access 那張 ＋ 前綴拒絕當第二道。
2. **登入既有 `device_id` 會收掉該裝置先前的 access ＋ refresh token**（S4，維護者 2026-11-09 選
   規格的強版本）。收斂在 `start_session`，所以每一條登入路都經過 —— 包括 OIDC 的授權碼核發
   （第一版漏了它，而它留下的舊 token 可能**永不過期**）。並發用 per-`(user, device)` 的 session 鎖。

📎 **這兩條在 upstream 上都存在**（§1.2 逐行對照，含 upstream 刻意加的「一裝置多把 token」），
所以這支是本 fork **主動偏離**；維護者 2026-11-09 決定**暫不送回上游** ⇒ 以後 merge upstream 碰到
`users/device.rs` 要照那一節讀。

⚠️ **行為與限制**：
- **重新登入會踢掉同一個 `device_id` 的上一個持有者**（它要重新登入）。本專案的 client 不受影響。
- 舊連線**不是立刻**斷：`revalidate` 在下一個 frame 收掉，上限 `wbf_ws_idle_timeout`
  （[/docs/design/wire/session-teardown.md](../wire/session-teardown.md) §3 的第二個例外）。
- 被撤銷的 refresh token 回 **403 `M_FORBIDDEN`**（維護者 2026-11-09：維持現狀）。
- 🔴 **已知殘餘**：撤銷側（`/logout`、admin 刪裝置、RFC7009）**不在鎖內** ⇒ logout 撞 login 可能
  留下一把認證得了的 token 而裝置 metadata 已刪（§3.8b；🚨 直接在 `remove_device` 上鎖會自鎖死）。
  OAuth 端點自己的接線（參數進、回應形狀出）**讀過未測**。

🚨 **修審查意見時另外翻出一條**：OIDC 的 refresh grant 自己抄了一份 refresh 規則，而那份
**從來沒問 `locked_check`** ⇒ 被鎖定的帳號可以透過 OAuth 換到新的 access token。⭐ 四份審查都沒
抓到它，因為它們看的是鎖；⇒ 刪掉複製品改呼叫 `refresh_session`（§3.8）。


### 2.20 ✅ `Event/Seek`：從一個錨點往一個方向讀一扇窗（[/docs/design/events/seek-window.md](../events/seek-window.md)，issue #64，設計 PR #128、實作 PR #129，2026-12-01 合併）

**缺的能力不是過濾，是「窗從哪一端開始填」。** `Recent` 的 `cg_seq` 本來就是「只要比它新」的
過濾器，但它的窗一律從**最新那端**往回填；而 `g_seq` 是**全域**號碼（房裡下一則可能是 51、也可能
是 5000），⇒ client **算不出**「這個位置之後第 20 則」的號碼，拿 `Recent` 兜不出往新的窗。
底層的正向迭代器（`timeline::pdus`）本來就在，`Recent` 用的是它的反向版。

形狀由維護者 2026-11-18 定（第一版提案「在 `Recent` 加一個 `after` 欄位」被否決，理由是**回應順序
會變成取決於 client 填了哪個欄位**）：

| | |
|---|---|
| `room_id` | 🔴 必填，**剛好一個房**；不在那個房 → `Forbidden` |
| 錨點 | 🔴 `event_id` 與 `g_seq` **剛好給一個**；都給／都不給 → `InvalidRequest`（都給時**不挑優先**：那會讓答案取決於 server 先讀哪個欄位）|
| `direction` | 🔴 必填，`newer` ／ `older`，**故意沒有預設值** |
| `limit` | 預設 **20**（`wbf_seek_default_limit`；320 是「批量抓全域聊天室」的數字，那是 `Recent` 的事），上限沿用 `wbf_recent_max_limit` |

🔴 **窗含錨點那則，兩個方向都含**（維護者指定）：跳過去而畫面上沒有那一則，client 還得再發一次把它
補回來，而那正是這支要省掉的來回。
⭐ **掃描只有一份**：`collect_window` 多一個 `WindowSpec { fill, from, stop_at, limit }`，`Recent`
兩個呼叫端固定 `Fill::Older`、語意零回歸。錨點翻不到**一律 `NotFound`**（不存在／outlier／別房／
看不到 —— 故意不分，否則任何人都能拿一個 event id 去問，從回答的差別推出「有這麼一則」），而且
**先驗房、後驗錨點**，否則「那個房裡有這則」會洩漏給不在房裡的人。

🚨 **實作推翻了設計文件 §7 原本寫的一件事**（原文留著對照）：`pdus`／`pdus_rev` 的游標是**不含**的
（`pdu_count_to_id` 裡 `count.saturating_inc(dir)`，註解寫著 `// +1 so we don't send the base
event`）⇒「窗含錨點」要自己做：`scan_start_including` 把游標往**反方向**退一格，而那條單元測試就是
在釘它。📎 連帶確認 `Recent` 的 `before` 是不含的 ⇒ 重疊只有 `Seek` 有，而那是刻意的。

⚠️ **行為與限制**：
- **續接會重疊一則**：下一窗帶 `g_seq = ls`，而窗含錨點 ⇒ 上一窗的最後一則是下一窗的第一則。
  client 本來就要按 `g_seq` 去重（`Subscribe`／`Push` 也會撞到同一則），而那則同時是**續接檢查**。
- **`more = false` 在兩個方向意思不一樣**：`older` 碰到的是本站副本的開頭（靜止），`newer` 是
  「問的那一刻追到最新了」，之後的事件由 `Subscribe`／`Push` 送達。
- `Hello` 多宣告 `"seek"` 與 `seek_default_limit`（**client 讀它**，禁止把 20 寫死）。
- 🔲 **`/docs/design/wire/wbf-vectors.json` 的 `seek_*` 向量還沒寫** —— 等 client 要接的時候補。
- 🔲 **中心窗**（一次回「往舊 N ＋ 錨點 ＋ 往新 M」）不在這支：`0x03 Batch` 只有一組
  `fs`／`ls`／`more`，而它被三個 subtype 共用。📎 兩邊都含錨點 ⇒ 發兩次請求拼起來不缺中間那則。
- 🔲 **outlier 那條 `NotFound` 沒有測試**（e2e 上不好造），靠 `get_pdu_id` 只讀 `eventid_pduid`
  而 outlier 在 `eventid_outlierpdu` 的結構保證。

📕 **三輪審查（最後四個 APPROVED）抓到五條，兩條是「我寫下的教訓自己沒執行」**：
① 缺 `limit` 時 `default` 不夾 `max`（修在**併成一份**的 `count_field` —— 原本兩份逐 byte 相同，
而這支自己在兩個地方寫著「複製品會漂移」）；② `Hello` 宣告的預設沒跟著夾（而那個症狀是我自己寫在
`count_field` 的註解裡的）；③ `Batch` 的 data 順序兩份規範把 `fs ≥ ls` 寫成**不變量** ⇒ 照它寫驗證
的 client 會拒絕合法的 `newer` 回應；④ `Seek` 漏在 §2.2 的 `id` 型別表與 §4.1 的會話清單；
⑤ **`Head::cmp` 的 `Newer` 分支沒有任何東西在驗**（單一房 ⇒ heap 裡最多一個元素，拿掉 `.reverse()`
全套綠）—— 跟我前一輪才替 `is_before_stop` 補測試的理由一模一樣。
⭐ 而**變異驗證自己也抓到一條**：把錨點的**可見性**檢查整段拿掉，67 條全綠 ⇒ 那條路徑原本沒有任何
東西在驗，為它補了 `[1.10q]`（一次驗三件，因為只驗 `NotFound` 的話，任何「把錨點全拒掉」的 bug
也會讓它綠）。

## 3. 候選（要不要做，由維護者決定）

| 項目 | 一句話 | 前提 / 觸發條件 |
|---|---|---|
| 📄 **預設不說自己的版本** | 詳細版本（**帶 git commit**）現在有**六處**對外說，其中三處**不用認證** —— 等於指出「這台跑哪個 commit」，對著公開 repo 就查得出它還沒修哪些洞。新設定 `publish_server_version`（預設 `false`）。🚫 實作名與 `features` 不藏（功能協商要用）。提案：[/docs/design/wire/hide-server-version.md](../wire/hide-server-version.md) | 維護者 2026-10-01 提；⏳ 提案裡有四件要他決定（設定名、User-Agent 要不要一起藏、`/_tuwunel/server_version` 要不要加認證、`compiler` 是否跟著藏）|
| 💭 歷史保留政策 | 事件超過 N 天自動 purge（config ＋ 每房間覆寫 ＋ 一個 worker 呼叫既有的 `purge_history`），原文備份跟著同一期限走 | 維護者 2026-09-03 的看法是**事件一直長是自然的，不必加**。列在這裡是因為若哪天要「算得出來的容量」變成「有上限的容量」，這是唯一的開關 |
| 💭 遠端媒體快取 TTL | 別台伺服器的媒體被抓來快取後沒有過期時間，收集器也不碰它 | **只有打開聯邦才會發生**（`allow_federation = false` 時連出去的請求在 `federation/execute.rs` 就被擋）。開聯邦之前必做 |
| 💭 RocksDB 空間回收 | 刪除只寫 tombstone 記錄，空間靠 compaction；大量清理後可能要手動 compaction 或調 periodic compaction | 第一次大量刪房或 purge 之後量一次（`migrate-references` 已拔掉） |
| 💭 Services 級的測試夾具 | 「可刪」決策（本地 ∧ 有 `mxc_managed` ∧ 無持有者）、purge 與備份到期的冪等，目前只有 e2e 涵蓋（雙扣本身已被集合語意消掉） | 需要能在測試裡建起 Services 的夾具；有了夾具很多「靠讀碼確認」的東西都能變測試 |
| ✅ admin 指令顯示「誰持有」 | `!admin media refcount <mxc>` 從 #24 起印持有者清單與是否受管 | 持有者集合天然有這個答案，不用另做 |

## 4. 大的未定（/docs/design/overview/why-not-matrix-and-core-design.md §7）

這些不是功能，是會改變後面每一步形狀的決定。**還沒定，也不急著定**，但每次要開一個新的大項目前先看一眼它們有沒有變成擋路的。

1. **不聯邦的話，事件層還需不需要 DAG？** 沒有遠端分叉，房間可以退化成單調遞增的日誌，刪除與容量都簡單得多；代價是放棄可驗證歷史與未來接聯邦。
   **媒體層不等它**；同步語意（核心設計 Phase 1）等它。
2. ~~**塊大小**：1 MiB 或 4 MiB，拿實際網路與記憶體去量。擋 2.1。~~ ✅ **已定**：一個 pack 的 data 上限 2 MiB（`wbf_data_max_bytes` = 2 MiB + 4096、`media_chunk_size_max` = 2 MiB），維護者 2026-09-13 在 PR #50 定的；理由是記憶體界（發送佇列以 bytes 計），不是網路量測。
3. **串流文字在 E2EE 下的金鑰安排**。擋 2.3 在加密房間的部分，不擋明文房間。
4. **客戶端策略**：自己從 SDK 寫小的，還是站在現成的上。核心設計 Phase 2，最後才做。

## 5. 明確不做

- 🚫 **server 端內容過濾／轉檔**：E2EE 下只看得到密文，做不到（/docs/design/overview/why-not-matrix-and-core-design.md §5.4、§5.5）。
- 🚫 **與 Matrix 規格相容**：一旦要相容，每個改進都得走 MSC 流程。
- 🚫 **fork 成熟客戶端**：拿到的是 UI 的掌控權，不是系統的（核心設計 Phase 2）。
- 🚫 **改 crate 名、binary 名、設定路徑**：跟上游每次 merge 都衝突，永久的（[/docs/design/overview/fork-overview.md](fork-overview.md)）。
- 🚫 **刪除的寬限期**：維護者要立刻生效；「刪錯能救」的答案是重新上傳。

## 6. 每一項怎麼進來

不論大小，一樣的四步（[/docs/design/overview/fork-overview.md](fork-overview.md)）：`/docs/design/` 寫提案 → 維護者同意 → 開分支 → PR 進 `main`。
feat、重大 fix、refactor 合併後在 [`CHANGELOG-fork.md`](../../../CHANGELOG-fork.md) 兩張表各留一列，並回來改這裡的狀態標記。
