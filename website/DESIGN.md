# The look of the website

An album of football stickers that floats on the sea. Mods are stickers: they go on top, and they come off again. The page dives from the light
at the surface to the dark above the sand, and the ball of the logo shows how deep the reader is.

## Colours

Defined in `src/styles.css`; the docs mix theirs from `--d`, the depth of the page, in `src/docs.css`.

| Name | Value | Use |
|---|---|---|
| ink | `#10264A` | words on every light or coloured ground, picture panels |
| lagoon | `#00A38D` | the open sea, the bars of Sea in the charts |
| lemon | `#FFE14A` | album page, sand, values that can be changed |
| coral | `#FF5B45` | the pack, main buttons, marks |
| sky | `#D3F5EE` | header |
| dive | `#00817A` to `#0C1E3E` | the water below the surface; words on it are white |

Words on coral and lemon are ink, never white. Links on light paper are `#005E52`. Every pair of text and ground has a contrast of 4.5 or more.

### Night

When the system asks for a dark page it is night at sea: dark sky, moonlight on the water, a navy album page with a lemon title, dark sand. Coral, lemon
marks and the stickers with their white edge stay as they are, and words on coral or lemon stay ink. The tokens are in the
`prefers-color-scheme: dark` block of `src/styles.css`, the colours of the moving water in `NIGHT` in `src/sea/water.js`.

## Type

Bowlby One for titles, names and numbers, never for sentences. Familjen Grotesk for text, 18 on 28. Cascadia Mono for code.

## Parts

- **Album page**: lemon with printed dots, a white cut edge, radius 16. One on the start page and one on the 404 page.
- **Slot**: a dashed ink frame around a real picture from the game, only cropped or put side by side. The words under it say what it shows.
- **Sticker**: anything from the sea has a white die-cut edge (`Animal`). One for each section, beside the title, never on words.
- **White page**: holds a demo, radius 16. Demos are printed in dots on an ink panel (`src/demos/engrave.js`).
- **Feature stickers**: numbered, a white edge, set a little askew. They are radio buttons: the picked one is straight, on coral, and fills the slot.

## Motion

The water, the light in the depths and the ball move all the time and stop with the pause button. Everything stands still with reduced motion,
and nothing needs motion to be read. Docs stay calm: the light at their top moves for a few seconds only.
