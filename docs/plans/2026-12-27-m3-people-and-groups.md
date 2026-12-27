# Milestone 3: people and groups

**Goal:** everything that has to do with friends and groups can be done without the phone. The design is in [the specification](../specs/2026-12-26-semlz-client-design.md).

**What is there already:** the list of friends and groups with their names and pictures, members of a group, several accounts at the same time, reminders in groups. Sending into groups was
checked in a group made for testing on 2026-12-27.

## Rules for this milestone

- Whatever others notice (requests, invitations, removing someone, leaving) happens after one clear press on a button that says so. What cannot be taken back takes a second press.
- The server decides what someone may do in a group. Semlz hides what it knows to be forbidden and shows a plain sentence if the server refuses anyway.
- Lists are asked for when they are looked at, and again when a control frame says that they changed. Nothing is asked for at regular intervals.
- Every new address gets a sample in `contract/`. Requests that others would notice are only tried between the user's own accounts and in the group for testing.

## Task 1: people

`im_model::{Person, Standing, FriendRequest}`; `im_contacts::people::{find_by_phone, profile, standing, requests, act, FriendAct}`;
`Engine::{find_person, load_person, load_friend_requests, befriend}`; `Change::Contacts` also when requests change.

- [x] `find_by_phone` writes `0…` as `84…`, and tells "nobody, or does not want to be found" (code 216) from a failure.
- [x] Received requests are entries of `recommendsv2/list` with `recommType` 2; `requested/list` has those that we sent.
- [x] Control frames with `act_type: "fr"` load the friends again.
- [x] Own names for friends (`/api/alias/…`) win over theirs, everywhere.

## Task 2: people in the interface

`PersonCard` (picture, both names, buttons for what is possible), the page "Friends" with the parts friends, requests and groups, and a search by phone number.

- [x] A number in the search of the page finds a person after Enter, never while it is being typed: the server counts such questions.
- [x] The card opens from a name or picture in a conversation, a contact card, and the list.
- [x] Received requests are counted on the button of the page.

## Task 3: groups

`im_model::{GroupInfo, Role}`; `im_contacts::groups::{info, act, GroupAct, create, link}`; `Engine::{load_group, group_act, create_group}`.

- [x] A side panel with members and their roles, pictures and files of the conversation, reminders and settings.
- [x] Creating a group, adding and removing people, renaming, a picture, deputies, handing it over, leaving, dissolving.
- [x] The link for joining: switching it on and off, copying it, and joining with one after a look at the group.
- [x] The card of a person and the panel beside the messages follow the official client: cover, facts, groups in common; pictures, files and links of the conversation.
- [x] Addresses in texts can be clicked. Links to groups open here, after a look at the group.
- [ ] What only an owner or a deputy can do was tried against the fake server only. `try_group` does the rest in a group that belongs to the account.

## Task 4: polls and notes of a group

`im_model::{Poll, PollRules, Note, BoardItem}`; `im_chat::{board, create_poll, poll, vote, add_option, close_poll, save_note}`; `Engine::{load_board, load_poll, board_act}`.

- [x] A poll is a message whose answers are loaded when it is shown, and again when the group hears of a change. What was done to it is a notice.
- [x] Several answers, answers by everyone, hidden names, hidden results, and an end; closing takes a second press.
- [x] The board of a group lists polls and notes. Both were tried at the real service.

## Task 5: videos are sent as videos

- [x] First picture, size and length come from `im-codec`; what cannot be read goes as a file, as today.

## Task 6: history

- [x] Studied: the server refuses older messages of groups, at both addresses known for them. Everything comes from the phone, which is [a plan of its own](2026-12-27-history-from-the-phone.md).

## Task 7: rows of messages become cheaper

- [x] Tried and measured: making the rarer parts of a row only when they are needed changes nothing that can be seen among the differences between runs, so it was undone. Work per frame, p95, is 3.1 to 4.1 ms
  at 60 Hz without late frames; memory in the tray is 58 to 64 MB. The numbers are in [baseline.md](../performance/baseline.md).

## Definition of done

As in milestone 2: tests for each function, tried at the real service as far as the rules above allow, budgets measured again.
