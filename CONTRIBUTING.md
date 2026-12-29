# Taking part in Semlz

Reports, repairs, translations and trying things on real computers are all welcome, in Vietnamese or English. Please read the [code of conduct](CODE_OF_CONDUCT.md) first. Problems
of security do **not** go into an issue: see [SECURITY.md](SECURITY.md).

## Something does not work

Use the [form for it](https://github.com/semi-system/semlz/issues/new/choose). What helps most is the version, the system, what you did, and the last lines of the log (Settings, About). The log
holds no messages, names or phone numbers. **Everybody can read an issue:** cover names, pictures, numbers and messages of other people before you attach a picture.

## An idea

Tell what you wanted to do and what stood in the way, before how it could be solved. Semlz sends nothing to many people at once, and collects nothing about anybody; ideas for either will be
turned down.

## Building

On Ubuntu, or WSL:

```bash
bash tools/setup-wsl.sh            # tools and Qt
cmake --preset dev && cmake --build --preset dev
ctest --preset dev
bash tools/check.sh                # every check, as in CI
```

`semlz --demo 100,200` starts with made-up data. No account is needed, and nothing is sent.

## Finding your way

The [README](README.md#finding-your-way) tells what lies where. In short: `crates` is the core in Rust, `app` the interface in C++ and QML, `contract` has samples of what is exchanged
with the service, `docs/protocol` explains them, and `website` is the website.

## What is easy to miss

- **Lower crates know nothing of higher ones.** `tools/check_deps.py` looks at that.
- **No text stands in the interface itself.** It is a key in `app/languages/en.json` and `vi.json`: see [docs/languages.md](docs/languages.md).
- **Nothing real goes into the repository:** no messages, names, ids, numbers, sessions or addresses of pictures. Samples in `contract` have made-up values, and `tools/contract.py check` looks for others.
- **Tests never talk to the real service.** They use `im-testserver`.
- **No code of other clients.** How the service works may be learnt from anywhere, and is written anew.
- **A new library** has to be free to use beside Apache-2.0, and worth its size: the installed application stays below 100 MB. Ask first.
- **Comments** tell why, not what, in English.

## Pull requests

1. One thing at a time, from a branch of `main`.
2. A test that fails without the change, wherever there can be one.
3. `bash tools/check.sh` passes.
4. The description says what changes for whoever uses Semlz, and what was tried on which system.

What you contribute is under the [Apache License 2.0](LICENSE), like the rest.

## Another language

Copy `app/languages/en.json`, translate the values and keep the keys: [docs/languages.md](docs/languages.md). It can be tried without building anything.
