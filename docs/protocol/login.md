# Signing in

## Session profile

| Field | Value | |
|---|---|---|
| `type` | 23 | desktop **[live, 2026-12-26]** |
| `client_version` | 690 | |
| User-Agent | `ZaloPC-linux-23v690` | |

ctdozlite uses the web profile (`type` 30, `client_version` 697). Should the desktop profile be refused, change `SessionProfile`, not the code.

`device_id` (the field `imei`) is `{UUID v4}-{MD5 of the User-Agent in hex}`. **[agreed]** It is made once per account and kept for ever; with
another one the server sees a new device.

## Asking for a QR code

`GET https://wpa.chat.zalo.me/api/login/reqqr`, tag `reqqr`, sealed body:

```json
{"language": "vi", "client_time": 1766700000, "imei": "<device_id>", "computer_name": "PC",
 "logged_uids": "", "self_g": 0, "qr_form": 0}
```

`client_time` is in seconds. The result, once unwrapped: `base64_qr` (PNG), `token_id`, `chk_wait_scan`, `chk_wait_cfirm`, `qr_timeout`
(seconds, 180 if missing), `qr_retry`. **[agreed]**

## Waiting for the scan, then for the confirmation

`GET chk_wait_scan`, then `GET chk_wait_cfirm`. The server returns both addresses; they are only called over HTTPS to a trusted domain. The
answers are JSON that is not sealed.

| Answer | Meaning |
|---|---|
| HTTP 408, an empty body or no JSON | Nothing yet. Wait 800 ms and ask again **[live]** |
| `data.display_name`, `data.avatar` | Scanned, waiting for the confirmation on the phone |
| `error_code` -20, or `data.ntk` with a new `chk_wait_scan` | The code has changed: show the new one and go on at the new address **[live]** |
| `error_code` 0 with the cookie `zpw_sek` | Confirmed **[live]** |
| `error_code` 18012 while waiting for the confirmation, 8, or an error without words | Not confirmed yet, ask again **[one source]** |
| Another `error_code` with words that refuse or say it is too late | The end: `Expired` |

The server holds every question for quite a while; allow at least 60 seconds so that the scan is not missed. **[one source]**

**When the code changes:** right after the first scan the server may answer -20 with a new code, which the phone has to scan again.
**[live, 2026-12-26, the whole way through]** Stay in this session and only change the picture and the two addresses. Asking `reqqr` for another
code makes the next scan change it again, and so on for ever, until 18012 comes.

The new code usually has no picture (`base64_qr` is empty). Draw one that says `http://zaloapp.com/qr/l?tk={ntk}`. **[live, 2026-12-26]**

A changed code lives for about 11 seconds and is then answered with 18010 **[live, 2026-12-26]**, or 18012 if nobody has scanned it
**[one source]**. Then, or when there is nothing to draw it from, we ask for a new one, at most 5 times and 2 seconds apart.

Cookies come with `Set-Cookie` at any step, so collect them from every answer. A cookie with `Max-Age=0`, a date in the past or the value
`EXPIRED` is to be deleted.

## Signing in with phone number and password

`POST https://wpa.chat.zalo.me/api/login/loginByPasswv2`, tag `loginbypasswv2`. The fields are the same as when asking for a QR code, but they are
in the body as a form. In the query they are refused with 18022. **[live, 2026-12-28]**, only with a number that nobody has.

```json
{"phone_num": "0900000001", "iso_country_code": "VN", "password": "<encrypted>", "salt": "<8 characters>",
 "cptch_token": "", "cptch_answer": "", "make_answer": 0, "language": "vi", "logged_uids": null,
 "computer_name": "PC", "imei": "<device_id>"}
```

Encrypting the password, with `h = UPPER_HEX(SHA256("9fc5vEW3-{phone_num}-{device_id}-{salt}"))`:

1. The AES-256 key is 32 ASCII characters: the first 16 at the even positions of `h`, then the first 16 of its odd positions read backwards.
2. `password = BASE64(AES256(key, salt + the password backwards))`, with an IV of zeros.

This only hides the password, because the key follows from fields that are sent along. What really protects it is HTTPS.

It worked if `error_code` is 0 and there is a cookie `zpw_sek`, or `data.zpw_sek`. Then fetch the session's details from the same server.
**[unclear]**

| Code | Meaning |
|---|---|
| 18060, 18022 | Wrong encryption or signature. The password was not looked at **[live]** |
| 18017 | Wrong number or password **[live, 2026-12-28]** |
| 18013, 18058 | Wrong number, wrong password |
| 18040 | No password was set |
| 18007, 18014 | Locked, not active |
| 18012, 18028, 18037 | Too often |
| 18023, 18027, 18029 | A captcha is wrong, too old, or wanted **[live for 18029, 2026-12-28]**: `getCaptcha` gives a picture, and a person reads it |
| 18036, 18070, 18071 | A question or a confirmation is wanted |
| 18077 | Only a QR code will do |
| 18025, 18072 | Wrong parameters, too old a client |

## A forgotten password

Taken from the official client, and not tried with a real number yet **[one source]**. Three requests, sealed and signed like the others:

1. `register/verifyPhone` with the number. 18073 does not stop the official client either.
2. The owner sends the word ZALOPC to 6020 from that number, which costs about 1000đ, and gets a code back. `register/validateActiveCode` takes it, and gives `token` and the key `enk`. With `requireSEQ` 1, a question is to be answered as well, which the application does not support.
3. `login/loginByResetPwd` takes the new password, sealed with `enk` like parameters with the key of a session, together with `token`. It signs in at once: from then on it goes on like with a password.

## What is asked in between

The application shows captchas, but cannot ask for confirmations yet, so it offers the QR code then. Any other number is shown as it is.

The phone number is sent in its national form, starting with 0. **[unclear]** Only Vietnamese numbers are supported.

The password is never written to disk or to the log.

## Fetching the session's details

`GET https://wpa.chat.zalo.me/api/login/getLoginInfo`, tag `getlogininfo`, with the cookies, sealed body:

```json
{"imei": "<device_id>", "computer_name": "PC", "language": "vi", "ts": 1766700000000}
```

The fields we need: **[agreed]**

| Field | Meaning |
|---|---|
| `uid` (otherwise `userId`) | The user's id, text or number |
| `zpw_enk` | The session key, base64 |
| `zpw_ws` | A list of `wss://` addresses |
| `zpw_service_map_v3` | Name of a service → list of servers |
| `send2me_id` | The conversation with oneself |
| `display_name` or `account.display_name` | Name |

Right after the confirmation the server may answer 102 for a few hundred ms, because it does not know the session yet. Try again, at most three
times. **[one source: zalux-r]**

Call this again at every start to renew the list of servers. Code 600 here means that the session has ended.

## Servers

What is used when the list lacks a service: **[live]**

| Name | Otherwise |
|---|---|
| `profile` (people) | `https://tt-profile-wpa.chat.zalo.me` |
| `conversation` | `https://tt-convers-wpa.chat.zalo.me` |
| `chat` | `https://tt-chat3-wpa.chat.zalo.me` |
| `group` | `https://tt-group-wpa.chat.zalo.me` |

`im-auth/src/info.rs` has them all. Skip every server that is not HTTPS (or WSS) or not part of `zalo.me`, `zaloapp.com`, `zdn.vn`, `zadn.vn`. Try
the next server only after a network error or HTTP 404, never once the server has answered with an error code.
