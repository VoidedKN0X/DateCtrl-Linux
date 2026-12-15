# DateCtrl for Linux phones: development

Building, testing and the test hooks. What the app does and how to install it: [README.md](README.md).

Test hooks (every `*_TEST*` variable, screen hooks, test-only options, frame measurements,
`CTRL_BLUR*`) exist only in builds with the `testhooks` cargo feature, which is off by default and
never used by `scripts/build-phone.sh --release` or `scripts/make-release.sh`:
`scripts/build-phone.sh --profile phonetest --features testhooks`, `cargo test --features testhooks`.

## Build

Rust (stable) and, for the phone build, clang, lld and an Alpine aarch64 sysroot:

```sh
cargo build --release                      # for this computer
sh scripts/make-sysroot.sh                 # once: the phone's libraries
sh scripts/build-phone.sh --release        # for the phone
sh scripts/make-release.sh                 # the release tarball
python3 scripts/make-icon.py <Android app>/app/src/main/res/ data/icons/com.vknxworks.DateCtrl.png night   # the app icon
PHONE=user@phone sh scripts/install-phone.sh   # build and install over SSH
cargo test                                 # repeats, time zones, quick add, .ics files, tones
```

Translations: `python3 -I scripts/i18n.py table . <Android app>/app/src/main/res` builds `data/i18n/{nl,fr,de}.json` from the Android app's strings plus `data/i18n/manual-*.json`.

For checking screens: `DATECTRL_TAB=agenda|calendars`, `DATECTRL_PAGE=you|settings|settings-end|export|new|quickadd|lockon|lockoff|event:<n>|edit:<n>|day:<date>|import:<path>|webcal:<url>|editor:repeat|custom|zone|reminder|customreminder|date|time|calendar:new|edit`, `DATECTRL_SEARCH=<text>`, `DATECTRL_SWIPE=-1|1`, `DATECTRL_AUTOSAVE=1` (the editor saves itself), `DATECTRL_TEST_REMINDER=1` (a reminder for the next event, taken away again after a few seconds), `DATECTRL_DATA=<dir>` (DateCtrl's own files elsewhere), `DATECTRL_TEST=1` (a separate test instance: its own app id `com.vknxworks.DateCtrl.Test` and keyring items, no autostart entry, so it never talks to a DateCtrl that is running) and `DATECTRL_EDS_BUS=<address>` (a private Evolution Data Server on another D-Bus bus, so tests never touch your real calendars). `DATECTRL_EDS_BUS=<address> datectrl --selftest <calendar uid>` adds, changes, moves, deletes, imports and exports events and calendars on that private bus and reports what worked; it refuses to run on the session bus. `DATECTRL_TEST_FRAMES=12` scrolls the visible list for 4 s after 12 s and prints the frame times (`CTRL_BLUR=0` turns the blur behind the tab bar off, `CTRL_BLUR_RADIUS=<dp>` changes its radius).

### Long runs and large text (test builds)

`DATECTRL_TEST_SOAK=5` goes back to the first screen and opens the next tab or screen every 5 s, round and
round (`DATECTRL_TEST_SOAK_ONLY=a,b` only those steps; `blank` is a plain page to compare with), to watch
memory, threads and file descriptors over 10 minutes. `DATECTRL_TEST_FONT=1.25` or `CTRL_FONT_SCALE=1.25`
scales text like the system's text size and prints `TEST overflow` lines for anything wider than the
window. `CTRL_TEST_RELEASE=1` reports whether closed screens are freed (release.rs; `=0` keeps their
handlers).

## Releases

Releases are built by GitHub Actions, not on the PC (`.github/workflows/ci.yml`): bump `version` in
`Cargo.toml`, write the release note as the commit message's body, push to main. The tests run first;
then `scripts/make-release.sh` builds the tarball natively on aarch64 in Alpine edge, and the release is
published with the tarball, its SHA-256 and a build attestation.
