# What happens with your data

Semlz has no servers of its own. It collects nothing, counts nothing and shows no advertisements. Nobody who works on it can see anything of yours.

## What it connects to

| Where | When | What it learns |
|---|---|---|
| The servers of Zalo | While you are signed in | The same as from the official application: your messages, whom you call, and whatever else you do in it. Their terms hold for that. |
| GitHub | Once a day, and when you look for a new version | That a computer with your internet address asks for the newest version. Can be switched off under About. |
| Cisco | Once, at the first start | That a computer with your internet address fetches OpenH264, which makes your picture in calls. Can be switched off under Calls. |

Moving your messages to another computer goes straight from one to the other in your own network. For that, Semlz can be reached there for at most twenty minutes, and only answers whoever knows the
code. Everything that is sent is encrypted with it.

Links, places and most files open in your browser or another program, which then have rules of their own. PDFs are shown by Semlz itself. Calls go through relays of Zalo, not directly from one person
to the other.

## What stays on your computer

- **Messages, pictures and sessions** are encrypted. The keys are in the key store of the system. Where there is none, they are in a file beside them, and the
  settings say so.
- **The log** tells what went wrong. It holds no messages, names, phone numbers or user ids. It is never sent anywhere; you decide whether you attach it to a report.
- **After a crash** a small file tells the kind of error, and in which part of which program file it happened. It holds nothing of what was in memory. With it go the last buttons that were pressed, by the names that they have in the source code, without whom or what they were about. On Windows, Semlz also reads what the system's own log says about its crash. The next start offers to save this together with the log. This is never sent anywhere either.
- **Files that you save and calls that you record** are ordinary files in the folders that you have chosen, and are not encrypted. The other side is not told that a
  call is recorded. In many countries you have to ask first.
- **The text in pictures and PDFs** is read on your computer. A PDF is read by a small program of its own, so that one made to do harm finds none of your messages. On Linux
  and macOS that program can open no files and no connections; on Windows it can change nothing of yours and start nothing.
- **Turning a voice message into text** is done by Zalo, and only when you ask for it.
- **Translating a message** is done by Zalo as well, and only when you ask for it. The translation is not kept.
- **Links that you write** are told to Zalo about half a second after you have written them, also if you do not send them, so that Zalo can visit the page and tell what
  it is. Your computer does not connect to it. Can be switched off under Messages.
- **Stickers that fit what you write** are found by comparing a few words with a list that comes from Zalo. That happens on your computer. Only if the whole text is
  one of the words on that list, such as "hello", Zalo is asked for its stickers and so learns that word. Can be switched off under Messages.

None of these three happens in an encrypted conversation.

## What others learn

Handing your messages to the phone puts them on the servers of Zalo for three days, sealed with a key that Zalo could make itself. It only happens when you ask for
it.

Under Privacy you can choose whether others are told that you have read or are writing something. What you see of them does not depend on it.

Semlz can show what a message said that has been recalled, if it had reached this computer before. With a switch, which is off at first, that goes for pictures that
nobody has looked at as well. Others can do the same with yours.

A message that you remove for yourself is only hidden on this computer. It stays here, encrypted like the others, so that you can bring it back. It is deleted when you delete the history of the conversation,
or everything that is kept of the account.

## Deleting it

Signing out can delete everything that is kept of an account. Removing the application on Windows asks whether to delete all of it. Neither changes anything on your phone or
at Zalo.
