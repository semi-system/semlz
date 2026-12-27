# Envelopes of requests and answers

## Before signing in

Used by `reqqr`, `getLoginInfo`, `getServerInfo`. **[live]**

AES-CBC always uses an IV of 16 zero bytes and PKCS7 padding.

1. The fixed key `K` is the 32 ASCII characters `3FC4F0D2AB50057BCE0D90D9187A22B1`, used directly as an AES-256 key.
2. `zcid = UPPER_HEX(AES256(K, "{type},{device_id},{first_launch_ms}"))`.
3. `zcid_ext` is random lower-case hex of 6 to 12 characters, new for every request.
4. The request key has 32 ASCII characters. With `h = UPPER_HEX(MD5(zcid_ext))` they are:
   - the first 8 characters at the even positions (0, 2, 4…) of `h`
   - the first 12 characters at the even positions of `zcid`
   - the first 12 characters of the odd positions of `zcid`, read backwards
5. `params = BASE64(AES256(request key, JSON body))`.
6. The signed fields: `zcid, zcid_ext, enc_ver="v2", params, type, client_version`.
7. `signkey = lower_hex(MD5("zsecure" + tag + the values, joined in ascending order of field names))`.
   `tag` is the name of the endpoint in lower case without dashes.
8. Send everything in the query, and **nothing else**: the server computes the signature again over every field it receives, and an
   extra one is answered with 18022. **[live, 2026-12-26: `nretry=0` when asking for a QR code]** The known exception is `ref` when
   signing in with a password.

The answer's `data` is base64 text, to be opened with the same request key.

`getServerInfo` does not seal its body; it signs `imei, type, client_version, computer_name` directly.

## After signing in

- Every address has `zpw_ver={api_version}&zpw_type={api_type}`. **[agreed]**
- `params = BASE64(AES(session key, JSON body))`. The session key is `zpw_enk` decoded from base64, 16 bytes (AES-128) or 32 bytes
  (AES-256) long. **[agreed]**
- GET puts `params` in the query. POST sends `application/x-www-form-urlencoded` with the field `params`.
- Required headers: `Origin: https://chat.zalo.me`, `Referer: https://chat.zalo.me/`, the session cookies. **[live]**

## Reading an answer

The outer form: `{"error_code": 0, "error_message": "...", "data": ...}`. **[live]**

1. An `error_code` other than 0 is an error, even with HTTP 200.
2. If `data` is text, try to open it with the request's key; the result is JSON.
3. That may again be an envelope `{error_code, data}`. Unwrap it and check the inner `error_code` too. A wrong signature, for
   example, only shows in the inner layer.
4. The inner `data` may be JSON as text that has not been parsed yet.
5. The body may be compressed with gzip without a header saying so; recognize it by the two bytes `1f 8b`. **[one source]**

If it cannot be opened, that is a protocol error and not the end of the session.

## Error codes

| Code | Meaning | What we do |
|---|---|---|
| 0 | Success | |
| 600, -102 | The session is no longer valid **[live]** | `SessionExpired` |
| 18012 | Too many QR codes asked for, with `data.time_left` (ms) **[live]** | `RateLimited` |
| 18022 | Wrong signature **[live]** | `Rejected`, logged |
| 18060 | Wrongly sealed **[live]** | `Rejected`, logged |
| HTTP 429 | Too many requests | `RateLimited` |
| Others | | `Rejected` |
