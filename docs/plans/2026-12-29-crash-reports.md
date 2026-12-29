# Reports about crashes that send themselves

Wanted by the user on 2026-12-29. **Only a plan: nothing of it is written.** The user writes the Worker; the part in the application comes after it.

After a crash, or a fault in the interface, Semlz tells a small Cloudflare Worker, which makes an issue on GitHub at once. The token for GitHub lies in the Worker and
nowhere else. Nothing is sent before somebody has agreed.

## What is sent

`POST https://<worker>/report`, `Content-Type: application/json`, at most 16 KiB:

```json
{
  "format": 1,
  "what": "crash",
  "version": "27.1.1",
  "system": "windows",
  "release": "10.0.19044",
  "kind": "0xC0000005",
  "frames": ["Qt6Qml.dll+0x40cc4", "Semlz.exe+0x1a2b3c"],
  "steps": ["callHold", "section-settings"]
}
```

| Field | Has to fit |
|---|---|
| `format` | 1 |
| `what` | `crash`, or `interface` for a fault in the interface |
| `version` | `^\d{2}\.\d{1,2}\.\d{1,2}$` |
| `system` | `windows` or `linux` |
| `release` | `^[0-9A-Za-z._-]{1,40}$` |
| `kind` | `^[0-9A-Za-z_:. -]{1,80}$`; for `interface` what `Support::trouble` lets through, such as `TypeError` |
| `frames` | up to 48 of `^[0-9A-Za-z._+-]{1,60}\+0x[0-9a-f]{1,16}$`; for `interface` one place such as `MessageList.qml:120` |
| `steps` | up to 20 of `^[0-9A-Za-z_ -]{1,40}$`, the names that buttons have in the source code |

These are exactly the parts of `crash.txt` that exist today. **The log is never sent**, and neither is anything of a conversation, an account or a person. Whatever does not fit is
refused as a whole with 400, by the Worker as well as by the application before it sends. So nobody can put words of their own into an issue.

Answers: 204 taken, 400 does not fit, 413 too large, 429 too many. The application does not try again after any of them; without a network it tries once more at the next start.

## What the Worker does

1. Checks the method, the size and every field.
2. Counts: 5 reports an hour for each address (Cloudflare's rate limiting binding, which keeps no address), and 50 new issues a day in all. Beyond that: 429.
3. Makes a fingerprint: SHA-256 of `what`, `version`, `kind` and the first frame that is in `Semlz.exe` or `semlz`, or else the first frame.
4. Looks it up in KV, `fingerprint -> {issue, count, day}`.
   - Unknown: makes an issue with the label `crash`, whose title is `Crash <kind> in <frame> (<version>, <system>)`. The text is a table of the fields and a code block with the frames and
     steps. The Worker writes every word of it itself.
   - Known: counts, and writes the new number into the first line of the issue at most once a day. No comments, so that nobody gets a mail for each crash.
   - Known and closed: only counts. A newer version has another fingerprint, so a fault that comes back is seen.

KV does not count exactly if two reports come at the same moment. At worst that makes one issue too many. A Durable Object would be exact, and is not worth it for this.

### Setting it up

- A fine-grained token for GitHub: only the repository `semi-system/semlz`, only *Issues: read and write*, with an end date. Issues appear under the account that the token
  belongs to, so an account of its own for this is better than a personal one.
- `wrangler secret put GITHUB_TOKEN`; a KV namespace `SEEN`; a rate limiting binding `LIMIT`. Nothing of these belongs into this repository.
- To stop everything at once: delete the token. The application then gets an error and stays silent.

## What the application does

1. The first time there are notes about a crash, it asks: *Send reports about crashes by yourself?* with *What is sent?*, which shows the very text. Yes, or no. It does not ask again.
2. A switch under About, off until somebody has agreed: *Send reports about crashes*.
3. With consent, `Support::takeCrash` leads to one request at the start, on the thread of the network. `crash.txt` is read by the rules above, line by line; what does not fit is left out.
4. Faults in the interface are sent once a day for each place.
5. The address of the Worker comes from `branding.cmake`. While it is empty, none of this exists: neither the question nor the switch.
6. `im-update` sends it, since it is the only part that talks to others than the service. HTTPS only, no redirects, 10 seconds.
7. `PRIVACY.md` says today that this is never sent anywhere. It has to change in the same pull request: the table gets a line for the Worker, and *After a crash* says that it is sent if
   somebody has agreed.

`tools/read_crash.py` reads the frames of an issue as they are and gives functions and lines, with the symbols of that release.

## Order

1. The Worker, tried with `curl`: one that fits, one that does not, the same twice, and six in a row.
2. The application, against a stand-in in `im-testserver`: nothing without consent, the exact body with it, and nothing twice.
3. A real crash of a test build, whose issue is then closed.
