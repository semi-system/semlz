# Conversations

Every request uses the envelope of "After signing in". Ids of users and groups are long integers: keep them as text.

## Friends

`GET {profile}/api/social/friend/getfriends` **[agreed]** The service is `profile`; asking `friend` gives 404.
**[live, 2026-12-26]**

```json
{"incInvalid": 1, "page": 1, "count": 20000, "avatar_size": 160, "actiontime": 0, "imei": "<device_id>"}
```

Answers with an array, or an object that has `friends`. Each entry: `userId`, `displayName` (the name we gave them), `zaloName`,
`avatar`. The name to show is `displayName`, or `zaloName` if that is empty.

## Groups

1. `GET {group}/api/group/getlg/v4`, without `params`. Returns `gridVerMap`: group id → version. **[agreed]**
2. `POST {group}/api/group/getmg-v2` with `{"gridVerMap": "{\"2000001\":0}", "imei": "<device_id>"}`. `gridVerMap` is JSON as
   **text**; with version 0 for every group the server always sends all details. **[agreed]**
3. Returns `gridInfoMap` (group id → `name`, `avt`, `totalMember`…) and `removedsGroup` (ids of groups we have left).

Send at most 50 groups per request. How many the server accepts at once: **[unclear]**

## Latest messages

`GET {conversation}/api/preloadconvers/get-last-msgs` with `{"threadIdLocalMsgId": "{}", "imei": "<device_id>"}`; the first value is JSON
as text. **[live]** Returns `msgs` and `groupMsgs`, in the same form as messages over the socket.

A computer that has just signed in gets an empty list, and its queues are empty as well: older history only comes by syncing with
the phone. Messages sent from this computer are there the next time. **[live, 2026-12-26]**

What is returned is not always the latest message of a busy group **[one source]**, so it is only used to fill the list at first.

## Older messages

The server gives none. `/api/group/history` answers with HTTP status 404, and `/api/cm/getrecentv2` with code 604 **[live]**, although reference projects call both. The older history is only on
the phone: see [transfer.md](transfer.md).

## Members of a group

1. `getmg-v2` for that group returns `gridInfoMap[id].memVerList`: an array of `"<user id>_<version>"`. **[agreed]**
2. `POST {profile}/api/social/group/members` with `{"friend_pversion_map": ["<user id>_0", …]}`, at most 50 people at a time, returns
   `profiles`: user id → `displayName, zaloName, avatar`. **[one source: zalux-r]**

## When friends were here

`getfriends` gives `lastActionTime` in ms for every friend, whatever our own `show_online_status` is. Semlz only reads it, and never
sends `/api/social/profile/ping` or `deactive`, which tell others about us. **[live, 2026-12-28]**

## What is gone

These are known from older descriptions and answer with HTTP status 404 **[live, 2026-12-28]**:

- `/api/social/friend/onlines`, `/api/social/friend/active-pcweb`
- `/api/social/friend/getclosedfriends`, `/api/friend/closefr/update`: there are no close friends any more
- `/api/group/analyse`, `/api/suggestconvers/list`, `/api/message/get_backupmsginfo`

Tasks for people (`/api/board/personal/…` of the service `boards`) are switched off as a whole: that server answers with code -69
to everything, also to addresses that never existed. **[live, 2026-12-28]**
