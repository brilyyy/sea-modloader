# Sea and sider 7.4.1 in the same match

Sea 0.18.1 and the official [sider 7.4.1](https://github.com/pes-modding/sider7) with the same mods, in the same match, on the same computer (26 December 2026).

**In short:** the frame rate is the same. With many `livecpk` folders and no scripts, Sea loads the match 3.7 s faster. With ten modules on top, the gap is about 1.3 s.
sider used a little less CPU during play.

Everything here was measured under Wine on a Mac. **Nothing was measured on Windows.** On Windows, asking the disk for a file is much cheaper, so expect a smaller gap there.

## Results

Each number is the median of 3 runs. The brackets show the lowest and the highest run. "Files" means 27 `livecpk` folders and no scripts. "Modules" means the same folders and ten script mods.
"No loader" is the unchanged game without mods. It does less work than the others.

| | No loader | sider, files | Sea, files | sider, modules | Sea, modules |
|---|---:|---:|---:|---:|---:|
| Kick Off to the pitch, s | 22.3 (22.1–22.6) | 26.4 (26.1–26.7) | **22.7** (22.7–23.4) | 22.7 (22.0–23.0) | **21.4** (21.1–21.7) |
| Start to the ENTER screen, s | 39.1 (38.0–39.4) | 38.1 (38.1–38.2) | **37.6** (37.6–37.9) | 38.7 (38.3–39.3) | **37.8** (37.7–38.1) |
| Frame rate in open play | 117 (117–118) | 114 (112–116) | 114 (114–115) | 114 (112–117) | 116 (114–116) |
| Slowest 5 % of the readings, fps | 111 (105–112) | 107 (101–109) | 108 (106–109) | 106 (103–109) | 109 (106–110) |
| GPU time per frame, ms | 8.4 | 8.7 | 8.7 | 8.7 | 8.6 |
| CPU in play, % of one core | 336 (327–347) | **325** (308–326) | 335 (334–336) | **315** (312–320) | 341 (334–343) |
| Memory in play, GB | 2.86 (2.82–2.92) | 3.08 (2.99–3.13) | 3.11 (3.04–3.12) | 3.06 (2.86–3.17) | 3.16 (3.01–3.23) |
| Highest memory, GB | 3.21 (3.16–3.27) | 3.42 (3.16–3.46) | 3.29 (3.29–3.31) | 3.52 (3.39–3.53) | **3.30** (3.15–3.35) |

Bold marks the better loader where the ranges of the two do not overlap.

- **Loading a match.** This is the clearest difference. In every run with files only, sider needed more than 26 s. Sea needed less than 23.5 s.
  Why sider is faster with modules than without them was not looked into. The modules also bring another copy of the stadium.
- **Frame rate.** These runs show no difference. The graphics card is the limit: nearly the whole frame is GPU time.
  The game without mods is about 3 fps faster than either loader with files. This is probably because of the mods themselves.
- **CPU.** sider is lower by 3 % with files and 8 % with modules. "No loader" is as high as Sea. So part of this can be the play itself,
  which differs from run to run.
- **Memory.** In play the ranges overlap. The peak is lower with Sea when modules are on.
- **Starting the game.** Sea is ahead by less than a second, and "no loader" is no faster. No practical difference.

## Where sider is better

- CPU in play, as above.
- Asking for the same file again within ten seconds: 0.13 µs in sider's cache, 0.6 µs in Sea.
- sider is made for Windows. It works with several versions of PES 2021, and many people have used it for years.
  Sea is a preview for one FL_2027 build. It has only been run under Wine.
- sider has many existing Lua modules. They do not run in Sea. They have to be rewritten.

## Finding files, without the game

This is the likely reason for the difference in loading. For each file the game loads, sider asks the disk in one `cpk.root` after
another. Sea remembers what is in the folders. The time per name, with 32 folders (228,302 files) under Wine, for Sea 0.18.0:

| | Disk checks, as sider does | Sea |
|---|---:|---:|
| First time | 566 µs | 36 µs |
| Again later | 566 µs | 0.6 µs |
| Again within sider's 10 s cache | 0.13 µs | 0.6 µs |
| Find a replaced file, get its size, open it | 657 µs | 61 µs |

The left column is code written for this test. It does what sider's published source does when its cache has no answer.
It is not `sider.dll` itself.

## How it was measured

- Mac mini with Apple M4 and 16 GB, macOS 27, Wine with D3DMetal, 1920 x 1080.
- Three copies of the game: unchanged, with sider's own patch, and with Sea's patch. sider is the official release, with its default `sider.ini`.
  The exceptions are the folders, the modules and a minimized start. Both read the same mod files on disk, in the same order.
- The modules cover stadiums, scoreboards, balls, referee, sleeve badges, weather, anthems, introduction films, and two for cinematics.
  In sider these are community Lua modules. In Sea, they are rewrites for its own API. They are not part of this repository.
- Each run plays the same script: start the game, Exhibition, coach mode, Arsenal v Aston Villa, Kick Off. Watch for five minutes, then stop the game.
- Each setup gets one warm-up run or more. They are not counted. Then there are three rounds. The order changes each round.
- Times come from window pictures, about four a second while loading. The frame rate is read from the graphics overlay. It is one picture
  every two seconds, and only in open play. That gives 35 to 89 readings per run. This does not show single slow frames.
  Taking the pictures costs a little, the same for everyone.
- One sider run was repeated, because other work ran on the computer during the first one.

## What was not equal

- **The modules are not the same code.** Sea's anthems mod does less than sider's module. It also played other music files.
- Stadium and ball were made equal by hand. The sider module follows the stadium menu. Sea's mod puts the home team's own stadium first.
  All module runs used the same stadium, ball and scoreboard. The logs confirm this.
- The match itself is played by the computer and is different each time.
- sider's match statistics hook was on, as in the official settings. Sea was writing its normal log.
- Three runs are few. Small differences in this table can be chance.
