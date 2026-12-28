# ball-deform

Dents the ball where it is kicked, bounces or hits something: that side gets flat for a moment, the rest stays round.
It is a native plugin ([what that means](../../docs/PLUGINS.md)) with a script for its shaders. Only the picture changes: the ball flies and bounces as before.

## Install

Build it (see [PLUGINS](../../docs/PLUGINS.md#build-and-enable)). Copy `ball_deform.dll` to `sea/mods/ball-deform/plugin.dll`, and
`main.luau`, `config.toml` and the folder `content` next to it. Add `"native:ball-deform"` to `mods` in `sea/sea.toml`. It needs Sea 0.21.0.

## Settings

In [`config.toml`](config.toml), read when the game starts.

| Name | |
|---|---|
| `pressure` | bar in the ball, 0.6 to 1.1. A softer ball is dented deeper |
| `slow` | how many times slower than real it gets round again. A real dent lasts about 8 ms, one picture; 1 is real |
| `strength` | 1 is the real depth, 0 is always round, up to 2 |
| `flat` | `false` makes the whole ball shorter instead of flat on one side |

## Where the numbers come from

- The air pushes back with pressure times contact area ([Katz 2008](https://arxiv.org/abs/0808.3278)). The model also has the compressed air and the skin that stops at the contact.
- It has no tuned number. It is within 10 percent of measured depth and contact time of real balls at 6 to 20 m/s against a hard plate
  ([Iga et al.](https://ojs.ub.uni-konstanz.de/cpa/article/view/5637/5130), [Mills 2024](https://shura.shu.ac.uk/35661/)). Faster hits, and the softer foot, are an estimate.
- The ball gets no wider and does not ring afterwards ([Tadrist and Darbois Texier 2017](https://arxiv.org/abs/1708.01282)).
- Pressure: 0.6 to 1.1 atmospheres in [Law 2](https://www.theifab.com/laws/latest/the-ball/), 0.8 bar in FIFA's tests.

At 0.8 bar a change of speed of 10, 20 and 30 m/s gives 1.5, 3.0 and 4.4 cm. Changes under 5 m/s do nothing.

## Limits

- The shadow is that of a shorter ball, not of one with a flat side.
- Balls with a material other than the usual ones get shorter instead of flat.
- If another mod replaces the same shaders, the first one in `mods` wins.

The shaders in `content` are [`shader/ball.hlsl`](shader/ball.hlsl), compiled as `vs_5_0` with and without `NRMUV` and `VIEW` defined.
