# Languages of the interface

Every text of the interface is in a JSON file, one for each language. Semlz comes with [English](../app/languages/en.json) and [Vietnamese](../app/languages/vi.json). You can change
their words or bring a language of your own, without building anything.

## A language of your own

1. In Semlz, open **Settings → Appearance → Add a language of your own → Open the folder**. It is `languages` inside the data folder. Each time, Semlz puts its own files
   there as samples, `en.json.sample` and `vi.json.sample`.
2. Copy a sample, give the copy the ending `.json`, such as `fr.json`, and translate it.
3. Open **Settings → Appearance** again and choose the language. Semlz reads the files each time this page is opened, so a change shows as soon as you come back to it.

A file that cannot be used is named there, with the line where reading it failed.

```json
{
  "code": "fr",
  "name": "Français",
  "fallback": "en",
  "texts": {
    "app.close": "Fermer",
    "chat.drop": "Déposer ici pour envoyer à {name}",
    "files.fileCount.one": "{count} fichier",
    "files.fileCount.other": "{count} fichiers"
  }
}
```

| Field | Meaning |
|---|---|
| `code` | The language as in `fr` or `pt-BR`. Numbers, names of days and names of months follow it. Something may be added, as in `vi-Hue`, for a second version of a language |
| `name` | How the language calls itself |
| `fallback` | The code of the language to use for texts that are missing here. If that one lacks them as well, they are in English |
| `texts` | The texts by their keys. Not all are needed |

To change only some words of a language that Semlz has, name its code and those words:

```json
{ "code": "en", "texts": { "chats.title": "Chats" } }
```

## Rules for texts

- What is in braces is replaced: `{name}`, `{count}`, `{app}` for the name of the application. Braces that a text does not know stay as they are.
- A text with a `count` has the forms `.one`, for exactly 1, and `.other`. `.other` alone is enough.
- `time.format.…` say how days and times are written: `d` day, `dd` with a zero in front, `dddd` name of the day, `M` month, `MM` with a zero, `MMM` short name, `MMMM` name, `yyyy` year, `HH`
  hours, `mm` minutes, and `h` with `AP` for a clock of 12 hours. Words in between stand in `'quotes'`. `time.format.entry` is also how a day is typed in, so it needs numbers only.
- `\n` begins a new line. A text with `<` in it is not used, because it could be HTML.
- A file may have 1 MB and a text 2,000 characters. Up to 50 files are read.

## For developers

QML writes `Words.of("chat.drop", { name: title })` and C++ `words(u"chat.drop"_s, {{u"name"_s, title}})`. Neither contains texts of its own. The core written in Rust
returns codes and data, never sentences for people. `tools/languages.py` fails if a file lacks a key, if values in braces differ, if a key is unused or unknown, or if there is a text in the code.
Tests that compare texts choose Vietnamese first.
