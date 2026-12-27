# History from the phone

**Goal:** who signs in on a new computer sees what was written before. The form of everything is in [transfer.md](../protocol/transfer.md).

**Why on its own:** the server gives no history. `/api/group/history` answered with 404, and `/api/cm/getrecentv2` with code 604 for a small group and for one's own notes (2026-12-27). The
phone has everything, but someone has to agree there, so it can only be tried together with the user.

- [x] `im-crypto`: keys, agreement, XEdDSA, the two ciphers. Tested with known answers and against a sender written in the test, damaged pieces included.
- [x] `im-chat::transfer`: asking, statuses, batches, reading; the test server plays the phone, also one that says no, is busy, or falls silent.
- [x] `im-store`: older messages go in without counting as new, those that are there already stay as they are, and what was cleared or hidden here does not return.
- [x] A page in the settings and an offer after the first sign-in: how far back, what the phone waits for, how much has arrived, and a way to stop. Nothing is asked for without a click.
- [x] The phone of the test account was reached on 2026-12-27 and asked its owner to agree. The cipher opens what the library of the official client has sealed, with values recorded by another project.
- [x] Tried to the end with the user's phone: 411 messages of 17 conversations in three seconds, four of them of a kind that cannot be shown.
- [x] Phones with Android, which hand over one archive instead (2026-12-28). Tested with an archive made by the test server; the turning of numbers was seen live.
- [ ] Tried with a real phone with Android.
