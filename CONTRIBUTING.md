# Contributing

## Add a switch

Append an entry to [`switches/switches.json`](switches/switches.json):

```json
{
  "id": 138, "maker": "Maker", "name": "Model", "travel_mm": 3.5,
  "rest_gauss": 100, "bottom_gauss": 800, "pcb_mm": 1.6,
  "look": { "top": "clear", "stem": "#1f5a45", "bottom": "#eeeeec", "shape": "cross" },
  "source": "https://page-with-the-specifications"
}
```

- `id` is stored on keyboards. Take the next free number and never reuse one.
- `travel_mm` is the total travel, not the actuation point.
- `rest_gauss` and `bottom_gauss` are the flux at the sensor. Leave both out if the
  maker does not publish them; a typical curve is used then.
- `pcb_mm` is the PCB thickness the flux was measured with, if the maker says so. With several
  to choose from, take 1.6 mm.
- `look` draws the switch: the colours of its three parts, or `clear`, and the shape of the stem
  from above, which is `cross`, `box` (walls around the cross), `round` or `ufo`. Leave it out if you
  have not seen the switch.
- `source` must show the numbers you entered.

No time to edit? Use "My switch is not listed" on the page Switches. It opens a
filled-in issue.

## Add a light effect

1. Write it on the Lighting page under "Write your own".
2. Save the source as `crates/heh-fx/effects/your-effect.fx`. The first line is a
   comment that says what it looks like.
3. Add a line to `COMMUNITY` in `crates/heh-fx/src/builtin.rs`: `fx(…)`, or `re(…)`
   if it reacts to typing.

`BUILTIN` is append-only, because keyboards store the position in that list.

## Change the manual

`docs/MANUAL.md` is also the page Manual. Every page has a chapter with its name. New screenshots come from:

```bash
node e2e/manual.js
```

## Change the code

These run in CI and should pass before a pull request:

```bash
cargo fmt --all --check
```
```bash
cargo clippy --workspace --all-targets -- -D warnings
```
```bash
cargo test --workspace
```

The browser tests need Node and Playwright:

```bash
cargo build -p heh-sim --example pipe
```
```bash
cargo build -p heh-flash --features sim --example probe
```
```bash
(cd crates/heh-web && trunk build)
```
```bash
node e2e/check.js
```

Vercel builds every push to `main` and puts it on <https://heh87.vercel.app>.

Some rules that keep the project healthy:

- `heh-protocol`, `heh-core` and `heh-fx` without its `compiler` feature stay
  `no_std`, without allocation, and never panic on input from USB.
- New abilities get a feature flag. Old keyboards must keep working with a new page.
- Say what is measured and what is assumed, in the page as well as in the docs.

Contributions are accepted under the project's licence, MIT or Apache 2.0.
