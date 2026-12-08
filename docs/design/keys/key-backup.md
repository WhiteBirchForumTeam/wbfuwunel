# 金鑰備份：spec 怎麼定、server 做什麼、client 該怎麼做

> 📕 **這份是調查紀錄 ＋ 一條 client 的建議做法**，不是提案：server 端**這一輪不改任何東西**
> （維護者 2026-12-01：「這是 client 決定的，server 可以先不管」）。
>
> 來源：Matrix spec 的 `content/client-server-api/modules/end_to_end_encryption.md`
> §Server-side key backups 與 `data/api/client-server/key_backup.yaml`＋
> `definitions/key_backup_data.yaml`／`key_backup_session_data.yaml`／`key_backup_auth_data.yaml`／
> `room_key_backup.yaml`（2026-12-01 讀的 `main`）。本文引號內的英文是 spec 原文。

## 0. 一句話

**備份的機密性完全靠 client**：spec 要 client 先把每個 megolm session 加密成一包不透明的
`session_data` 再上傳；而 **spec 從來沒有要求 server 檢查那包東西是不是真的加密過**，
server 被指派的工作只有一件 —— **同一個 session 被上傳兩次時，照 metadata 決定留哪一把**。

## 1. spec 的資料模型

client 每個 session 上傳四個欄位（`KeyBackupData`，**全部必填**）：

| 欄位 | spec 的說明 |
|---|---|
| `first_message_index` | 「The index of the first message in the session that the key can decrypt.」|
| `forwarded_count` | 「The number of times this key has been forwarded via key-sharing between devices.」|
| `is_verified` | 「Whether the device backing up the key verified the device that the key is from.」|
| `session_data` | 「**Algorithm-dependent data.**」—— 內容由演算法那節定義 |

外層：`RoomKeyBackup.sessions` 是「session id → `KeyBackupData`」的 map；
`PUT /room_keys/keys` 再包一層 `rooms`。

## 2. `m.megolm_backup.v1.curve25519-aes-sha2` 的五步

被加密的明文是 `BackedUpSessionData`：`algorithm`（固定 `m.megolm.v1.aes-sha2`）、`sender_key`、
`session_key`、`sender_claimed_keys`、`forwarding_curve25519_key_chain`，v1.19 多一個選填的
`shared_history`。

spec 的步驟（「The `session_data` field in the backups is constructed as follows:」）：

1. 明文編成 `BackedUpSessionData` 的 JSON。
2. 產一把**臨時 curve25519**，跟備份的**公鑰**做 ECDH；公開的那半以 unpadded base64 放進 `ephemeral`。
3. HKDF-SHA-256，**32 byte 全零的 salt、空的 info**，取 **80 byte** ⇒ AES key(32) ／ MAC key(32) ／ IV(16)。
4. AES-CBC-256 ＋ PKCS#7，unpadded base64 ⇒ `ciphertext`。
5. HMAC-SHA-256 取前 8 byte，base64 ⇒ `mac`。

🚨 **第 5 步是壞的，而且 spec 自己在警告框裡承認**：

> 「Step 5 was intended to pass the raw encrypted data, but due to a bug in libolm, all
> implementations have since passed an empty string instead.」（要修的是 MSC4048）

⇒ **今天的 `mac` 是「對空字串做的 HMAC」，驗不了密文的完整性。** ⭐ 這件事有一個直接的推論：
就算 server 想替 client 把關，它手上也沒有能驗的東西 —— 最多只能看「三個欄位在不在、base64
解不解得開」。

### 2.1 `auth_data` 與信任

`auth_data` 只有兩個欄位：`public_key`（「The curve25519 public key used to encrypt the backups,
encoded in unpadded base64.」）與選填的 `signatures`（「Signatures of the `auth_data`, as Signed JSON」）。

🔴 **驗信任是 client 的義務，spec 寫成 MUST**：

> 「Clients must only store keys in backups after they have ensured that the `auth_data` is trusted.」

兩條路：確認它被「the user's master signing key or by a verified device belonging to the same user」
簽過，或「deriving the public key from a private key that it obtained from a trusted source」。
📎 **spec 沒有給 server 任何驗簽的義務。**

### 2.2 解密金鑰放在哪 —— 放在 server 上是 spec 自己的建議

解密金鑰「normally stored on the server or shared with other devices using the **Secrets** module」，
名字是 `m.megolm_backup.v1`，加密前先 base64；而 4S「**SHOULD** contain … the key backup decryption key」。
⇒ ⚠️ **「私鑰不在 server」是誤解**：spec 的常態是「私鑰也在 server，只是被通關密語（或復原金鑰）
衍生出來的金鑰加密過」。**備份的強度等於那句密語的強度。**

## 3. spec 對 server 的要求（與沒有要求的）

| 問題 | spec 怎麼寫 |
|---|---|
| server 看不看得到金鑰？ | ⚠️ **沒有任何一句說 homeserver 不能讀**，也沒有說 `session_data` 必須當不透明、必須驗證。最接近的只是敘述句：「as the session keys are stored on the server encrypted, the client requires a decryption key…」|
| ⭐ 同一個 session 上傳兩次留哪一把？ | 🚨 **明文指派給 server**：「When a client uploads a key for a session that the server already has a key for, **the server will choose** to either keep the existing key or replace it with the new key based on the key metadata as follows:」—— `is_verified` 為真者優先 → 較小的 `first_message_index` → 較小的 `forwarded_count`；三者都相等就留舊的 |
| 寫哪個版本？ | 「Keys can only be written to the most recently created version of the backup.」不符時 **403** ＋ `current_version`（`M_WRONG_ROOM_KEYS_VERSION`）|
| `count` ／ `etag` | `count` 是「The number of keys stored in the backup.」；`etag` 是「An opaque string representing stored keys in the backup.」client 拿它跟上次的比，不相等就表示別的 client 動過 |
| 刪一個版本 | 「Both the information about the backup, as well as all key data related to the backup will be deleted.」而且**重複刪要成功**：「If the backup was previously deleted, the call should succeed rather than returning an error.」|
| 停用帳號怎麼辦？ | 📎 **spec 沒寫** —— 金鑰備份那節完全沒提 deactivation |

## 4. 我們的 server 實際做什麼（對照上一節）

落點：`src/service/key_backups/mod.rs`（服務）、`src/api/client/backup/`（六個路由檔）、
橋上的 `0x17 0x30`–`0x3D`（[/docs/bridge-specs/0x17-keys.md](../../bridge-specs/0x17-keys.md)）。

| spec | 我們 |
|---|---|
| `session_data` 當不透明 | ✅ `add_key` 是 `txn.put_raw(&self.db.backupkeyid_backup, key, key_data.json().get())` —— **原樣存**。全 repo 只有 `keys_session.rs` 把 `session_data` 當參數傳下去，**沒有任何地方讀它的內容** |
| 重複上傳的取捨 | ✅ `is_better_key` 的三條順序逐條對上 spec（`is_verified` → `first_message_index` → `forwarded_count`）|
| 只能寫最新版本 | ✅ `check_backup_version`；⚠️ 它傳的是 `StatusCode::BAD_REQUEST`，**而實際回的是 403** —— `response::status_code(kind, hint)` 看到 hint 是 400 就改用 errcode 的映射（`WrongRoomKeysVersion → FORBIDDEN`）。結果合規，但那段**讀起來像 400**，是個可讀性陷阱 |
| 版本 metadata | 📎 `validate_algorithm_shape` 只確認 `algorithm` 與 `auth_data` 兩個欄位**存在**；不檢查 algorithm 字串、不看 `public_key`、不驗簽章。⭐ 跟 §3 對照，這**不是漏做**：spec 沒有要求 |
| 刪版本連 key 一起刪、重複刪成功 | ✅ `delete_backup` 不檢查存在性，並用 prefix 掃掉 `backupkeyid_backup` 的整段 |
| 停用帳號 | 📎 `deactivate_account`（`src/service/users/mod.rs`）撤 token、刪裝置、清密碼，**沒有碰** `backupid_*`／`backupkeyid_backup` ⇒ 停用帳號的備份密文留在 DB 裡。spec 沒規定，所以這是**產品決定**而不是合規問題 |

📎 **還要知道的兩條曝露面**（不是 bug，是邊界）：
- admin 的查詢指令印得出存的東西：`src/admin/query/users/get_all_backups.rs`、`get_backup_session.rs`、
  `get_room_backups.rs`，以及 account data 的 `account_data_get`（4S 的密文也在那裡）。印出來的是**密文**
  —— 前提是 client 真的加密了。
- 讀備份只要一把 access token：沒有要求裝置已驗證、沒有 UIAA。

🚨 **所以「明文上傳會怎樣」的答案是：會被靜默接受。** 沒有任何 server 端檢查能分辨
`session_data` 是密文還是明文（而 §2 說明了為什麼連 `mac` 都幫不上），client 寫錯就會把明文
megolm key 存進 DB 一輩子。⇒ 下一節是維護者定的 client 做法。

## 5. client 該怎麼做（維護者 2026-12-01 指定）

**順序：先用通關密語產生一把高強度的對稱金鑰 → 長期暫存在 client → 上傳前加密 → 取回時用
對應的演算法與通關密語解回來。**

1. **通關密語 → 對稱金鑰**：用密碼學的 KDF 從使用者的通關密語衍生，**AES-256 或以上**，
   ⭐ 並**建議選後量子安全的方向**。
2. **長期暫存在 client**：衍生一次之後留在 client（而不是每次備份都重問一次密語），
   讓「上傳前一定加密」這件事不依賴使用者當下有沒有輸入密語。
3. **上傳前加密**：每次要上傳備份金鑰，都是先加密、再送 `session_data`。
4. **取回時對應解密**：還原時**照那包東西自己宣告的演算法**挑解法，配通關密語解回來。

📌 **為什麼這個方向比 spec 的預設強**（維護者的理由，寫下來免得之後有人以為是隨便挑的）：
spec 的 `m.megolm_backup.v1.curve25519-aes-sha2` 第 2 步是 **curve25519 的 ECDH** ——
那是**公鑰**運算，而公鑰運算正是量子電腦威脅的那一類；而「通關密語 → KDF → 對稱加密」
**整條路上沒有公鑰步驟**，對稱金鑰在量子模型下只掉一半強度（AES-256 仍有 ~128 bit 的餘裕）。
⭐ 再加上 §2 的事實：spec 現行的 `mac` 是對空字串做的，**完整性保護實際上是空的**，
而一個現代的 AEAD（例如 AES-256-GCM 或 XChaCha20-Poly1305）本身就把完整性帶進來。

⚠️ **代價要寫明，禁止當成沒有**：

- 🔴 **這是自己的演算法，必須自己的 `algorithm` 字串**。spec 的備份版本 metadata 就是
  「`algorithm` ＋ `auth_data`」，所以換演算法要換那個字串（例如 `org.wbftw.*`），
  **禁止沿用 `m.megolm_backup.v1.curve25519-aes-sha2` 這個名字去塞不同格式的 `session_data`**
  —— 那會讓別的 client 用錯的方法去解，而失敗的方式是「解出垃圾」而不是「明確拒絕」。
- ⚠️ **跨 client 的互通性會斷**：官方 client（Element 等）認不得新的 `algorithm`，
  那些備份在它們那邊**還原不了**。這對本 fork 的自用 client 是可接受的，但它是一個決定、
  不是免費的。
- 📎 `auth_data` 在對稱方案裡沒有「公鑰」可放。要嘛放 KDF 的參數（salt、迭代次數、演算法名），
  要嘛留空 —— 但 spec 要求那個欄位**存在**（我們的 `validate_algorithm_shape` 也只檢查這個），
  所以**至少要放一個物件**。⭐ 把 KDF 參數放進去是正解：換機器還原時，client 要知道當初用的是
  哪一組參數才衍生得出同一把金鑰。
- 🔴 **server 端這一輪不配合任何東西**：上面每一條都在 client 做得完，server 照 §4 原樣存。
  哪天要讓 server 幫忙擋（例如「`algorithm` 不在白名單就拒絕」），那是另一支，而且要先想清楚
  §2 的那個推論 —— server 能驗的只有形狀，不是「有沒有真的加密」。

## 6. 沒有做的事

- 🔲 server 端的入口檢查（「看起來是不是密文」）—— 維護者 2026-12-01 判定**先不管**。
- 🔲 停用／抹除帳號時刪備份（spec 沒要求；要做是產品決定）。
- 🔲 `mac` 那個 libolm bug 的後續（MSC4048）—— 盯著就好，它改的是 client 的事。
