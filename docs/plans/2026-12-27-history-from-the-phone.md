# History from the phone

**Goal:** who signs in on a new computer sees what was written before. The form of everything is in [transfer.md](../protocol/transfer.md).

**Why on its own:** the server gives no history. `/api/group/history` answered with 404, and `/api/cm/getrecentv2` with code 604 for a small group and for one's own notes (2026-12-27). The
phone has everything, but someone has to agree there, so it can only be tried together with the user.

- [ ] `im-crypto`: keys, agreement, XEdDSA, the two ciphers. Tested against a sender written in the test, damaged pieces included.
- [ ] `im-chat::transfer`: asking, statuses, batches, reading; the test server plays the phone, also one that says no, is busy, or falls silent.
- [ ] `im-store`: older messages go in without counting as new, those that are there already stay as they are, and what was cleared or hidden here does not return.
- [ ] A page in the settings and an offer after the first sign-in: how far back, what the phone waits for, how much has arrived, and a way to stop. Nothing is asked for without a click.
- [ ] Tried with the user's phone.
