# Security

## Versions

Only the [latest release](https://github.com/semi-system/semlz/releases/latest) gets repairs. Please see whether the problem is still there with it.

## Reporting a problem

**Please open no public issue, discussion or pull request about it.** Tell us privately: on GitHub under **Security**, then
[**Report a vulnerability**](https://github.com/semi-system/semlz/security/advisories/new). Vietnamese and English are both welcome.

It helps to know:

- the version and the system;
- how it can be seen again, and what somebody gains by it, from where: a message, the network, another program, the computer itself;
- an example, if you have one. Leave out real messages, names, phone numbers and sessions, also those of other people.

You hear from us within **7 days**, and within **30 days** what we think of it and, if it is confirmed, how it will be repaired. The repair comes out together with an advisory
that names you, unless you would rather not be named. Please wait for it before you tell others.

## What counts

Whatever lets somebody

- read messages, pictures, keys or the session that Semlz keeps, without being signed in to the same user account of the computer;
- run code, or read or change files, through a message, a picture, a film, a PDF, a link or a name;
- put something else in place of an update;
- get at the messages that are moved from one computer to another in the same network;
- see on GitHub, in the log or in the notes about a crash what [PRIVACY.md](PRIVACY.md) says is not there.

## What is known

These are described and no faults. A way in which one of them is weaker than described does count.

- Programs that run under your own user account can ask the key store of the system for the keys, as they can for those of other applications.
- Where a system has no key store, the keys are in a file that only you can read.
- Files that you save and calls that you record are not encrypted.
- Programs are signed with a certificate of our own, so Windows does not know the publisher. Updates are checked with a key that is part of the application.

Problems of Zalo's own service and applications belong to their makers.
