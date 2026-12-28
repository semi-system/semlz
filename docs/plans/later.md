# Later

Wanted by the user, but only after every basic function is there (decided on 2026-12-27).

## End-to-end encrypted conversations

More is known since: see [the plan](2026-12-28-m8-the-last-four.md).


They are recognized, and a line in place of each message says that they cannot be read. More is not possible with what is known (looked up on 2026-12-27):

- The service has hosts of their own for them, `chat_e2e` and `group_e2e` in the list of addresses, and settings under `e2ee` in the answer to signing in. Messages have `isE2EE: 1`.
- No other project says how keys are made, exchanged or kept; those we know send everything with `isE2EE: 0` and only know addresses for telling that something was seen (`/api/e2ee/pc/t/message/seen`).
- Keys belong to devices, so a mistake could make messages unreadable on the phone as well. Nothing is tried without the user, and only between two accounts made for testing.

The next step would be to record what arrives when somebody writes to the test account in such a conversation.

## Backups of the official client for computers

Semlz reads and writes files of its own (`crates/im-store/src/backup.rs`). Those of the official client, `.zl.zip`, are known in outline (looked up on 2026-12-28, nothing of it tried):

- A TAR archive in AES-256-CBC, without anything that would show a change. The key is the SHA-256 of an internal text of 32 characters that belongs to the account; the vector is `zie` and its first 13 characters.
- Inside, `<user id>/…/<user id>_zmessage.zdb` has one message per line as JSON, and other `.zdb` files the conversations.
- That text is only known from inside the running official client, where others read it with a debugger. Semlz does not do that. Whether it is among what signing in answers has to be checked with a real file.

## Others

- A choice to show a map inside place messages, off by default, because the map service learns the place.
- Pictures of the screen on Wayland come from the desktop's portal. That was only tried with a stand-in for the desktop, not yet with a real one.

## Reporting someone

The official card of a person also offers to report them. It would be `POST /api/report/abuse-v2`, which cannot be tried without accusing somebody.

## Smaller things that were tried

- When someone was last online: `GET /api/social/profile/lastOnline {uid, conv_type: 1, imei}` answers, but said 0 for everyone asked (2026-12-27), so what a real time looks like is unknown.
  `/api/social/friend/onlines` is gone (404).
- Where the account is signed in: `GET /api/devices/linked {imei}` of the service `aext` only gives a sealed identity and an empty list of companions, nothing that could be shown.
- Prepared texts with a picture are left out of the list, because only words can be put into what is being written.
