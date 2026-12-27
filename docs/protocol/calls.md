# Calls

**Not confirmed by us yet.** Everything here comes from the notes of other projects about version 26 of the official client. What a call of our own shows gets marked as such.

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

The other side expects a sender report every few seconds; without one it shows a bad connection. It asks for lost packets with type 205, format 1.

`srtpMode` is 0 in everything that was seen: the sound is not encrypted on its way to the relay or there.

## Asking, ringing, answering

See `contract/http/voice_call`. What the other side does comes over the socket as a control with `act_type: "voip"`. `data` is JSON in a text, and `params` in it once more.

| `act` | Means |
|---|---|
| `request` | Somebody calls. `uidN` is their long id, `uidFrom` and `uidTo` the short ones. `params` has the session, the relays and what they can do |
| `ring_ring` | It rings at the other side |
| `answer` | `status` 0: picked up, and `params.rtpSerIp` names the relay. 5 comes at the very beginning and means nothing. Others are a refusal |
| `cancel`, `end_call` | It is over |

Calls that we make on another device are told to us as well, as `request` with ourselves in `uidN`. An invitation older than a minute was meant for somebody who was here then.

**An invitation is written by whoever calls, relays included.** Talking to a relay before the person has picked up would tell any stranger where the person is, so nothing is sent there until then, and
never to an address that is not on the internet.
