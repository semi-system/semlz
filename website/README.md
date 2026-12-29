# The website of Semlz

Source of https://semi-system.github.io/semlz/, built by Jekyll with nothing but the plugins that GitHub Pages has. The way of working and the look are those of
[Broom](https://github.com/semi-system/broom/tree/main/docs). Not part of the site itself.

- Vietnamese pages lie here, English ones with the same content in `en/`. `other:` names the counterpart.
- When the visible content of a page changes, set its `last_modified_at:` to that day. `date:` is the day on which it was added.
- Questions with answers stand in the front matter (`faq:`), from which the layout makes the data for search engines.
- Pictures of the application only show made-up data: `Semlz.exe --demo 20,40 --data FOLDER --theme light --open d:1 --screenshot FILE`.
- `python website/check.py FOLDER` looks through what was built. `.github/workflows/website.yml` does so for every change.
