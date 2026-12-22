# Bundled fixtures

`open-fixture-library.zip` is an unchanged copy of the fixtures in the
[Open Fixture Library](https://github.com/OpenLightingProject/open-fixture-library), commit
`29c17862a6572738d5a20de0560517cb5e73fc64` from 2026-12-22. It is under the MIT licence, which is in the
archive. Every fixture names its authors, and Hertz keeps those names in the profile.

To update it, run this in a clone of the Open Fixture Library, then change the commit above and run `cargo test`:

```
git archive --format=zip -9 -o <hertz>/crates/hertz-fixtures/data/open-fixture-library.zip HEAD LICENSE fixtures
```

# GDTF Share

Fixtures from [GDTF Share](https://gdtf-share.com) belong to the people who uploaded them, so none are bundled here.
Users download them with their own account. The
[rules for programs](https://github.com/mvrdevelopment/tools/blob/main/GDTF_Share_API/GDTF%20Share%20API.md) ask for:

- A clear label on every listed fixture that says if the manufacturer or a user uploaded it (`ShareFixture::uploader`).
- "Powered by GDTF" with the GDTF logo in the About window, the manual or other documentation. The logo is
  `apps/desktop/src/assets/gdtf.svg`, an unchanged copy from the page above.
- A list that is no more than 24 hours old. `GdtfShare` renews it after two hours and only keeps it in memory.
