# Game internals

What is known about `FL_2027.exe`, for people who work on Sea or write native plugins. The exe is PE32+ x64, with image base 0x140000000.
It is 461,007,872 bytes, and its original SHA-256 is `ef263e8533d7bf1470c7e67b33a3ccdb5b31114bdf57ea47c3cb75b6a09642d1`.

Sea also accepts a copy that differs only in the name of one import. Its SHA-256 is
`8d4c47cdba44723b286a9297911e2583ac0b6d0e18d1701fc6085e03428de3b9`. Plugins get this hash as the name of the build, for both files.

All addresses are RVAs of that build. The names are ours. What is known but not used yet is in [NOTES](../NOTES.md).

## Loading

- Since 0.24.1 the call at 00404d97 goes to padding at 1b95f120. The stub calls the original
  00408af0 first (612-byte read or defaults), loads `sea\sea.dll` from the exe folder, then calls
  `sea_settings` with RDI (036f0570) before resuming at 00404d9c. The caller copies width at 00404dcf.
  The old patch at 015d021e only started the asynchronous worker. The patcher restores it before upgrading.
- The synchronous callback checks the buffer address, WECF magic and version 107 independently of the
  worker's CPK scan. Flags at +08 use masks 1 fullscreen, 4 gameplay 60 FPS, 8 replay 60 FPS, 10 XInput,
  100 HDR and e00 VSync (200/400/800). Width and height are u32 at +0c and +10. All offsets and masks are hex.
- Title update 00a9a8f0 checks the dword at +9c before polling input at 00a9a6c0. Both
  00a98d00 and 00a9a8de set it to 1 on acceptance. Sea hides the startup badge on that
  update, leaving the input polling code available to skip-intro.
- The CRI library does not call Windows through the import table. It uses a second array of pointers in `.rdata` instead (ReadFile at 0252f3e0).

## CPK files

CRI FileSystem, CriFsBinder Ver.1.03.71.

| RVA | Name (ours) | Role |
|---|---|---|
| 015a7f24 | cpk_prepare | build a load request; writes loader +1b8h position, +1c0h stored size, +1a8h extracted size, +1c8h backing object |
| 015a2b44 | cpk_find | resolve path through binder |
| 015a2894 | cpk_query | public existence/size lookup (binder, path, info 0x30 or null, found); decides real vs generic face |
| 015a4b60 | cpk_tryBinding | try one binding |
| 015ab7bc | cpk_lookup | entry lookup in one CPK -> {u32 stored, u32 extracted, u64 position} |
| 015a7bb0 | cpk_load | validate + submit read |
| 015ad32c | cpk_open | open backing file (CreateFileA/W + GetFileSize); object {handle, u64 len, u64 last_count} |
| 015ad5a4 | cpk_read | disk read (SetFilePointer + ReadFile) |
| 015b0c84 | cpk_fileSize | backing length getter |
| 015b0c90 | cpk_readMemory | memory backend read |

Backend tables: disk at 0350d180, memory at 0350d220. The offsets are +18 for open, +28 for size and +30 for read. All offsets in this document are hex.

- `cpk_prepare` sees two kinds of request.
  - Opening an archive. The path looks like `.\Data\dt00_x64.cpk`. Both sizes are `u64::MAX`, and there is no backing object. Leave it alone.
  - Loading an entry. The request has the game's path. +1b8 is the position in the archive. +1c0 is the stored size and +1a8 the extracted size.
    +1c8 is the backing object. All entries of one archive share it.
- Paths come in mixed forms: `Asset\model\...`, `common/etc/...`, `/eng/sound/...`. Normalize them before a lookup.
- A load runs on the calling thread, or on the thread `FileCriFsExecuteMainThread`.
- A replaced entry gets its own disk object. Never close the archive's object. Never close your own object while a load runs.
- A stadium is a CPK inside a CPK (`Asset/model/bg/stNNN.cpk`). The game loads it whole into memory. It binds it from there, through a
  `CRIFSMEM:` path. Its files are served by the memory backend: table 0350d220, device 7. To replace one of these files, Sea moves that
  loader to the disk device. It sets +120 to 0, +128 to the disk table and +110 to its queue, taken from the device table at 03707b30.
  Sea does not replace the `stNNN.cpk` itself. The game loads that file into a buffer of a fixed size.
- 014a9280 asks `cpk_query` for the size. Then it allocates that much and loads. A replacement larger than the original is cut off,
  unless `cpk_query` reports the new size too.

| RVA | Name | Bytes | Hit count |
|---|---|---|---:|
| 015a2b44 | cpk_find | `40 55 53 56 57 41 54 41 56 41 57 48 8d 6c 24 e9 48 81 ec a0 00 00 00 48 8b 05 ?? ?? ?? ?? 48 33 c4` | 1 |
| 015a2894 | cpk_query | `48 89 5c 24 08 48 89 6c 24 10 48 89 74 24 18 57 48 83 ec 40 49 8b f9 49 8b d8 48 8b f2 48 8b e9` | 1 |
| 015a4b60 | cpk_tryBinding | `48 89 5c 24 18 55 56 57 41 54 41 55 41 56 41 57 48 8d ac 24 40 fe ff ff 48 81 ec c0 02 00 00` | 1 |
| 015ab7bc | cpk_lookup | `48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 60 49 8b f0 48 8b da 48 8b f9 e8 ?? ?? ?? ?? 85 c0` | 1 |
| 015ad32c | cpk_open | `48 8b c4 48 89 58 10 48 89 68 18 48 89 70 20 57 41 54 41 55 41 56 41 57 48 83 ec 50 4d 8b e9` | 1 |
| 015ad7bc | cpk_openNative | `40 53 55 56 57 41 54 41 56 41 57 48 81 ec 70 04 00 00 48 8b 05 ?? ?? ?? ?? 48 33 c4` | 1 |
| 015ad95c | cpk_seek | `48 89 5c 24 08 57 48 83 ec 30 48 8b c2 49 8b d8 48 c1 e8 20 4c 8d 44 24 20 89 44 24 20 ff 15 ?? ?? ?? ??` | 1 |
| 015ad5a4 | cpk_read | `48 89 5c 24 08 48 89 74 24 10 57 48 83 ec 30 48 83 61 10 00 49 8b f1 48 8b 44 24 60` | 1 |
| 015b0c84 | cpk_fileSize | `48 8b 41 08 48 89 02 33 c0 c3 cc cc 48 89 5c 24 08 57` | 1 |
| 015b0c90 | cpk_readMemory | `48 89 5c 24 08 57 48 83 ec 20 48 83 61 10 00 4c 8b d2 48 8b 54 24 50 4d 8b d9` | 1 |
| 015a7f24 | cpk_prepare | `48 8b c4 48 89 58 08 48 89 70 10 4c 89 60 18 4c 89 68 20 55 41 56 41 57 48 8d 68 a9 48 81 ec 90 00 00 00` | 1 |
| 015a7bb0 | cpk_load | `48 89 5c 24 10 4c 89 4c 24 20 55 56 57 41 54 41 55 41 56 41 57 48 81 ec 80 00 00 00 48 8d 71 1c` | 1 |

Each matches exactly once.

## Match

- The match record is `M = [[03705e10]+50] + 35960`. The game reuses it. Read it again every time. Never keep the pointer.
- `copy_team` 00b158d0 (dest, source) runs once for each side: `M+138` for home, `M+7c8` for away. It also copies other records,
  so check the destination. The team id is the first u32 `>> 14`. `ffffffff` means none.
- `copy_stadium_settings` 014c07b0 (dest, source) runs twice at Kick Off, 30 ms apart. Only the second run has the final stadium.
  `M+70` is the stadium. `M+34` is the choice in the menu.
- `reset_match` 014c1450 (M) runs at start, on cancelling, and on going back to the top menu. It does not run at full time.
- `M+8` is the u16 match id. `M+a` is the u16 tournament. `M+c` is the u32 leg. Teams are known when the team selection is confirmed.
  The tournament and the stadium are known at Kick Off.
- Weather, time, season, pitch, match length, level, extra time and substitutions are in the same record.
  `copy_stadium_settings` is the place to change them. Change them in `M` and in its copy at `M+70`.
- A rematch changes nothing in the record. An exhibition between two leagues has tournament 65535.

## Score and clock

- `G = [036f3dc8]`. It is null outside a match and between steps. The clock is `[[G+268]+10]+8`.
- Score and clock are stored with a hash. Read and check them. Never write them. The game traps on a wrong hash.
- Goals are counted by quarter hour. 0 to 5 is normal time. 6 and 7 are extra time. 8 is the shoot-out.

## Kits

- There are four u32 keys. `M+120` and `M+124` are the outfield kits of home and away. `M+128` and `M+12c` are the goalkeepers.
  Each key holds the team, the kit number (0 is the first), the role and the variant.
- Colours and collar come from a 0x84-byte record. Where the team has a `_realUni.bin`, that file wins.

## Balls

`Asset/model/ball/ball<id>/#Win/ball.fpk` names its own textures. So serving another ball's file under the chosen id is enough.
