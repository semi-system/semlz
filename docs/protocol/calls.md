# Calls

Written after the notes of other projects about version 26 of the official client. **[live, 2026-12-28]** A phone has called us, once with sound and once with its picture as well, and both worked as it is written here:
registering at the relay, sound in both directions of the packets, reports, answering, pictures with payload types 97 and 98, and asking for a whole picture. A phone that we have called picked up and was heard as well, and asked for some of our packets again.
Not seen by us yet: HEVC, our own picture, and what our own sound is like at the other end, because there was neither a camera nor a microphone.

## Packets to and from the relay

UDP. The relay's own numbers are little endian. A request is

```text
byte 0      1 for a request, 2 for an answer
byte 1      0x7E where somebody registers (0x7F also in answers), otherwise 1
byte 2–5    0
byte 6–9    number of an echo, otherwise 0
byte 10–13  our short id, which the answer to `requestcall` tells as `fromId`
byte 14–17  the token, or the call
byte 18–19  command
byte 20     part of the command
```

| Command | Part | Behind the header |
|---|---|---|
| 11 register, who calls; 12 who is called | 2 | call, id of the other, length in two bytes, session |
| 2 ping | 1 | length in two bytes, session. Has the token |
| 5 echo | 0 | length in two bytes, a time as text. The ids are always `0x003E9765` and `0x012F833C` |
| 32 during a call | 9 hang up | length in **four** bytes, session. Has the call where the token was |

The answer to registering has a result in four bytes behind the header. 0 is good, and then come the call, the token, and our own address as `address|port` with its length in two bytes. −106 means a wrong
call or role. An echo comes back unchanged.

## Sound

RTP version 2, payload type 112, Opus with 16 kHz, one channel and 20 ms, so the time goes up by 320. An extension `BE DE 00 01 51 xx xx 00` counts all packets that we send. Going out, `03` and the token stand
before it, coming in only `04`. Reports (RTCP) have `05` and the token. `0D`, `0E` and `0F` are the same for pictures. Which reports come in with a token is not certain, so we look for the place where a
report begins that is as long as it says.

## Pictures

RTP as well, with a time that goes up by 90,000 a second, and numbers of their own beside those of the sound. Only the number in the extension is shared by both. Payload type 97 is H.264 that says what
has changed, 98 a whole picture together with what is needed to read it; 122 and 121 are the same for HEVC. The content has the form of Annex B. Up to 1140 bytes go into one packet as they are. More are cut
up, and two bytes stand before each piece: `1C 80` the first, `1C 00` those between, `1C 40` the last. The packet that ends a picture is marked, but not by everybody.

## Reports

The other side expects a sender report every few seconds; without one it shows a bad connection. It asks for lost packets with type 205, format 1.

Five times a second we tell it by type 205, format 15 (transport-wide congestion control), which numbers of the extension have come and when, in the reports about the sound. A phone only sends its picture with a higher
rate once it knows how fast the way is: without this, one sent 8 or 9 pictures a second over a way that lost nothing, and with it 24. **[live, 2026-12-28]** To find out, it also sends packets of payload type 100, which have the numbers
of pictures and nothing to see.

`srtpMode` is 0 in everything that was seen: the sound is not encrypted on its way to the relay or there.

## Asking, ringing, answering

See `contract/http/voice_call`. What the other side does comes over the socket as a control with `act_type: "voip"`. `data` is JSON in a text, and `params` in it once more.

| `act` | Means |
|---|---|
| `request` | Somebody calls. `uidN` is their long id, `uidFrom` and `uidTo` the short ones. `params` has the session, the relays and what they can do |
| `ring_ring` | It rings at the other side |
| `answer` | `status` 0: picked up, and `params.rtpSerIp` names the relay. 5 comes at the very beginning and means nothing. Others are a refusal |
| `cancel`, `end_call` | It is over |
| `mute_audio` | `type` 1: the other side has turned its microphone off, 0: on again. **[one source]** |
| `onoff_camera` | `type` 0: its camera is off, 1: on. **[one source]** |

Calls that we make on another device are told to us as well, as `request` with ourselves in `uidN`. An invitation older than a minute was meant for somebody who was here then.

**An invitation is written by whoever calls, relays included.** Talking to a relay before the person has picked up would tell any stranger where the person is, so nothing is sent there until then, and
never to an address that is not on the internet.

## Several at once

Up to eight people may call at the same time, whichever account they call. Each is told that it rings, and nobody is told that we are busy. Picking one up ends whatever goes on, because nobody knows what the other side makes of
being on hold. The others go on ringing without a sound until they give up or a minute is over, and ring aloud again when the call has ended. An invitation with a number that was there before does not ring again,
which is also so for a group with two of our accounts in it.

## On hold

`GET /api/voicecall/holdreq` with `toId` puts a call on hold and `unholdreq` goes on with it; `holdresp` and `unholdresp` are for whoever was asked. **[official client]** That client can send them but
has no button for it, and its list of events has none about it: `ring_ring`, `answer`, `answer_ack`, `request`, `end_call`, `cancel`, `mute_audio`, `onoff_camera` and `share_screen`, and for groups the same
with `group_` before them, `group_add_user`, `group_notify`, `group_broadcast` and `group_broadcast_config`.

So Semlz sends silence and no picture meanwhile, plays nothing, tells with `conf` that microphone and camera are off, and sends `holdreq` as well. Whether a phone shows anything for that is
**[unclear]**; events that we do not know are named in the log.

## In a group

**Everything here was read in the official client for computers, and nothing of it was tried with the service.** Semlz can begin such a call or take part in one, hear and be heard, see and be seen, and ask further people in.
All of it is only there when `groupCalls=true` stands under `[choices]` in `interface.ini`.

One relay passes on what each one sends, and **the RTP source of everybody is their short id**: that client looks up by it whose sound or picture a packet belongs to. Semlz decodes each of up to 16 and plays them together, which would also be right for one voice that was mixed before.

The events have `act_type: "voip"` as well:

| `act` | Means |
|---|---|
| `group_request` | A group calls. `id` is the call, `hostCall` the short id of whose call it is, `fromId` and `receiverId` are short ids, `groupNoiseId` is the conversation and `groupId` its short id. `callSetting` has the session and the servers, `partnerInfo` everybody, and `mapNoiseId` tells which usual id belongs to a short one. `interval` tells how often one has to say that one is there |
| `group_answer` | `fromId` has answered, with the same `status` as between two |
| `group_end_call` | `fromId` has gone |
| `group_cancel` | It is over before anybody has answered |
| `group_add_user`, `group_notify`, `group_broadcast` | Something new about somebody: `partnerInfo` has `userId`, `audioState`, `videoState` (0 is on) and `callState` (7 takes part) |

`GET /api/voicecall/group/…` answers: `ringring`, `answer` and `endcall` with `callId`, `hostCall` and `data`, which is JSON in a text; `ping` every `interval`, and `broadcast` when the microphone goes on or
off. See `contract/http/voice_call`.

At the relay one registers with command 12 and **part 4**, and call and other id stay 0. Sound, reports, echoes and pings are those of a call between two. Leaving is byte 1 = `0x7E`, command 3 and part 0 with the token, and the call behind the header; **part 1 would end the call for everybody**.
The relay tells:

| Command of an answer | Behind the header |
|---|---|
| 50 | The short ids of everybody who is there, four bytes each |
| 3 | Nothing. Part 0 or 98: the one in bytes 10–13 has gone; 2: was put out; 1: the call is over for all |

### Pictures

The kinds of packets and how a picture is cut up are those of a call between two. What is different:

- With command 32 and part 12 everybody tells in which sizes there is a picture of them: behind a length in two bytes how many, and for each its id (1 byte), kbit a second (4), width and height (2 each), the smallest
  first. The relay passes that on with the short id of the sender.
- With part 13 one asks for them: how many, and for each the short id (4) and the id of the size (1), `0xFF` for none. Nothing comes without it. Both are repeated every second or two, because they may get lost.
- Every packet of a picture has a mark for the relay in its RTP extension, with the number 12 and three bytes: one with the layer and the highest layer that comes (4 bits each; three times the size plus how often), and two
  with a number. **That number counts, and not the one of the packet**: where the relay leaves something out, those of the packets have gaps. With the number 14 there are three such numbers, one for each of
  "how often", and the highest layer tells which one counts.

Semlz offers one size with the id 0, and wants the largest of one person alone and the second largest of several. The official client sends several sizes at once and leaves out those that nobody wants.

What cannot be known without a real call: the unit of `interval` (we take seconds, and milliseconds from 1000 on), which way round `mapNoiseId` is (we take both), whether each voice really comes by itself, and whether
the number that goes with leaving is that of the call. The first 20 packets that make no sense are described
in the log by their kind and length, without what is in them.

To begin one: `requestcall` with the people to be asked, register at the relays of the answer with command 11, `request`, and wait for the first `group_answer` with status 0. `cancel` gives up before that, and
`finish` tells how it went, with the numbers of [the report](#the-report). That client asks at most `group_call_max_users` people with us, 5 if nothing else is said, and only offers it with
`enable_group_call_for_user` in the answer to signing in, which was not in the one that we have recorded. Semlz asks anyway, and tells the person if the service refuses. Where the answer to `requestcall` has our own short id
is not certain: we try `fromId`, `hostCall`, `callerId` and `ownerId`, and log the names of the fields if none is there. `adduser` asks further people in while the call goes on.

## The report

When it is over, each side sends `GET /api/voicecall/logendcall`: `{call_id, partner_id, status, logdata, duration, role, imei}`. `role` is true for whoever called, `duration` is in seconds, and
`logdata` describes the connection as JSON, which may be empty. The service writes a message into the conversation of whoever has sent it: see "Calls in a conversation" in [media.md](media.md).
**[one source]**, and not tried yet. An account that did not send it got no such message (**[live]**, 2026-12-28).

| `status` | Who called | It was |
|---|---|---|
| 50 and others up to 51 | either | a call that took place: ten times how good the connection was, from 0 to 5, and 1 more in some cases |
| 101, 102, 108, 110 | we | not allowed by the service |
| 103, 104 | we | given up or not answered, before and after it rang |
| 105, 106, 107 | we | busy, declined, or the other side could not begin |
| 158, 159 | they | given up, or not answered |
| 160 | they | declined by us |
| 161, 162, 163 | they | picked up, but it came to nothing |

A device sends nothing if another one of the same account has picked up.
