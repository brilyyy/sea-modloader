# SDK changelog

What changed in each version of `sea-sdk`, newest first. Its version is not the version of Sea.

## 0.2.0 (2026-12-29)

Plugin ABI 1.4: a plugin built with it needs Sea 0.22.0 or newer.

- `Host::publish` and `Host::shared`: numbers one plugin publishes and others read, also from a detour.
- `Nav`, `Host::bind_nav` and `Host::typing`: the standard keys of an overlay page, and a page that takes keys as they are.
- `MatchInfo::grass` and `MatchInfo::pitch`. A `MatchInfo` written out field by field needs them too.

## 0.1.0 (2026-12-28)

The first version with its own number. It has plugin ABI 1.3, so a plugin built with it needs Sea 0.20.0 or newer.
