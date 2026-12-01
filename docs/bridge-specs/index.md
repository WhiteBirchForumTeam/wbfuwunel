# 橋的規格：搬上通道的 Matrix 端點總表

> **這份文件回答：哪些 Matrix 端點已經（或這一批要）走橋、每個的 kind／subtype 是幾號、送出去的 pack 前幾個 byte 長什麼樣、對到哪個端點、要帶哪些變數。**
> 設計與規則在 [/docs/design/wire/api-bridge.md](../design/wire/api-bridge.md)（下稱「橋的設計」），這裡只放**分配結果**。
> ⭐ **這張表是走橋的 subtype 號的唯一權威**：[/docs/design/wire/wire-format.md](../design/wire/wire-format.md) §3.2 只列原生的 subtype，走橋的一律指到這裡 —— 兩份表遲早漂移。
> 每個 kind 的完整範例（請求與回應的 meta、data、錯誤）在同一個目錄的 `KIND.md`，隨搬的那一批一起寫：[0x10-session.md](0x10-session.md)、[0x11-account.md](0x11-account.md)、[0x12-sync.md](0x12-sync.md)、[0x13-room.md](0x13-room.md)、[0x14-event.md](0x14-event.md)、[0x15-receipt.md](0x15-receipt.md)、[0x16-device.md](0x16-device.md)、[0x17-keys.md](0x17-keys.md)、[0x18-push.md](0x18-push.md)、[0x19-media.md](0x19-media.md)、[0x1A-search.md](0x1A-search.md)、[0x1B-voip.md](0x1B-voip.md)、[0x1C-misc.md](0x1C-misc.md)、[0x1D-report.md](0x1D-report.md)。
> 狀態：批 1 的 37 支、批 2 的 8 支（註冊、UIAA）、E2EE (A) 的 7 支（金鑰、發 to-device，[/docs/design/keys/e2ee-over-channel.md](../design/keys/e2ee-over-channel.md) §2）、E2EE (C) 的 14 支（金鑰備份，同文件 §4）、批 3 的 20 支（房間其餘、關聯與討論串、在線狀態／過濾器／capabilities、檢舉）與批 4 的 21 支（推播、目錄與搜尋、媒體設定與連結預覽、TURN、房間別名、時間戳跳轉）**已實作**：server 的表（`src/api/client/wbf/bridge.rs` 的 `BRIDGED_ENDPOINTS`）逐列跟這份總表比對（單元測試 `the_specs_index_and_this_table_list_the_same_endpoints`，對不上就紅）；每支都在 e2e13（批 1 情境 1、批 2 情境 2、E2EE (A) 情境 3、E2EE (C) 情境 4、批 3 情境 5、批 4 情境 6）跟原本的 HTTP 端點比對過結果。

## 1. 一個走橋的 pack 怎麼讀

### 1.1 請求

```
offset  bytes              意思
0       01                 version 1
1       KK                 kind（下表）
2       SS                 subtype（下表）
3       10                 flags：bit4 IS_BRIDGED（/docs/design/wire/api-bridge.md §2.3）。其他旗標照 /docs/design/wire/wire-format.md §2 自由組合，例如要 Ack 就是 12
4       00 00 00 00 00 00 00 00   id：型別 0x00（無）—— 一個請求一個回應，不開會話
12      xx xx xx xx        seq：client 自己的請求號，回應抄回來，用來對表（/docs/design/wire/wire-format.md §4 無序類）
16…     meta               JSON 物件：模板的變數（§1.3）
…       data               HTTP body 的原樣 bytes；沒有 body 的端點（GET、大部分 DELETE）data 長度 0
```

所以**前 4 個 byte 就決定了這是哪個操作**：`01 KK SS 10`。

### 1.2 回應

| 結果 | 前 4 byte | meta | data |
|---|---|---|---|
| 成功（HTTP 2xx） | `01 01 02 14`（`Control/Ack`，flags ＝ `IS_RESPONSE` ＋ `IS_BRIDGED`） | `{"status": 200, "headers": {"content-type": "application/json"}}` —— 只有表上宣告要轉的 header（/docs/design/wire/api-bridge.md §2.2） | Matrix 回應的 body，原樣 bytes |
| 失敗 | `01 01 03 14`（`Control/Error`，同樣帶 `IS_BRIDGED`） | `{"code_id", "code", "message", "status"}`，Matrix body 裡有的話再帶 `errcode`、`retry_after_ms`、`soft_logout`（/docs/design/wire/api-bridge.md §2.4；規則跟原生的錯誤共用，/docs/design/wire/wire-format.md §3.4）。`message` 是 body 的 `error`，最多 1024 bytes，超過就在字元邊界截斷並以 `…` 結尾 —— 完整的文字在 data | Matrix 錯誤回應的 body，原樣 bytes（見 §4 待確認 1） |

`id`、`seq` 抄請求。

⚠️ **有一種拒絕比橋還早**：WebSocket 在**每個 frame 之前**（控制框也算；只有 Close 與傳輸錯誤比它更前面，見 [/docs/design/wire/pack-pipeline.md](../design/wire/pack-pipeline.md) §3.1）、也在**解碼之前**先問 session 還算不算數（登出、裝置被撤、token 過期、帳號被鎖，`ws.rs` 的 `revalidate`）。不算數就回通道自己的 `Error`（`01 01 03 04`：**沒有** `IS_BRIDGED`，因為那時 pack 還沒解；data 是空的）然後**關連線**。meta 一樣帶 Matrix 的欄位，例：`{"code":"Unauthorized","code_id":1301,"errcode":"M_USER_LOCKED","message":"M_USER_LOCKED: This account has been locked.","soft_logout":true,"status":401}`（向量 `error_session_locked`）。這條不分走不走橋，e2e13 [1.27] 驗過；欄位規則見 [/docs/design/wire/wire-format.md §3.4](../design/wire/wire-format.md)。

### 1.3 meta 的變數

- **變數名＝ ruma 路徑模板裡的名字**（`room_id`、`user_id`、`event_type`…），不另取一套（/docs/design/wire/api-bridge.md §2.2）。下表「變數」欄照抄。
- 🚨 **路徑變數的值不能是 `.` 或 `..`** —— 橋回 `InvalidRequest`（1201）。那兩個不會被當字面字串搬，URL 會把它們解掉、**那一段整個消失**，請求就落到另一個端點上（`session_id` 是 `.` 會把「刪一個 session」變成「刪整個備份」）。
- 🚨 **值裡也不能有 tab、換行、歸位（`\t` `\n` `\r`）** —— 同樣回 `InvalidRequest`（1201）。那三個**不是被編碼，是被丟掉**，所以 `".\n"` 繞過上面那條檢查（URL 先丟掉換行、再解那個 `.`），而 `"a\tb"` 會**靜默變成 `"ab"`**，你的 session_id／state_key 就對不上了。⚠️ 這比 HTTP 嚴（走 HTTP 時 `%0A` 活得下來），取捨的理由在 /docs/design/wire/api-bridge.md §2.2。
- 📎 另外還有一道：填完之後 server 會比對**段數**跟模板一不一樣，不一樣就拒。正常的值碰不到它。
  📎 其餘的值照搬：`/` 會被編碼成 `%2F`（不會變兩段，megolm 的 session id 是 base64），**空字串是合法值**（`state_key` 的 `""`），`%`／`?`／`#`／空白都會編碼（空白是 `%20`）。詳見 /docs/design/wire/api-bridge.md §2.2。
- **path 變數**：必須是字串；server 會 percent-encode。缺了、或不是字串 → `InvalidRequest`。
  ⚠️ **空字串是合法的值**，不是「缺了」：`state_key` 最常是 `""`（`m.room.topic`、`m.room.name` 都是）。`{"state_key": ""}` 會組成 `/state/m.room.topic/`，server 本來就註冊了這個結尾有斜線的路徑。**沒給 `state_key` 才是缺**。
- **query 變數**：可以是字串、數字、布林，或它們的陣列（陣列會變成重複的參數，例如 `via`）。**沒給就整個省掉**，不送空值。
- **meta 出現下表沒列的變數 → `InvalidRequest`**，不默默忽略。
- 沒有任何變數的端點，meta 可以是空的（長度 0）或 `{}`。

### 1.4 subtype 號怎麼分

- **每個 kind 裡，`0x01`–`0x1F` 給原生的 pack，`0x20`–`0x9F` 給走橋的，`0xA0` 以上保留。** 現在所有原生的 subtype 都在 `0x1F` 以下（最大的是 `Stream/Demand` 的 `0x10`），所以同一個 kind 裡兩邊不會撞號（/docs/design/wire/api-bridge.md §2.3「號碼空間只有一個」）。
  📎 這個區間只是**分配慣例**，讓人一眼看出號碼是誰的；server 判斷走不走橋仍然只看 bit4 與各自的表，不看號碼大小。實作時會有一個單元測試守兩件事：橋的表每一列都落在 `0x20`–`0x9F`、兩張表的鍵沒有交集。
- 同一個 kind 裡照 Matrix 規格章節裡端點出現的順序排。**分配了就不改**（/docs/design/wire/wire-format.md §3.3 的規矩）；端點下線就讓那個號碼空著。
- 一個 subtype 對一個 Matrix 端點（/docs/design/wire/api-bridge.md §2.2）。

### 1.5 要 UIAA 的端點（批 2）

註冊、改密碼、停用帳號、刪裝置要 Matrix 的互動式認證（UIAA）。走橋時**沒有新格式**，就是 Matrix 的兩輪，錯誤回覆的 data 本來就是 Matrix body：

1. **第一輪**不帶 `auth`。回 `Error`（`01 01 03 14`），meta `status` 是 401、**沒有 `errcode`**；data 是 `{"flows":[{"stages":[…]}],"session":"…","params":{…}}`。
2. **第二輪**送**同一個 subtype、同樣的變數與 body**，body 多一個 `auth`：`{"type":"m.login.password","session":"<第一輪的>","identifier":{"type":"m.id.user","user":"alice"},"password":"…"}`（註冊用 `m.login.dummy` 或 `m.login.registration_token`，看 `flows`）。
3. 認證失敗（例：密碼錯）**還是 401**，meta 多了 `errcode`（例 `M_FORBIDDEN`），data 仍帶 `flows` 與**同一個** `session`，可以再試。
4. 成功 → `Ack`，data 是端點的回應。

- **怎麼認出「要 UIAA」**：走橋的回覆（bit4）、`status` 401、data 有 `flows`。沒登入的 401 帶 `errcode` `M_MISSING_TOKEN`／`M_UNKNOWN_TOKEN`、沒有 `flows`。（維護者 2026-09-15 定：不另加 meta 欄位）
- `session` 存在 server。註冊的 `session` 跟連線無關，**沒登入的連線只活 `wbf_ws_unauthenticated_timeout`（預設 30 秒）**，來不及就重連一條、帶同一個 `session` 接著送。
- **做完之後這條連線還算不算數**：刪掉自己這個裝置、停用帳號之後，回覆照樣先到，**下一個 frame**（Ping／Pong 也算）在橋之前被拒（§1.2 那一道：`Unauthorized`、沒有 bit4、關連線）。改密碼的 `logout_devices` 保留發請求的裝置，這條連線不受影響。

## 2. 總表（批 1、批 2、E2EE (A)(C)）

「前 4 bytes」是請求的 `version kind subtype flags`。method 與路徑省略 `/_matrix/client/v3` 前綴；不是 v3 的（只有較新的穩定版本的端點）寫完整路徑。批 2 的列在「做什麼」欄標 **（批 2）**，E2EE (A) 的標 **（E2EE）**。

### `0x10 Session`（註冊與登入前）

📎 `0x01`–`0x03` 是原生的 `Login`、`Refresh`、`Logout`（/docs/design/wire/wire-format.md §6.3）。註冊要帶 `inhibit_login: true`，建好帳號再送 `Login`，這條連線才會變成那個帳號（/docs/design/wire/api-bridge.md §3 批 2-A）。

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 10 20 10` | Register | **（批 2）** 註冊帳號（要 UIAA） | `POST /register` | query `kind`（`user`／`guest`，省略是 `user`） | JSON：`/register` 的 body，要帶 `inhibit_login: true` |
| `0x21` | `01 10 21 10` | UsernameAvailable | **（批 2）** 帳號名還能不能用 | `GET /register/available` | query `username` | — |
| `0x22` | `01 10 22 10` | RegistrationTokenValidity | **（批 2）** 註冊碼有沒有效 | `GET /_matrix/client/v1/register/m.login.registration_token/validity` | query `token` | — |
| `0x23` | `01 10 23 10` | LoginTypes | **（批 2）** server 支援哪些登入方式 | `GET /login` | — | — |

### `0x11 Account`（帳號）

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 11 20 10` | WhoAmI | 查「我是誰」：自己的 user id、device id | `GET /account/whoami` | — | — |
| `0x21` | `01 11 21 10` | GetProfile | 拿某人的整份 profile（暱稱、頭像與其他欄位） | `GET /profile/{user_id}` | `user_id` | — |
| `0x22` | `01 11 22 10` | GetProfileField | 拿 profile 的一個欄位（`displayname`、`avatar_url`…） | `GET /profile/{user_id}/{field}` | `user_id`、`field` | — |
| `0x23` | `01 11 23 10` | SetProfileField | 改自己 profile 的一個欄位 | `PUT /profile/{user_id}/{field}` | `user_id`、`field` | JSON，例 `{"displayname":"Alice"}` |
| `0x24` | `01 11 24 10` | DeleteProfileField | 刪自己 profile 的一個欄位 | `DELETE /profile/{user_id}/{field}` | `user_id`、`field` | — |
| `0x25` | `01 11 25 10` | GetAccountData | 讀 app 存在 server 上的帳號層設定 | `GET /user/{user_id}/account_data/{event_type}` | `user_id`、`event_type` | — |
| `0x26` | `01 11 26 10` | SetAccountData | 寫帳號層設定 | `PUT /user/{user_id}/account_data/{event_type}` | `user_id`、`event_type` | JSON，內容由 app 決定 |
| `0x27` | `01 11 27 10` | GetRoomAccountData | 讀某個房間的設定 | `GET /user/{user_id}/rooms/{room_id}/account_data/{event_type}` | `user_id`、`room_id`、`event_type` | — |
| `0x28` | `01 11 28 10` | SetRoomAccountData | 寫某個房間的設定 | `PUT /user/{user_id}/rooms/{room_id}/account_data/{event_type}` | `user_id`、`room_id`、`event_type` | JSON，內容由 app 決定 |
| `0x29` | `01 11 29 10` | GetTags | 某個房間的標籤（我的最愛、低優先…） | `GET /user/{user_id}/rooms/{room_id}/tags` | `user_id`、`room_id` | — |
| `0x2A` | `01 11 2A 10` | SetTag | 加或改一個標籤 | `PUT /user/{user_id}/rooms/{room_id}/tags/{tag}` | `user_id`、`room_id`、`tag` | JSON，例 `{"order":0.5}` |
| `0x2B` | `01 11 2B 10` | DeleteTag | 拿掉一個標籤 | `DELETE /user/{user_id}/rooms/{room_id}/tags/{tag}` | `user_id`、`room_id`、`tag` | — |
| `0x2C` | `01 11 2C 10` | ChangePassword | **（批 2）** 改密碼（要 UIAA） | `POST /account/password` | — | JSON：`new_password`、`logout_devices`、`auth` |
| `0x2D` | `01 11 2D 10` | Deactivate | **（批 2）** 停用帳號（要 UIAA） | `POST /account/deactivate` | — | JSON：`erase`、`auth` |

### `0x12 Sync`（同步與過濾器）

📎 `/sync` 本身**不走橋**（通道上它的形狀是 `Subscribe`／`Push`）；這個 kind 這一批只用來放它讀的過濾器。

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 12 20 10` | GetFilter | **（批 3）** 讀一個存過的過濾器 | `GET /user/{user_id}/filter/{filter_id}` | `user_id`、`filter_id` | — |
| `0x21` | `01 12 21 10` | CreateFilter | **（批 3）** 存一個過濾器，拿到它的 id | `POST /user/{user_id}/filter` | `user_id` | JSON：過濾器本身 |

### `0x13 Room`（房間）

📎 **這個 kind 全部走橋，一個原生 subtype 都沒有。** 待處理的邀請曾經想放在這裡（`0x01`），
後來改成自己的 kind `0x05 Invite`：它要的是一條**自己的訂閱線**（補得齊、自己的 `gap`），
不是一個請求／回應的端點 —— 見 [/docs/design/events/invites-on-the-wire.md](../design/events/invites-on-the-wire.md) §5。
⚠️ 而 `JoinedRooms`（`0x28`）照 Matrix 的 `/joined_rooms` 原樣，**只列已加入的**，**不含邀請**。

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 13 20 10` | CreateRoom | 開房間 | `POST /createRoom` | — | JSON：名稱、邀請誰、公開與否、加密… |
| `0x21` | `01 13 21 10` | Join | 用房間 id 或 `#別名` 加入 | `POST /join/{room_id_or_alias}` | `room_id_or_alias` ／ `via`（陣列）、`server_name`（陣列） | JSON，可為 `{}` |
| `0x22` | `01 13 22 10` | Leave | 離開房間 | `POST /rooms/{room_id}/leave` | `room_id` | JSON，可帶 `reason` |
| `0x23` | `01 13 23 10` | Forget | 把離開的房從自己的清單移除 | `POST /rooms/{room_id}/forget` | `room_id` | `{}` |
| `0x24` | `01 13 24 10` | Invite | 邀請某人 | `POST /rooms/{room_id}/invite` | `room_id` | JSON：`user_id`、`reason` |
| `0x25` | `01 13 25 10` | Kick | 踢人 | `POST /rooms/{room_id}/kick` | `room_id` | JSON：`user_id`、`reason` |
| `0x26` | `01 13 26 10` | Ban | 封鎖 | `POST /rooms/{room_id}/ban` | `room_id` | JSON：`user_id`、`reason` |
| `0x27` | `01 13 27 10` | Unban | 解除封鎖 | `POST /rooms/{room_id}/unban` | `room_id` | JSON：`user_id`、`reason` |
| `0x28` | `01 13 28 10` | JoinedRooms | 我加入了哪些房間 | `GET /joined_rooms` | — | — |
| `0x29` | `01 13 29 10` | Members | 房間成員名單 | `GET /rooms/{room_id}/members` | `room_id` ／ `membership`、`not_membership` | — |
| `0x2A` | `01 13 2A 10` | GetAlias | 用 `#別名` 查房間 id | `GET /directory/room/{room_alias}` | `room_alias` | — |
| `0x2B` | `01 13 2B 10` | SetAlias | 替房間設一個別名 | `PUT /directory/room/{room_alias}` | `room_alias` | JSON：`room_id` |
| `0x2C` | `01 13 2C 10` | DeleteAlias | 刪別名 | `DELETE /directory/room/{room_alias}` | `room_alias` | — |
| `0x2D` | `01 13 2D 10` | Upgrade | **（批 3）** 把房間換成新的房間版本 | `POST /rooms/{room_id}/upgrade` | `room_id` | JSON：`new_version` |
| `0x2E` | `01 13 2E 10` | Knock | **（批 3）** 敲門（請求加入） | `POST /knock/{room_id_or_alias}` | `room_id_or_alias` ／ `via`（陣列）、`server_name`（陣列） | JSON，可帶 `reason` |
| `0x2F` | `01 13 2F 10` | JoinedMembers | **（批 3）** 只要已加入的成員（帶顯示名與頭像） | `GET /rooms/{room_id}/joined_members` | `room_id` | — |
| `0x30` | `01 13 30 10` | GetVisibility | **（批 3）** 房間在不在公開目錄上 | `GET /directory/list/room/{room_id}` | `room_id` | — |
| `0x31` | `01 13 31 10` | SetVisibility | **（批 3）** 把房間放上公開目錄或拿下來 | `PUT /directory/list/room/{room_id}` | `room_id` | JSON：`visibility` |
| `0x32` | `01 13 32 10` | Summary | **（批 3）** 房間簡介（沒加入也看得到） | `GET /_matrix/client/v1/room_summary/{room_id_or_alias}` | `room_id_or_alias` ／ `via`（陣列） | — |
| `0x33` | `01 13 33 10` | Hierarchy | **（批 3）** space 底下的房間樹 | `GET /_matrix/client/v1/rooms/{room_id}/hierarchy` | `room_id` ／ `from`、`limit`、`max_depth`、`suggested_only` | — |
| `0x34` | `01 13 34 10` | MutualRooms | **（批 3）** 我與某人共同在哪些房間 | `GET /_matrix/client/v1/mutual_rooms` | — ／ `user_id`、`from` | — |
| `0x35` | `01 13 35 10` | PublicRooms | **（批 4）** 公開房間目錄（簡式） | `GET /publicRooms` | — ／ `limit`、`since`、`server` | — |
| `0x36` | `01 13 36 10` | PublicRoomsFiltered | **（批 4）** 公開房間目錄（帶搜尋與過濾） | `POST /publicRooms` | — ／ `server` | JSON：`filter`、`limit`、`since`、`room_types` |
| `0x37` | `01 13 37 10` | RoomAliases | **（批 4）** 這個房間有哪些別名 | `GET /rooms/{room_id}/aliases` | `room_id` | — |

📎 `POST /rooms/{room_id}/join`（只收房間 id 的那個 join）**不在這批**：`Join`（`0x21`）收 id 也收別名，一個入口就夠。

### `0x14 Event`（訊息與房間狀態）

原生的 `Recent`（`0x01`）、`Send`（`0x02`）、`Batch`（`0x03`）、`Subscribe`（`0x04`）、`Unsubscribe`（`0x05`）、`Push`（`0x06`）、
`DeviceChanged`（`0x07`）、`Seek`（`0x08`）不變 —— 📎 其中 `Batch`、`Push`、`DeviceChanged` **只有 server → client**。
⚠️ 用名字而不是「後幾個」：第一版這裡寫「後四個」，而那個位置數法在 `Invited`（`0x08`）、
`InviteGone`（`0x09`）被收回之後就錯了（邀請改走自己的 kind `0x05`，見
[/docs/design/events/invites-on-the-wire.md](../design/events/invites-on-the-wire.md) §4）。

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 14 20 10` | GetEvent | 用 event id 拿單一則（例：點開回覆引用的那則） | `GET /rooms/{room_id}/event/{event_id}` | `room_id`、`event_id` | — |
| `0x21` | `01 14 21 10` | GetState | 房間目前的全部狀態（名稱、topic、成員、權限…） | `GET /rooms/{room_id}/state` | `room_id` | — |
| `0x22` | `01 14 22 10` | GetStateEvent | 房間的某一項狀態 | `GET /rooms/{room_id}/state/{event_type}/{state_key}` | `room_id`、`event_type`、`state_key`（常是 `""`） | — |
| `0x23` | `01 14 23 10` | SetStateEvent | 改房間的某一項狀態（改名、改 topic、改權限…） | `PUT /rooms/{room_id}/state/{event_type}/{state_key}` | `room_id`、`event_type`、`state_key`（常是 `""`） | JSON，該狀態的 content，例 `{"topic":"大家好"}` |
| `0x24` | `01 14 24 10` | Redact | 收回一則訊息 | `PUT /rooms/{room_id}/redact/{event_id}/{txn_id}` | `room_id`、`event_id`、`txn_id` | JSON，可帶 `reason` |
| `0x25` | `01 14 25 10` | Context | 跳到某則訊息，連同它前後幾則 | `GET /rooms/{room_id}/context/{event_id}` | `room_id`、`event_id` ／ `limit`、`filter`（字串形式的 JSON） | — |
| `0x26` | `01 14 26 10` | Relations | **（批 3）** 查一則事件被什麼關聯了（回覆、編輯、反應） | `GET /_matrix/client/v1/rooms/{room_id}/relations/{event_id}` | `room_id`、`event_id` ／ `from`、`to`、`dir`、`limit`、`recurse` | — |
| `0x27` | `01 14 27 10` | RelationsByRelType | **（批 3）** 同上，只要某一種關聯 | `GET /_matrix/client/v1/rooms/{room_id}/relations/{event_id}/{rel_type}` | 再加 `rel_type` ／ 同上 | — |
| `0x28` | `01 14 28 10` | RelationsByRelTypeAndEventType | **（批 3）** 同上，再限事件型別 | `GET /_matrix/client/v1/rooms/{room_id}/relations/{event_id}/{rel_type}/{event_type}` | 再加 `event_type` ／ 同上 | — |
| `0x29` | `01 14 29 10` | Threads | **（批 3）** 房間裡的討論串清單 | `GET /_matrix/client/v1/rooms/{room_id}/threads` | `room_id` ／ `from`、`include`、`limit` | — |
| `0x2A` | `01 14 2A 10` | TimestampToEvent | **（批 4）** 某個時間點的事件是哪一則（跳到某天） | `GET /_matrix/client/v1/rooms/{room_id}/timestamp_to_event` | `room_id` ／ `ts`、`dir` | — |

### `0x15 Receipt`（輸入中與已讀）

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 15 20 10` | Typing | 「正在輸入…」開或關 | `PUT /rooms/{room_id}/typing/{user_id}` | `room_id`、`user_id` | JSON：`typing`、`timeout` |
| `0x21` | `01 15 21 10` | ReadMarkers | 設「讀到哪裡」的標記 | `POST /rooms/{room_id}/read_markers` | `room_id` | JSON：`m.fully_read`、`m.read`… |
| `0x22` | `01 15 22 10` | Receipt | 送一個已讀回條 | `POST /rooms/{room_id}/receipt/{receipt_type}/{event_id}` | `room_id`、`receipt_type`、`event_id` | JSON，可為 `{}` |
| `0x23` | `01 15 23 10` | GetPresence | **（批 3）** 某人在不在線 | `GET /presence/{user_id}/status` | `user_id` | — |
| `0x24` | `01 15 24 10` | SetPresence | **（批 3）** 設自己的在線狀態 | `PUT /presence/{user_id}/status` | `user_id` | JSON：`presence`、`status_msg` |

### `0x16 Device`（裝置）

原生的 `Fetch`（`0x01`）、`Batch`（`0x02`）、`ItemsDestroy`（`0x03`）、`Subscribe`（`0x04`）、`Unsubscribe`（`0x05`）、`Push`（`0x06`）、`ItemsDestroyed`（`0x07`）不變。

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 16 20 10` | ListDevices | 登入過的裝置清單 | `GET /devices` | — | — |
| `0x21` | `01 16 21 10` | GetDevice | 單一裝置的資訊 | `GET /devices/{device_id}` | `device_id` | — |
| `0x22` | `01 16 22 10` | UpdateDevice | 改裝置名稱 | `PUT /devices/{device_id}` | `device_id` | JSON：`display_name` |
| `0x23` | `01 16 23 10` | DeleteDevice | **（批 2）** 刪一個裝置（要 UIAA） | `DELETE /devices/{device_id}` | `device_id` | JSON：`auth` |
| `0x24` | `01 16 24 10` | DeleteDevices | **（批 2）** 一次刪好幾個裝置（要 UIAA） | `POST /delete_devices` | — | JSON：`devices`、`auth` |
| `0x25` | `01 16 25 10` | SendToDevice | **（E2EE）** **發** to-device（房間金鑰、金鑰請求、驗證）；收是原生的 `Push` | `PUT /sendToDevice/{event_type}/{txn_id}` | `event_type`、`txn_id` | JSON：`messages` |

### `0x17 Keys`（端對端加密的金鑰）

📎 這個 kind 目前沒有原生的 pack。OTK 數量是 `0x16` 的原生 `CryptoState`（[/docs/design/keys/e2ee-over-channel.md](../design/keys/e2ee-over-channel.md) §3），不在這裡。
⚠️ **裝置清單變動不在 `CryptoState` 裡**（維護者 2026-09-17 決定不動 Matrix 原本的金鑰分發）：那件事由 [/docs/design/keys/room-device-version.md](../design/keys/room-device-version.md) 的送出時比對負責。

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 17 20 10` | KeysUpload | **（E2EE）** 上傳自己裝置的金鑰、補 OTK、換 fallback key | `POST /keys/upload` | — | JSON：`device_keys`、`one_time_keys`、`fallback_keys` |
| `0x21` | `01 17 21 10` | KeysQuery | **（E2EE）** 查使用者有哪些裝置與金鑰 | `POST /keys/query` | — | JSON：`device_keys` |
| `0x22` | `01 17 22 10` | KeysClaim | **（E2EE）** 拿對方裝置的一把 OTK，建 Olm 通道 | `POST /keys/claim` | — | JSON：`one_time_keys` |
| `0x23` | `01 17 23 10` | KeyChanges | **（E2EE）** 兩個位置之間誰的金鑰變了（`left` 目前永遠是空的，見 0x17-keys.md） | `GET /keys/changes` | query `from`、`to` | — |
| `0x24` | `01 17 24 10` | SigningKeysUpload | **（E2EE）** 上傳交叉簽章金鑰（換掉既有的要 UIAA） | `POST /keys/device_signing/upload` | — | JSON：`master_key`、`self_signing_key`、`user_signing_key`、`auth` |
| `0x25` | `01 17 25 10` | SignaturesUpload | **（E2EE）** 上傳簽章（驗證裝置） | `POST /keys/signatures/upload` | — | JSON：使用者 → 金鑰 id → 簽過的金鑰 |
| `0x30` | `01 17 30 10` | CreateBackupVersion | **（E2EE）** 開一份新的金鑰備份 | `POST /room_keys/version` | — | JSON：`algorithm`、`auth_data` |
| `0x31` | `01 17 31 10` | LatestBackupInfo | **（E2EE）** 最新那份備份的資訊 | `GET /room_keys/version` | — | — |
| `0x32` | `01 17 32 10` | GetBackupInfo | **（E2EE）** 指定版本的備份資訊 | `GET /room_keys/version/{version}` | `version` | — |
| `0x33` | `01 17 33 10` | UpdateBackupVersion | **（E2EE）** 改某一版備份的 `auth_data` | `PUT /room_keys/version/{version}` | `version` | JSON：`algorithm`、`auth_data` |
| `0x34` | `01 17 34 10` | DeleteBackupVersion | **（E2EE）** 刪掉一版備份（連金鑰） | `DELETE /room_keys/version/{version}` | `version` | — |
| `0x35` | `01 17 35 10` | AddBackupKeys | **（E2EE）** 一次寫多房的金鑰 | `PUT /room_keys/keys` | query `version` | JSON：`rooms` |
| `0x36` | `01 17 36 10` | AddBackupKeysForRoom | **（E2EE）** 寫一個房間的金鑰 | `PUT /room_keys/keys/{room_id}` | `room_id` ／ query `version` | JSON：`sessions` |
| `0x37` | `01 17 37 10` | AddBackupKeysForSession | **（E2EE）** 寫一個 session 的金鑰 | `PUT /room_keys/keys/{room_id}/{session_id}` | `room_id`、`session_id` ／ query `version` | JSON：一筆 `KeyBackupData` |
| `0x38` | `01 17 38 10` | GetBackupKeys | **（E2EE）** 讀整份備份 | `GET /room_keys/keys` | query `version` | — |
| `0x39` | `01 17 39 10` | GetBackupKeysForRoom | **（E2EE）** 讀一個房間的 | `GET /room_keys/keys/{room_id}` | `room_id` ／ query `version` | — |
| `0x3A` | `01 17 3A 10` | GetBackupKeysForSession | **（E2EE）** 讀一個 session 的 | `GET /room_keys/keys/{room_id}/{session_id}` | `room_id`、`session_id` ／ query `version` | — |
| `0x3B` | `01 17 3B 10` | DeleteBackupKeys | **（E2EE）** 刪整份備份的金鑰 | `DELETE /room_keys/keys` | query `version` | — |
| `0x3C` | `01 17 3C 10` | DeleteBackupKeysForRoom | **（E2EE）** 刪一個房間的 | `DELETE /room_keys/keys/{room_id}` | `room_id` ／ query `version` | — |
| `0x3D` | `01 17 3D 10` | DeleteBackupKeysForSession | **（E2EE）** 刪一個 session 的 | `DELETE /room_keys/keys/{room_id}/{session_id}` | `room_id`、`session_id` ／ query `version` | — |

### `0x18 Push`（推播規則、pusher、通知）

📎 這個 kind 是批 4 開的，**沒有原生的 subtype**，所以 `0x18` 不帶 bit4 一律是 `UnknownKind`。
📎 **`scope` 不是變數**：規格的路徑是 `/pushrules/{scope}/…`，但這版 ruma 把 scope 釘死成 `global`（只有它有意義），所以模板裡只有 `kind` 與 `rule_id`。

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 18 20 10` | GetPushRules | **（批 4）** 全部的推播規則（所有 scope） | `GET /pushrules/` | — | — |
| `0x21` | `01 18 21 10` | GetGlobalPushRules | **（批 4）** `global` scope 的規則 | `GET /pushrules/global/` | — | — |
| `0x22` | `01 18 22 10` | GetPushRule | **（批 4）** 讀一條規則 | `GET /pushrules/global/{kind}/{rule_id}` | `kind`、`rule_id` | — |
| `0x23` | `01 18 23 10` | SetPushRule | **（批 4）** 新增或改一條規則 | `PUT /pushrules/global/{kind}/{rule_id}` | `kind`、`rule_id` ／ `before`、`after` | JSON：規則本身（`actions`、`conditions`／`pattern`） |
| `0x24` | `01 18 24 10` | DeletePushRule | **（批 4）** 刪一條規則 | `DELETE /pushrules/global/{kind}/{rule_id}` | `kind`、`rule_id` | — |
| `0x25` | `01 18 25 10` | GetPushRuleEnabled | **（批 4）** 這條規則開著沒 | `GET /pushrules/global/{kind}/{rule_id}/enabled` | `kind`、`rule_id` | — |
| `0x26` | `01 18 26 10` | SetPushRuleEnabled | **（批 4）** 開關一條規則 | `PUT /pushrules/global/{kind}/{rule_id}/enabled` | `kind`、`rule_id` | JSON：`{"enabled":true}` |
| `0x27` | `01 18 27 10` | GetPushRuleActions | **（批 4）** 這條規則會做什麼 | `GET /pushrules/global/{kind}/{rule_id}/actions` | `kind`、`rule_id` | — |
| `0x28` | `01 18 28 10` | SetPushRuleActions | **（批 4）** 改這條規則做什麼 | `PUT /pushrules/global/{kind}/{rule_id}/actions` | `kind`、`rule_id` | JSON：`{"actions":["notify",…]}` |
| `0x29` | `01 18 29 10` | GetPushers | **（批 4）** 我註冊了哪些推播目的地 | `GET /pushers` | — | — |
| `0x2A` | `01 18 2A 10` | SetPusher | **（批 4）** 註冊或移除一個推播目的地 | `POST /pushers/set` | — | JSON：`pushkey`、`app_id`、`kind`（`null` 是移除）… |
| `0x2B` | `01 18 2B 10` | Notifications | **（批 4）** 已經產生的通知列表 | `GET /notifications` | — ／ `from`、`limit`、`only` | — |

### `0x19 Media`（相容的媒體路徑）

⚠️ **這個 kind 不是 fork 的媒體通道**：分塊上傳／下載是原生的 `0x03 Upload`／`0x04 Download`。這裡只放「這台 server 的媒體限制」與「連結預覽」。
📎 批 4 開的，**沒有原生的 subtype**；走的是**認證媒體**的路徑（`/_matrix/client/v1/media/…`，MSC3916 進規格 1.11），不是已棄用的 `/_matrix/media/v3/…`。

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 19 20 10` | MediaConfig | **（批 4）** 這台 server 的上傳上限 | `GET /_matrix/client/v1/media/config` | — | — |
| `0x21` | `01 19 21 10` | MediaPreview | **（批 4）** 一個連結的預覽（標題、圖、描述） | `GET /_matrix/client/v1/media/preview_url` | — ／ `url`、`ts` | — |

### `0x1A Search`（搜尋與使用者目錄）

📎 批 4 開的，**沒有原生的 subtype**。

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 1A 20 10` | SearchEvents | **（批 4）** 全文搜尋訊息 | `POST /search` | — ／ `next_batch` | JSON：`search_categories` |
| `0x21` | `01 1A 21 10` | SearchUsers | **（批 4）** 找人（使用者目錄） | `POST /user_directory/search` | — | JSON：`search_term`、`limit` |

### `0x1B Voip`（通話）

📎 批 4 開的，**沒有原生的 subtype**。

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 1B 20 10` | TurnServer | **（批 4）** 打洞用的 TURN 憑證 | `GET /voip/turnServer` | — | — |

### `0x1C Misc`（其餘）

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 1C 20 10` | Capabilities | **（批 3）** 這台 server 允許什麼（改密碼、改顯示名、房間版本…） | `GET /capabilities` | — | — |

### `0x1D Report`（檢舉）

📎 這個 kind 是批 3 開的（維護者 2026-09-20：三支檢舉放一起，而不是跟著被檢舉的東西散到三個 kind）。**沒有原生的 subtype**，`0x20` 起就是走橋的。subtype 照規格長出它們的順序：事件（1.0）、房間（1.13）、使用者（1.14）。

| subtype | 前 4 bytes | 名稱 | 做什麼 | 端點 | 變數（path ／ query） | data |
|---|---|---|---|---|---|---|
| `0x20` | `01 1D 20 10` | ReportEvent | **（批 3）** 檢舉一則事件 | `POST /rooms/{room_id}/report/{event_id}` | `room_id`、`event_id` | JSON，可帶 `reason` |
| `0x21` | `01 1D 21 10` | ReportRoom | **（批 3）** 檢舉一個房間 | `POST /rooms/{room_id}/report` | `room_id` | JSON，可帶 `reason` |
| `0x22` | `01 1D 22 10` | ReportUser | **（批 3）** 檢舉一個使用者 | `POST /users/{user_id}/report` | `user_id` | JSON，可帶 `reason` |

**批 1 共 37 支**：Account 12、Room 13、Event 6、Receipt 3、Device 3。**批 2 共 8 支**：Session 4、Account 2、Device 2。**E2EE (A) 共 7 支**：Device 1、Keys 6。**E2EE (C) 共 14 支**：Keys 的金鑰備份。**批 3 共 20 支**：Sync 2、Room 8、Event 4、Receipt 2、Misc 1、Report 3。**批 4 共 21 支**：Push 12、Media 2、Search 2、Voip 1、Room 3、Event 1。合計 **107 支**。

## 3. 不在這批

| 什麼 | 在哪 |
|---|---|
| 送訊息、翻歷史、訂閱推送、to-device | 已經是原生 pack |
| `/sync`、SSO 等瀏覽器登入、舊的整檔媒體 | 不搬（/docs/design/wire/api-bridge.md §3） |

## 4. 寫程式時要確認、目前是提案的

1. **錯誤的 data 放 Matrix 錯誤回應的 body 原樣**：橋的設計只定了 `errcode` 進 meta。把整個 body 也放進 data，client 就拿得到 Matrix 錯誤裡的其他欄位 —— 最重要的是 UIAA 的 401 帶的 `flows`／`session`／`completed`，**批 3 因此不需要另外定格式**。
2. **`id` 填 0（型別 `0x00`）**：走橋的都是一問一答，用 `seq` 對表就夠，不開會話。
3. **成功回應 meta 裡要轉哪些 header**：第一版只轉 `content-type`。
