# Trying milestone 1 with the real service

Use a **spare account**. Zalo may restrict accounts that use other applications, and Zalo PC will be signed out of that account. A step without a result
has only been run against the fake server.

Start `build/windows/Semlz/Semlz.exe`. The data is in `%LOCALAPPDATA%\semlz`.

| # | Do | Expect | Result |
|---|---|---|---|
| 1 | Start the application | A QR code within a few seconds | Passed 2026-12-26 |
| 2 | Scan it with Zalo on the phone. If Semlz says that the code has changed, scan the new one | Your name, and the request to confirm | Passed 2026-12-26, had to be scanned twice |
| 3 | Confirm on the phone | The message screen, and the conversations appearing. A new computer may have none yet | Passed 2026-12-26 |
| 4 | Have someone write to you | The message at once, and a count of unread ones | Passed 2026-12-27 |
| 5 | Write to someone | "Sending…", then "✓ Sent"; on the phone as well, and not twice | Passed 2026-12-27 |
| 6 | Receive and send in a group | The right sender names | Receiving passed 2026-12-27; sending not tried |
| 7 | Send from the phone | The message here | |
| 8 | Switch the network off, send a message, switch it on again | A strip that tells of the lost connection; the message says that it was not sent; it reconnects by itself | |
| 9 | Let the computer sleep for some minutes | Reconnected within seconds, with everything that came meanwhile | |
| 10 | Close the application and start it again | No new scan, old messages at once | Passed 2026-12-26 |
| 11 | Type some sentences in Vietnamese quickly, and edit in the middle | No lost letters, Enter sends the whole sentence | |
| 12 | Keep the application closed for half a day with a busy group | No message is missing compared with the phone | |
| 13 | Have someone send a message and recall it | It turns into "message was recalled"; "Show again" brings the content back | Passed 2026-12-27 |
| 14 | Open Zalo PC with the same account while Semlz runs | Note which one is signed out, and whether they push each other aside | |
| 15 | Sign out and in again with phone number and password | It works, or a number is shown. **Note the number** | |

Do step 15 last: failing several times may lock signing in for a while.

## If a step fails

Send the number of the step, what was seen, and the file `%LOCALAPPDATA%\semlz\log.txt`. It only holds server addresses, status codes and times. There are no
messages, names, phone numbers, passwords or keys in it, which automatic tests watch over. Do not send other files of that folder.
