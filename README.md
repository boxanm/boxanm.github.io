# matej@norlab — terminal-style personal website

A personal website that looks and behaves like a terminal UI. It is written in
Rust with [Ratatui](https://ratatui.rs) widgets, compiled to WebAssembly and
drawn in the browser by [Ratzilla](https://github.com/ratatui/ratzilla)'s
WebGL2 backend. Animations use [tachyonfx](https://github.com/ratatui/tachyonfx).

- Three pages: **about** (bio, interests and email with a profile photo at
  the top right, then the education and experience timelines, with a small
  snowman at the bottom right), **publications** and **gallery**
  (field-deployment photos with a full-size viewer). On touch screens,
  pinch or double-tap a photo in the viewer to zoom in, and drag to move
  around it. Spreading two fingers on a photo in the grid opens it zoomed.
- Keyboard (vim-style), mouse and touch navigation. Links are clickable.
  Touch scrolling is pixel-smooth: the page follows the finger even between
  two rows of text (drawn on a second canvas over the page body), glides on
  after a flick like a native scroll view, and comes to rest on a row. A tap
  stops the glide.
- A dark (☾ **nord**) and a light (☼ **whiteout**) theme. Switch with `t` or by
  clicking ☾/☼ in the title bar. First-time visitors get their system's
  light/dark setting. Gentle snowfall can be toggled. Both choices are
  remembered in localStorage.
- Deep links: `…/#publications` opens that page directly.
- Snowfall and animations are off for visitors with `prefers-reduced-motion`.

## Requirements

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked trunk
```

## Develop

```sh
trunk serve            # http://127.0.0.1:8080, rebuilds on save
```

## Edit the content

All text lives in **`src/content.rs`**: facts, bio, experience, education,
publications and links. Nothing else needs to change.

- **Add a publication:** add a `Publication { .. }` entry. Set `doi` (the
  published version) and/or `arxiv` (the preprint id) to get clickable links;
  ⏎ opens the DOI when there is one. Your own name (`ME`) is highlighted
  automatically in author lists.
- **Add a profile link** (GitHub, Scholar, …): uncomment or add a `Link`
  in `LINKS`. Links are listed under the facts, after the email.
- **Profile photo** (top right of the about page):
  `assets/profile.jpeg` (or `.jpg` / `.png`). Replace the file to change it,
  or delete it for none. Its description for screen readers is
  `PROFILE_ALT`. It goes through the same pipeline as the gallery photos
  (below).

## Gallery

**Add a photo:** put a JPEG or PNG in `assets/gallery/` and add a
`GalleryPhoto { file, caption }` entry to `GALLERY` in `src/content.rs`. The
order there is the display order. A unit test fails if a photo has no entry,
or an entry has no photo. The current captions are placeholders that only
describe what is visible; replace them.

What the build does (`build.rs`, only when a photo changes):
- resizes each photo to several widths (480 to 2560 px, never upscaled) and
  encodes each as **AVIF**, plus a JPEG for browsers without AVIF. A 1200 px
  photo is about 50–80 KB as AVIF;
- removes all metadata (camera, date, GPS) by re-encoding. The original files
  are never copied to `dist/`;
- puts a content hash in every file name, so the files can be cached forever;
- compiles a 48 px thumbnail of each photo into the site.

What the visitor's browser does:
- **Instant preview, rendered from pixels:** the thumbnail is drawn as
  terminal characters (`▀` half blocks) as soon as the page renders. It starts
  as coarse blocks and sharpens in four steps (0.6 s). The real photo, a
  normal `<img>` laid exactly over those cells, starts fading in at 0.9 s, or
  once loaded if that takes longer, and is fully visible at 1.5 s. This plays
  only the first time the gallery is opened; later visits show the photos at
  once. The full-size viewer has no effect either: photos
  show as soon as they are loaded (the character preview only stands in
  while one is still downloading).
  Tune it with the constants at the top of the character-art section of
  `src/gallery.rs`. It is skipped with `prefers-reduced-motion`.
- **Right size per device:** it downloads the smallest width that is sharp at
  the photo's on-screen size and the screen's density. Density is capped at
  2x, and at 1x with Save-Data or on 2G/3G connections. A phone gets
  ~30–45 KB per tile, a retina laptop ~50–150 KB.
- **Only when needed:** nothing is downloaded until the gallery page is open.
  Photos on screen load first. Those within one screen of it load at low
  priority. The viewer also fetches the previous and next photo, and swaps in
  a larger version of the current one; zoomed in, a larger one still, once the
  fingers are off the photo.

The first build compiles an AV1 encoder, which takes about a minute and a
half. Later builds reuse the encoded files.

## Build and host

```sh
trunk build --release  # → dist/
```

`dist/` is a static folder (the page, the wasm and its loader, and
`gallery/`) with relative paths. Upload it anywhere, including a sub-folder of
another site. It needs no server configuration. Optionally, serve
`gallery/*` with `Cache-Control: public, max-age=31536000, immutable`: the
file names change whenever a photo does. It must be served over HTTP(S): opening `index.html` from disk
does not work, because browsers refuse to load wasm from `file://`.

To preview the release build locally:

```sh
python3 -m http.server --directory dist 8000   # http://127.0.0.1:8000
```

The wasm file is about 1.5 MB (about 1.2 MB gzipped, including ~25 KB of
photo thumbnails). Roughly 1 MB of that is
Ratzilla's built-in fallback font atlas. It is linked in even though this site
renders with the visitor's own monospace fonts.

## Keys

| key | action |
| --- | --- |
| `1`–`4`, `←/→`, `h/l`, `Tab`/`⇧Tab` | switch page |
| `↑/↓`, `j/k` | scroll, or select an entry / photo |
| `PgUp/PgDn`, `Space`, `g/G` | page up/down, top/bottom |
| `Enter`, `o` | open the selected link, or view the selected photo |
| `←/→`, `h/l`, swipe (in the viewer) | previous / next photo |
| `Esc`, swipe down (in the viewer) | back to the gallery |
| pinch, double tap (in the viewer) | zoom in / out; drag to move the zoomed photo |
| `t` | toggle dark ☾ / light ☼ |
| `s` | toggle snowfall |
| `?` | help |

## Tests

```sh
cargo test
# Print every page as plain text, at any size:
W=110 H=34 cargo test print_pages -- --ignored --nocapture
```

The tests cover:
- word wrapping
- hit-testing
- key handling
- scrolling
- the snow particles
- touch scrolling: following the finger pixel by pixel, the glide after a
  flick, coming to rest on a row, and the scroll layer showing the same rows
  as the page plus the next one
- the snowman placement
- the gallery: every photo has a caption, variant choice per screen density
  and connection, when photos are fetched, the character-art preview, the
  grid layout, and viewer keys and swipes
- zooming: pinch (also from the grid), double tap, dragging the zoomed photo,
  which always covers the image area
- the dark and light themes using only blue accents
- rendering every page at sizes from 10×4 to 240×70

## Layout

```
src/
  main.rs            backend setup, event wiring, frame loop
  app.rs             state + input handling (browser-free, unit-tested)
  content.rs         ← all website text
  theme.rs           dark (nord) and light (whiteout) themes
  snow.rs            snowfall particles (only fall into empty space)
  web.rs             browser glue: listeners, links, localStorage, canvas sizing
  kinetic.rs         momentum (kinetic) touch scrolling
  layer.rs           smooth scrolling between rows: the page body on a second
                     canvas, shown only while the page moves
  ui/mod.rs          window chrome, tab bar, status line, help, effects
  ui/doc.rs          pre-wrapped scrollable documents with clickable regions
  gallery.rs         photo data (from build.rs), which size to load and when,
                     character-art previews
  overlay.rs         the real <img> elements layered over the canvas
  ui/about.rs        first page: bio, email, profile photo, timelines, snowman
  ui/timeline.rs     timeline sections (experience / education)
  ui/publications.rs
  ui/gallery.rs      photo grid and viewer
  zoom.rs            zooming into the viewer's photo (pinch, double tap, drag)
assets/gallery/      original photos (never published as-is)
assets/profile.jpeg  profile photo on the about page (same pipeline)
build.rs             photo pipeline: AVIF/JPEG variants, thumbnails
Trunk.toml           build settings; copies the variants into dist/gallery/
index.html           trunk entry point (+ screen-reader / no-JS summary)
```

Privacy note: only the email address and the LinkedIn profile are published. The phone number from the
CV is deliberately left out, and `CV.pdf` is not part of the build.
