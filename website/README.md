# Website

The website of Sea: a start page, the documentation and the benchmark, built with TanStack Start, shadcn/ui parts and Tailwind.
The result is plain files for any static host.

## Run, build, check

Needs [Vite+](https://viteplus.dev) (`vp`).

```sh
vp install
vp run dev      # development server on http://localhost:5173
vp run build    # writes the site to dist/client
vp run serve    # serves dist/client like a static host, on http://localhost:4173
vp run check    # type check, lint, tests, build
```

The site expects to be served from the root of its address.

## Where the texts come from

- Documentation and benchmark pages are built from the Markdown of the repository: `CONTRIBUTING.md`, `BENCHMARK.md`, `CHANGELOG.md`,
  `docs/*.md` and the public plugin's `README.md`. Which part is which page: `content/map.ts`. A link or anchor that leads nowhere,
  a heading on no page or a limit whose numbers are gone fails the build. So does a name from `private/names.txt` in the output.
- The version comes from `Cargo.toml`, the chart numbers from the tables of `BENCHMARK.md`.
- The sentences of the start page are in `src/components/landing/` and, for its demos, in `src/demos/`. Check them when what they
  describe changes. The benchmark sentences of the demo take their numbers from `BENCHMARK.md`; the code of "Build your own mod"
  comes from `docs/`, apart from the shortened `lib.rs` in `content/landing.ts`, which a test compares with `docs/PLUGINS.md`.
- The Download links point at the list of GitHub releases (`src/lib/site.ts`).

## Folders

| Folder | |
|---|---|
| `content/` | build time: Markdown to HTML, search index, 404.html |
| `src/` | the site; `src/sea/` is the water and the floating ball, `src/demos/` the demos (rules and drawing, no React) |
| `public/` | pictures and fonts, served as they are; `game/` has pictures from the game, only cropped |

How it looks and why: [DESIGN.md](DESIGN.md).

`public/hero-still-*.webp` and `public/demos/` are stills of the water and of the demos, for the time before the scripts run. Make them again when their colours change.

The fonts are subsets (Latin and the characters of the documents) as WOFF2; their licences are next to them in `public/fonts/`.
A character outside the subset is shown in a system font.

## Dependencies

| Package | Why |
|---|---|
| `@tanstack/react-start`, `@tanstack/react-router`, `react`, `react-dom` | the site and its prerendering |
| `radix-ui`, `cmdk`, `class-variance-authority` | what the shadcn dialog, button and command parts stand on |
| `motion` | transitions |
| `@tanstack/highlight` | code colours, mostly at build time |
| `three` | the water and the ball, on the start page only |
| `tailwindcss`, `@tailwindcss/vite` | styles |
| `vite`, `@vitejs/plugin-react` | build |
| `marked` | reads the Markdown, at build time only |
| `typescript`, `oxlint`, `@types/*` | checks |

Interface motion uses [Motion](https://motion.dev/docs/react) (`m` components under `LazyMotion`, features loaded late, reduced motion from the reader's setting). The three.js sea, the sticker that can be peeled (`src/components/landing/peel.tsx`), the water of the depths (`src/sea/depth-water.js`) and the drawings of the demos have their own frame loops.

The build also writes each document as Markdown (`/docs/<name>.md`) and `/llms.txt`.
