//! Device versions (`/docs/design/keys/room-device-version.md`): one per account,
//! `seq-hash`, which moves whenever the account's keys do (§3), and one per
//! room, derived from its member events and its members' device versions
//! (/docs/design/keys/room-device-version.md §4).
//! A client that sends with a room's version is refused (1506) once it has
//! moved: who it would hand the room key to has changed since it looked.

mod keys_hash;

use std::{
	collections::HashMap,
	pin::pin,
	sync::{
		Arc, RwLock as StdRwLock,
		atomic::{AtomicU64, Ordering},
	},
};

use futures::StreamExt;
use ruma::{
	OwnedDeviceId, OwnedRoomId, OwnedUserId, RoomId, UserId,
	events::{
		TimelineEventType,
		room::{
			history_visibility::HistoryVisibility,
			member::{MembershipState, RoomMemberEventContent},
		},
	},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tuwunel_core::{
	Result, debug_warn, err, error, implement,
	matrix::Event,
	utils::{
		MutexMap,
		hash::sha256,
		stream::{ReadyExt, TryIgnore},
	},
};
use tuwunel_database::{Deserialized, Json, Map};

pub use self::keys_hash::device_keys_hash;
use crate::rooms::short::ShortStateHash;

/// The hash of a version whose keys could not be read or hashed: an explicit
/// word, so nobody mistakes it for a fingerprint.
pub const UNHASHABLE: &str = "unhashable";

pub struct Service {
	services: Arc<crate::services::OnceServices>,
	db: Data,
	/// One per account: a version is read and written back under it, so two
	/// changes at once cannot both write `seq + 1`.
	user_locks: MutexMap<OwnedUserId, ()>,
	/// `room → (the room state it was computed from, its version)`. Only a
	/// cache: every entry can be computed again, so a restart loses nothing.
	room_versions: StdRwLock<HashMap<OwnedRoomId, (ShortStateHash, u64)>>,
	/// Moves on every device-version change; an entry computed while it moved
	/// may have read a member's old device version and is not kept.
	device_changes: AtomicU64,
}

struct Data {
	/// `user → {seq, hash, pos}`.
	userid_wbfdeviceversion: Arc<Map>,
	keychangeid_userid: Arc<Map>,
}

/// One account's device version.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DeviceVersion {
	/// How many times the account's keys have changed, from 1.
	pub seq: u64,
	/// `device_keys_hash` of the keys as they are now.
	pub hash: String,
	/// The server-wide position of the last change: the same counter as
	/// `g_seq`. ⚠️ A room's version does not use this any more ——
	/// /docs/design/keys/room-device-version.md §4.2 made it a
	/// hash of the member set, so nothing takes the larger of two positions.
	/// The one use left is standing in as the seq when a stored row cannot be
	/// read (/docs/design/keys/room-device-version.md §3.3).
	pub pos: u64,
}

impl DeviceVersion {
	/// Return:
	///     String  the form clients see, example: "3-810b7c3be4"
	#[must_use]
	pub fn to_wire(&self) -> String { format!("{}-{}", self.seq, self.hash) }
}

impl crate::Service for Service {
	fn build(args: &crate::Args<'_>) -> Result<Arc<Self>> {
		Ok(Arc::new(Self {
			services: args.services.clone(),
			db: Data {
				userid_wbfdeviceversion: args.db["userid_wbfdeviceversion"].clone(),
				keychangeid_userid: args.db["keychangeid_userid"].clone(),
			},
			user_locks: MutexMap::new(),
			room_versions: StdRwLock::new(HashMap::new()),
			device_changes: AtomicU64::new(0),
		}))
	}

	fn name(&self) -> &str { crate::service::make_name(std::module_path!()) }
}

/// Args:
///     user_id: example: "@bob:localhost"
/// Return:
///     Result<DeviceVersion>  the stored one; an account without one gets
///     `seq` 1 and the position of its last key change (0 when it has none),
///     written back (/docs/design/keys/room-device-version.md §3.3), with `UNHASHABLE` when its
/// keys cannot be read
///     or hashed. Err only when the stored one cannot be read.
#[implement(Service)]
pub async fn get_device_version(&self, user_id: &UserId) -> Result<DeviceVersion> {
	if let Some(version) = to_found_or_none(self.find_stored_version(user_id).await)? {
		return Ok(version);
	}

	let _user_guard = self.user_locks.lock(user_id).await;
	if let Some(version) = to_found_or_none(self.find_stored_version(user_id).await)? {
		return Ok(version);
	}

	// Not the current position: the last change this account actually made is
	// what `pos` means, and recording something else would be a lie.
	// ⚠️ The reason this *used* to matter is gone: `pos` once fed the room
	// version, so taking "now" refused every room's senders once for a change
	// that never happened. Since /docs/design/keys/room-device-version.md §4.2 became a hash
	// over `seq-hash`, `pos`
	// does not reach the room version at all.
	let version = DeviceVersion {
		seq: 1,
		hash: self.get_hash_or_unhashable(user_id).await,
		pos: self.find_last_key_change_position(user_id).await,
	};
	self.db
		.userid_wbfdeviceversion
		.put(user_id, Json(&version));

	Ok(version)
}

/// Moves the account's device version: the one place it moves, called from
/// `users::mark_device_key_update` after the keys are written.
///
/// Args:
///     user_id: whose keys changed, example: "@bob:localhost"
///     pos: the position `mark_device_key_update` took for this change
/// Return:
///     DeviceVersion  the new version, always a step forward: keys that
///     cannot be hashed get `UNHASHABLE` rather than a version that stayed.
#[implement(Service)]
pub async fn bump_device_version(&self, user_id: &UserId, pos: u64) -> DeviceVersion {
	let _user_guard = self.user_locks.lock(user_id).await;

	let seq = match self.find_stored_version(user_id).await {
		| Ok(stored) => stored.seq.saturating_add(1),
		| Err(e) if e.is_not_found() => 1,
		// Still forward: `pos` moves on every change of every account, so it
		// is above any `seq` this account reached.
		| Err(e) => {
			error!(%user_id, "unreadable device version, restarting from the position: {e}");
			pos
		},
	};

	// 🚨 A version that did not move would let a client that saw the old keys
	// through; one that moved with a placeholder only costs it a refetch.
	let version = DeviceVersion {
		seq,
		hash: self.get_hash_or_unhashable(user_id).await,
		pos,
	};
	self.db
		.userid_wbfdeviceversion
		.put(user_id, Json(&version));

	// In this order: an entry computed from the old position sees the counter
	// move and is not kept, and the entries already kept are removed.
	self.device_changes.fetch_add(1, Ordering::SeqCst);
	// Both lists, because a room counts this account when it is joined **or**
	// when it is invited and the room's history is visible to invitees
	// (/docs/design/keys/invite-key-scope.md §8.2 ③).
	let joined: Vec<OwnedRoomId> = self
		.services
		.state_cache
		.rooms_joined(user_id)
		.map(ToOwned::to_owned)
		.collect()
		.await;
	let invited: Vec<OwnedRoomId> = self
		.services
		.state_cache
		.rooms_invited(user_id)
		.map(ToOwned::to_owned)
		.collect()
		.await;
	{
		// 🔴 Deliberately over-inclusive: every invited room is invalidated
		// whatever its visibility. Dropping an entry that did not need it costs
		// one recomputation; keeping one that did is a stale room version
		// served to a client, so the two mistakes are not worth the same.
		let mut room_versions = self.room_versions.write().expect("room versions lock poisoned");
		for room_id in joined.iter().chain(invited.iter()) {
			room_versions.remove(room_id);
		}
	}

	// Still under the account's lock, so two changes of one account are
	// announced in the order they were made (/docs/design/keys/room-device-version.md §6).
	self.announce_device_change(user_id, &version, joined, invited)
		.await;

	version
}

/// F3 (/docs/design/keys/room-device-version.md §6): tells the connections that declared device
/// versions and listen
/// to a room `user_id` is in that the account's devices changed, with each
/// such room's new version. Only the rooms somebody would be told about are
/// computed; a room whose version cannot be computed is left out, and the
/// send check (F4) still guards it.
///
/// Args:
///     user_id: whose devices changed, example: "@bob:localhost"
///     version: the account's new version
///     joined: the rooms the account has joined
///     invited: the rooms it is only invited to -- each one is announced only
///         when that room's `history_visibility` counts an invite, because only
///         then is the account part of the room's key scope
///         (/docs/design/keys/invite-key-scope.md §2)
#[implement(Service)]
async fn announce_device_change(
	&self,
	user_id: &UserId,
	version: &DeviceVersion,
	joined: Vec<OwnedRoomId>,
	invited: Vec<OwnedRoomId>,
) {
	let streams = &self.services.streams;
	let mut room_versions = Vec::new();
	let rooms = joined
		.into_iter()
		.map(|room_id| (room_id, false))
		.chain(invited.into_iter().map(|room_id| (room_id, true)));
	for (room_id, only_invited) in rooms {
		if !streams.is_listened_by_device_versions(&room_id) {
			continue;
		}
		// ⚠️ The exact side of §8.2 ③: an invite-only room hears about this
		// account only while its visibility counts invites. The listener check
		// above comes first so a room nobody is listening to costs no state
		// read at all.
		if only_invited {
			let Ok(shortstatehash) = self
				.services
				.state
				.get_room_shortstatehash(&room_id)
				.await
			else {
				continue;
			};
			let visibility = self
				.services
				.state_accessor
				.get_history_visibility(shortstatehash)
				.await;
			if !is_membership_counted(&MembershipState::Invite, &visibility) {
				continue;
			}
		}
		match self.get_room_device_version(&room_id).await {
			| Ok(room_version) => room_versions.push((room_id, room_version)),
			| Err(e) => debug_warn!(%room_id, "no room version to announce a device change with: {e}"),
		}
	}

	if !room_versions.is_empty() {
		streams.push_device_changed(user_id, &version.to_wire(), &room_versions);
	}
}

/// The room's device version (/docs/design/keys/room-device-version.md §4.1), cached by the room
/// state it came from.
///
/// Args:
///     room_id: example: "!r:localhost"
/// Return:
///     Result<u64>  the hash of /docs/design/keys/room-device-version.md §4.1, example: 81234;
/// Err when the room has no
///     state, or a counted member event's state_key is not a user id.
#[implement(Service)]
pub async fn get_room_device_version(&self, room_id: &RoomId) -> Result<u64> {
	let shortstatehash = self
		.services
		.state
		.get_room_shortstatehash(room_id)
		.await?;

	let cached = self
		.room_versions
		.read()
		.expect("room versions lock poisoned")
		.get(room_id)
		.copied();
	if let Some((computed_from, version)) = cached
		&& computed_from == shortstatehash
	{
		return Ok(version);
	}

	let device_changes_before = self.device_changes.load(Ordering::SeqCst);
	let member_events: Vec<_> = self
		.services
		.state_accessor
		.state_full_pdus(shortstatehash)
		.ready_filter(|pdu| *pdu.kind() == TimelineEventType::RoomMember)
		.collect()
		.await;
	let visibility = self
		.services
		.state_accessor
		.get_history_visibility(shortstatehash)
		.await;
	let version = self
		.compute_room_device_version(&member_events, &visibility)
		.await?;

	if self.device_changes.load(Ordering::SeqCst) == device_changes_before {
		self.room_versions
			.write()
			.expect("room versions lock poisoned")
			.insert(room_id.to_owned(), (shortstatehash, version));
	}

	Ok(version)
}

/// /docs/design/keys/room-device-version.md §4.1: a hash over who currently
/// holds this room's keys.
///
/// Counted: every `join`, `leave` and `ban` member of the room **state**, plus
/// the `invite` members when the room's `history_visibility` is not `joined`
/// (/docs/design/keys/invite-key-scope.md §2). Of those, the ones that carry a
/// device version are `join` and the counted `invite` --
/// see `carries_device_version`.
///
/// 🚨 **A hash, not the largest position, and that is the whole point.** The
/// only comparison anywhere is `expected != room_device_version`
/// (`api/client/send.rs`): nothing ever orders these numbers. A maximum was
/// only ever an *indirect* way of saying "the set changed", and it had a hole
/// — take the largest of a set and the largest can fall when a member leaves
/// the set. `leave` → re-`invite` did exactly that: the leave is replaced in
/// the room state by an invite, which was not counted at the time, so the contribution that
/// was holding the maximum up vanished and the version fell back to a value a
/// client may still be holding. It would then pass the gate with a stale
/// member list and send the room key to someone who had left — the very leak
/// /docs/design/keys/room-device-version.md §4.2 reasoned about, through a door that reasoning
/// missed (external review
/// 2026-09-29). A hash cannot fall back: a different set is a different value.
///
/// 📎 This is what the per-account device version has always done, and the
/// input here is the same string clients are given in `/members`
/// (`DeviceVersion::to_wire`), so the value is a fingerprint of exactly what
/// the client saw.
///
/// The framing follows `device_keys_hash`: sort, then length-prefix every item
/// so that no two different sets can concatenate to the same bytes.
///
/// Args:
///     member_events: every `m.room.member` event of one room state, the one
///       the caller also answers from (`/members` reads it once for both)
///     visibility: that room's `m.room.history_visibility`, read from the same
///       state as `member_events`, example: HistoryVisibility::Shared
/// Return:
///     Result<u64>  example: 9843172550163464192; Err for a member event
///     without readable content, rather than a version that skipped it.
#[implement(Service)]
pub async fn compute_room_device_version<E: Event>(
	&self,
	member_events: &[E],
	visibility: &HistoryVisibility,
) -> Result<u64> {
	let mut items: Vec<(String, Vec<u8>)> = Vec::new();

	for event in member_events {
		let content: RoomMemberEventContent = event.get_content()?;
		if !is_membership_counted(&content.membership, visibility) {
			continue;
		}

		let member = event
			.state_key()
			.and_then(|key| UserId::parse(key).ok())
			.ok_or_else(|| err!(Database("member event {} has no user", event.event_id())))?;

		// The membership itself is in the item, so a user moving between two
		// counted states (`join` → `leave`, `leave` → `ban`) changes the hash
		// even though the same user is still in the set.
		// `leave` and `ban` carry none -- they hold no key any more, they only
		// have to make the set look different
		// (/docs/design/keys/room-device-version.md §4.1). 📎 The same predicate
		// `/members` uses, so the hash is over exactly the strings a client is
		// shown (§4.1's "client 自己重算得出來").
		let mut item = content.membership.to_string().into_bytes();
		if carries_device_version(&content.membership, visibility) {
			item.push(0xFF);
			item.extend_from_slice(
				self.get_device_version(&member)
					.await?
					.to_wire()
					.as_bytes(),
			);
		}
		items.push((member.as_str().to_owned(), item));
	}

	to_room_version_hash(items)
}

/// The set-to-number half of [`Service::compute_room_device_version`], kept
/// separate so it can be tested without `Services` — and the property worth
/// testing is exactly here: **a different set is a different number**.
///
/// Args:
///     items: one `(user_id, membership ‖ device version)` pair per counted
///         member, in any order, example: `[("@a:l", b"join\xFF3-abc")]`
/// Return:
///     Result<u64>  the first eight bytes of the SHA-256, big-endian; Err only
///     for an item too large to length-prefix.
fn to_room_version_hash(mut items: Vec<(String, Vec<u8>)>) -> Result<u64> {
	items.sort_by(|left, right| left.0.cmp(&right.0));

	// Length-prefixed like `device_keys_hash`: without it `("ab", "c")` and
	// `("a", "bc")` would frame to the same bytes.
	let mut framed: Vec<u8> = Vec::new();
	for (user, item) in items {
		for part in [user.as_bytes(), item.as_slice()] {
			let len = u32::try_from(part.len()).map_err(|_| err!("a member item too large to hash"))?;
			framed.extend_from_slice(&len.to_be_bytes());
			framed.extend_from_slice(part);
		}
	}

	let digest = sha256::hash(&framed);
	let head: [u8; 8] = digest
		.get(..8)
		.and_then(|bytes| bytes.try_into().ok())
		.ok_or_else(|| err!("sha256 is shorter than eight bytes"))?;

	Ok(u64::from_be_bytes(head))
}

/// Whether a member at this `membership` is inside the room's key scope.
///
/// `join`, `leave` and `ban` always are -- the first holds the key, the other
/// two say the set shrank. `invite` is **the room's own answer to "may this
/// person read what is said here"**: with `history_visibility` anything but
/// `joined`, an invited member reads the messages sent while they were invited
/// once they join, so those keys are theirs (/docs/design/keys/invite-key-scope.md §2).
/// `knock` never counts: nobody has agreed to let that person in.
///
/// ⚠️ A `history_visibility` this server does not recognise counts the invite,
/// the same way matrix-sdk's `share_room_key` does (`Joined` is the only value
/// that narrows the set). An unknown value is not a promise that the room is
/// closed, and the two implementations have to agree or the same room gets two
/// different recipient sets.
///
/// Args:
///     membership: example: MembershipState::Invite
///     visibility: the room's `m.room.history_visibility`, example:
///         HistoryVisibility::Shared
/// Return:
///     bool  true for `join`/`leave`/`ban`; for `invite` only when `visibility`
///     is not `joined`; false for `knock` and anything else.
#[must_use]
pub fn is_membership_counted(membership: &MembershipState, visibility: &HistoryVisibility) -> bool {
	match membership {
		| MembershipState::Join | MembershipState::Leave | MembershipState::Ban => true,
		| MembershipState::Invite => *visibility != HistoryVisibility::Joined,
		| _ => false,
	}
}

/// Whether this member's event carries their device version.
///
/// 🚨 **Not the same question as `is_membership_counted`**, and one predicate
/// for both was wrong: that one answers "does this member change the hash",
/// which `leave` and `ban` do -- they are how the set is seen to shrink. This
/// one answers "**are keys sent to this member's devices**", which they are
/// not. Sharing the first predicate put a device version on every `leave` and
/// `ban` in `/members`, and a client reading the field for what it means would
/// have sent room keys to people who were kicked (#137, 審查者 oliver 與 rumia).
///
/// Args:
///     membership: example: MembershipState::Invite
///     visibility: the room's `m.room.history_visibility`, example:
///         HistoryVisibility::Shared
/// Return:
///     bool  true for `join`, and for an `invite` the room's visibility counts;
///     false for `leave`, `ban`, `knock` and anything else.
#[must_use]
pub fn carries_device_version(
	membership: &MembershipState,
	visibility: &HistoryVisibility,
) -> bool {
	matches!(membership, MembershipState::Join | MembershipState::Invite)
		&& is_membership_counted(membership, visibility)
}

#[implement(Service)]
async fn find_stored_version(&self, user_id: &UserId) -> Result<DeviceVersion> {
	self.db
		.userid_wbfdeviceversion
		.get(user_id)
		.await
		.deserialized()
}

/// The last `(user, position)` row `mark_device_key_update` wrote for this
/// account, or 0 when it never wrote one.
#[implement(Service)]
async fn find_last_key_change_position(&self, user_id: &UserId) -> u64 {
	type KeyChange<'a> = (&'a str, u64);

	let newest_first = self
		.db
		.keychangeid_userid
		.rev_keys_from(&(user_id.as_str(), u64::MAX))
		.ignore_err()
		.ready_take_while(|(prefix, _): &KeyChange<'_>| *prefix == user_id.as_str())
		.map(|(_, position): KeyChange<'_>| position);

	pin!(newest_first).next().await.unwrap_or(0)
}

/// `device_keys_hash` of what `/keys/query` would show anyone: the master
/// and self-signing keys with only the owner's signatures, and the keys of
/// every device that has uploaded some.
///
/// 🚨 Only a key that is not there is left out. A read that fails, or a
/// stored key that is not JSON, fails the whole hash: a hash of the keys that
/// happened to be readable would look like a fingerprint of the account and be
/// one of something else (PR #73 review).
#[implement(Service)]
async fn hash_current_keys(&self, user_id: &UserId) -> Result<String> {
	let users = &self.services.users;
	let only_own_signatures = |_: &UserId| false;

	let master_key = to_found_or_none(
		users
			.get_master_key(None, user_id, &only_own_signatures)
			.await,
	)?
	.map(|raw| to_key_json(raw.json()))
	.transpose()?;
	let self_signing_key = to_found_or_none(
		users
			.get_self_signing_key(None, user_id, &only_own_signatures)
			.await,
	)?
	.map(|raw| to_key_json(raw.json()))
	.transpose()?;

	let device_ids: Vec<OwnedDeviceId> = users
		.all_device_ids(user_id)
		.map(ToOwned::to_owned)
		.collect()
		.await;
	let mut device_keys = Vec::with_capacity(device_ids.len());
	for device_id in device_ids {
		// A device that never uploaded keys is not in /keys/query either.
		if let Some(raw) = to_found_or_none(users.get_device_keys(user_id, &device_id).await)? {
			device_keys.push((device_id, to_key_json(raw.json())?));
		}
	}

	device_keys_hash(user_id, master_key.as_ref(), self_signing_key.as_ref(), &device_keys)
}

/// Args:
///     read: a key read, example: `Err(NotFound)` for an account with no
///       master key
/// Return:
///     Result<Option<T>>  Some for a key, None only when it is not there; any
///     other error stays an error.
fn to_found_or_none<T>(read: Result<T>) -> Result<Option<T>> {
	match read {
		| Ok(found) => Ok(Some(found)),
		| Err(e) if e.is_not_found() => Ok(None),
		| Err(e) => Err(e),
	}
}

/// Return:
///     Result<Value>  the stored key as JSON; Err when it is not JSON.
fn to_key_json(raw: &serde_json::value::RawValue) -> Result<Value> {
	serde_json::from_str(raw.get()).map_err(|e| err!(Database("a stored key is not JSON: {e}")))
}

/// For the version's hash: the fingerprint, or `UNHASHABLE` when the keys
/// cannot be read or hashed, so the version is still written and still moves.
#[implement(Service)]
async fn get_hash_or_unhashable(&self, user_id: &UserId) -> String {
	self.hash_current_keys(user_id)
		.await
		.unwrap_or_else(|e| {
			error!(%user_id, "keys that cannot be hashed: {e}");
			UNHASHABLE.to_owned()
		})
}

#[cfg(test)]
mod tests {
	use ruma::events::room::{history_visibility::HistoryVisibility, member::MembershipState};

	use tuwunel_core::err;

	use super::{
		DeviceVersion, carries_device_version, is_membership_counted, to_found_or_none,
		to_room_version_hash,
	};

	/// 🚨 PR #73 review: only a key that is not there may be left out of the
	/// hash. A read that failed any other way must not look like "no key",
	/// or the hash is taken over whatever happened to be readable.
	#[test]
	fn only_a_missing_key_is_left_out_and_every_other_failure_stays_a_failure() {
		assert_eq!(to_found_or_none(Ok(7)).ok(), Some(Some(7)));
		assert_eq!(to_found_or_none::<u8>(Err(err!(Request(NotFound("no master key"))))).ok(), Some(None));

		assert!(to_found_or_none::<u8>(Err(err!(Database("the row could not be read")))).is_err());
		assert!(to_found_or_none::<u8>(Err(err!("anything else"))).is_err());
	}

	/// The whole rule of /docs/design/keys/invite-key-scope.md §2 in one table:
	/// four visibilities by four memberships. 🔴 The row that matters is
	/// `invite`: it is the only one the visibility moves, and getting it wrong
	/// either hands room keys to somebody the room never let read (too wide) or
	/// leaves a joining member with history they cannot open (too narrow).
	#[test]
	fn the_visibility_decides_only_the_invited_member() {
		let visibilities = [
			(HistoryVisibility::Joined, false),
			(HistoryVisibility::Invited, true),
			(HistoryVisibility::Shared, true),
			(HistoryVisibility::WorldReadable, true),
		];

		for (visibility, invite_counts) in visibilities {
			for always in [MembershipState::Join, MembershipState::Leave, MembershipState::Ban] {
				assert!(
					is_membership_counted(&always, &visibility),
					"{always} is in the key scope whatever the visibility, and {visibility:?} changed it"
				);
			}

			assert_eq!(
				is_membership_counted(&MembershipState::Invite, &visibility),
				invite_counts,
				"an invite under {visibility:?} should count: {invite_counts}"
			);

			assert!(
				!is_membership_counted(&MembershipState::Knock, &visibility),
				"knocking is nobody agreeing to let that person in, and {visibility:?} does not change it"
			);

			// 🔴 The second column, and the one this PR first got wrong: being
			// counted and being sent keys are different questions. `leave` and
			// `ban` are counted -- that is how the set is seen to shrink -- and
			// they must carry no device version, or a client reading the field
			// for what it means sends room keys to people who were kicked
			// (#137, 審查者 oliver 與 rumia).
			assert!(carries_device_version(&MembershipState::Join, &visibility));
			assert_eq!(
				carries_device_version(&MembershipState::Invite, &visibility),
				invite_counts,
				"an invite carries a device version exactly when it is counted, under {visibility:?}"
			);
			for never in [MembershipState::Leave, MembershipState::Ban, MembershipState::Knock] {
				assert!(
					!carries_device_version(&never, &visibility),
					"{never} holds no room key, so it carries no device version ({visibility:?})"
				);
			}
		}
	}

	/// ⚠️ A visibility this server does not know counts the invite, because an
	/// unrecognised value is not a promise that the room is closed -- and
	/// because matrix-sdk's `share_room_key` narrows on `Joined` alone, so the
	/// two implementations would otherwise build different recipient sets for
	/// the same room.
	#[test]
	fn an_unknown_visibility_counts_the_invite_like_matrix_sdk_does() {
		let custom = HistoryVisibility::from("org.example.something_new");

		assert!(is_membership_counted(&MembershipState::Invite, &custom));
		assert!(!is_membership_counted(&MembershipState::Knock, &custom));
	}

	/// 🚨 The regression the hash exists for (external review 2026-09-29).
	/// Bob joins, leaves, is re-invited — and a re-invite drops him out of the
	/// counted set entirely, because `invite` is not counted. Under the old
	/// "largest position" rule that made the number **fall back** to what it
	/// had been before he left, so a client still holding that number passed
	/// the gate with a member list that still had Bob in it, and sent him the
	/// room key after he had left.
	///
	/// ⭐ The assertion is not "it goes up" — nothing orders these numbers
	/// (`send.rs` only ever asks `!=`). It is that **no two of the three sets
	/// share a value**, which is the property a maximum could not give.
	#[test]
	fn a_re_invite_cannot_bring_back_an_earlier_room_version() {
		let others = || ("@alice:l".to_owned(), b"join\xFF7-aaaaaaaaaa".to_vec());

		let bob_joined = to_room_version_hash(vec![others(), ("@bob:l".to_owned(), b"join\xFF3-bbbbbbbbbb".to_vec())]).expect("hashes");
		let bob_left = to_room_version_hash(vec![others(), ("@bob:l".to_owned(), b"leave".to_vec())]).expect("hashes");
		// Re-invited: `invite` is not counted, so Bob is simply absent.
		let bob_reinvited = to_room_version_hash(vec![others()]).expect("hashes");

		assert_ne!(bob_joined, bob_left, "leaving must change the room version");
		assert_ne!(bob_left, bob_reinvited, "a re-invite must change it again");
		assert_ne!(
			bob_joined, bob_reinvited,
			"a re-invite must not land back on the value from before Bob left"
		);
	}

	#[test]
	fn the_order_members_arrive_in_does_not_change_the_room_version() {
		let a = ("@alice:l".to_owned(), b"join\xFF1-aaaaaaaaaa".to_vec());
		let b = ("@bob:l".to_owned(), b"join\xFF2-bbbbbbbbbb".to_vec());

		assert_eq!(
			to_room_version_hash(vec![a.clone(), b.clone()]).expect("hashes"),
			to_room_version_hash(vec![b, a]).expect("hashes")
		);
	}

	/// 📎 Why every part is length-prefixed: without it these two different
	/// sets would frame to the same bytes.
	#[test]
	fn a_user_and_their_item_cannot_run_together() {
		assert_ne!(
			to_room_version_hash(vec![("@ab:l".to_owned(), b"join".to_vec())]).expect("hashes"),
			to_room_version_hash(vec![("@a".to_owned(), b"b:ljoin".to_vec())]).expect("hashes")
		);
	}

	#[test]
	fn the_wire_form_is_seq_dash_hash() {
		let version = DeviceVersion { seq: 3, hash: "810b7c3be4".to_owned(), pos: 81234 };

		assert_eq!(version.to_wire(), "3-810b7c3be4");
	}
}
